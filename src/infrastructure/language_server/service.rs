//! Reuse language sessions for requests in one project.

use super::{
    client::Client,
    routing::{self, Installed, Roots},
};
use crate::domain::language::{Language, Position, embedded};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) enum Query<'a> {
    Method(&'a str),
    Cancellable(&'a str, tokio_util::sync::CancellationToken),
    Rename(&'a str),
}

impl<'a> From<&'a str> for Query<'a> {
    fn from(method: &'a str) -> Self {
        Self::Method(method)
    }
}

#[derive(Default)]
pub(crate) struct Service {
    configured: std::collections::BTreeMap<String, String>,
    root: PathBuf,
    clients: HashMap<routing::Key, Client>,
    cancellation: tokio_util::sync::CancellationToken,
    packs: Arc<Vec<Installed>>,
    interpreter: Option<PathBuf>,
    pub(crate) setup_issue: Option<routing::SetupIssue>,
    origins: HashMap<String, PathBuf>,
    buffers: Vec<(PathBuf, Arc<String>)>,
}

impl Service {
    pub(crate) fn with_packs(packs: Arc<Vec<Installed>>, interpreter: Option<PathBuf>) -> Self {
        Self {
            packs,
            interpreter,
            ..Self::default()
        }
    }

    pub(crate) fn cancellation(&self) -> tokio_util::sync::CancellationToken {
        self.cancellation.clone()
    }

    pub(crate) fn needs_maintenance(
        &self,
        root: Option<&Path>,
        retains: impl Fn(&Path) -> bool,
    ) -> bool {
        (!self.clients.is_empty() && root != Some(self.root.as_path()))
            || self.buffers.iter().any(|(path, _)| !retains(path))
            || self.origins.values().any(|path| !retains(path))
    }

    pub(crate) async fn maintain(&mut self, root: &Path, buffers: Vec<(PathBuf, Arc<String>)>) {
        if self.cancellation.is_cancelled() {
            self.clients.clear();
            self.origins.clear();
            self.buffers.clear();
            return;
        }
        if self.root != root || buffers.is_empty() {
            self.clients.clear();
            self.origins.clear();
            self.root = root.to_owned();
        }
        self.buffers = buffers;
        let mut failed = Vec::new();
        for (key, client) in &mut self.clients {
            for uri in client.document_uris() {
                let retained = self
                    .origins
                    .get(&uri)
                    .is_some_and(|origin| self.buffers.iter().any(|(path, _)| path == origin));
                if !retained && client.close(&uri).await.is_err() {
                    failed.push(key.clone());
                }
            }
        }
        for key in failed {
            self.clients.remove(&key);
        }
        self.clients
            .retain(|_, client| !client.document_uris().is_empty());
        self.origins
            .retain(|_, origin| self.buffers.iter().any(|(path, _)| path == origin));
    }
    pub(crate) fn configure(&mut self, configured: &std::collections::BTreeMap<String, String>) {
        if &self.configured != configured {
            self.clients.clear();
            self.configured = configured.clone();
        }
    }
    pub(crate) async fn request<'a>(
        &mut self,
        root: &Path,
        path: &Path,
        text: &str,
        position: Position,
        query: impl Into<Query<'a>>,
    ) -> io::Result<Value> {
        self.setup_issue = None;
        let cancellation = self.cancellation.clone();
        tokio::select! {
            biased;
            _=cancellation.cancelled()=>Err(io::ErrorKind::Interrupted.into()),
            result=self.run_request(root,path,text,position,query.into())=>result,
        }
    }

    async fn run_request(
        &mut self,
        root: &Path,
        path: &Path,
        text: &str,
        position: Position,
        query: Query<'_>,
    ) -> io::Result<Value> {
        let (method, rename, cancellation) = match query {
            Query::Method(method) => (method, None, None),
            Query::Cancellable(method, token) => (method, None, Some(token)),
            Query::Rename(name) => ("textDocument/rename", Some(name), None),
        };
        if self.root != root {
            self.clients.clear();
            self.root = root.to_owned();
        }
        let language = Language::for_path(path);
        if language == Some(Language::Env) {
            return Ok(super::environment::request(root, path, text, position, method).await);
        }
        let block = (language == Some(Language::Markdown))
            .then(|| embedded::at(text, position))
            .flatten();
        let projected_path = block.as_ref().map(|block| {
            path.with_file_name(format!(
                "{}.iwe-block-{}.{}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                block.start,
                block.extension
            ))
        });
        let server_path = projected_path.as_deref().unwrap_or(path);
        let server_text = block.as_ref().map_or(text, |block| block.text.as_str());
        if block.is_some() && method == "textDocument/formatting" {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let uri = url::Url::from_file_path(server_path)
            .map_err(|_| io::ErrorKind::InvalidInput)?
            .to_string();
        let mut roots = Roots::default();
        let providers = routing::providers(
            &self.packs,
            &mut roots,
            root,
            server_path,
            method,
            block.as_ref().map(|b| b.language).or(language),
        );
        let mut last_error = io::ErrorKind::Unsupported.into();
        let mut answer: Option<Value> = None;
        for provider in providers {
            if cancellation
                .as_ref()
                .is_some_and(|token| token.is_cancelled())
            {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let key = &provider.key;
            if !self.clients.contains_key(key) {
                let launch = match provider.launch(
                    &self.packs,
                    &self.configured,
                    root,
                    self.interpreter.as_deref(),
                ) {
                    Ok(launch) => launch,
                    Err(error) => {
                        if provider.setup_requested(&self.configured)
                            && let Some(issue) = error
                                .get_ref()
                                .and_then(|cause| cause.downcast_ref::<routing::SetupIssue>())
                        {
                            self.setup_issue.get_or_insert_with(|| issue.clone());
                        }
                        last_error = error;
                        continue;
                    }
                };
                let client = match Client::start(
                    &launch.server.program,
                    &launch.server.arguments,
                    &key.root,
                    launch.initialization,
                    launch.settings,
                )
                .await
                {
                    Ok(client) => client,
                    Err(error) => {
                        last_error = error;
                        continue;
                    }
                };
                self.clients.insert(key.clone(), client);
            }
            let Some(client) = self.clients.get_mut(key) else {
                continue;
            };
            if !supports(&client.capabilities, method) && !provider.supports_unadvertised(method) {
                continue;
            }
            let result = async {
                for (buffer_path, buffer_text) in &self.buffers {
                    if buffer_path == server_path {
                        continue;
                    }
                    if let Some(other) = routing::providers(
                        &self.packs,
                        &mut roots,
                        root,
                        buffer_path,
                        method,
                        Language::for_path(buffer_path),
                    )
                    .into_iter()
                    .find(|other| &other.key == key)
                    {
                        let buffer_uri = url::Url::from_file_path(buffer_path)
                            .map_err(|_| io::ErrorKind::InvalidInput)?
                            .to_string();
                        client
                            .synchronize(&buffer_uri, &other.language, buffer_text)
                            .await?;
                        self.origins.insert(buffer_uri, buffer_path.clone());
                    }
                }
                client
                    .synchronize(&uri, &provider.language, server_text)
                    .await?;
                self.origins.insert(uri.clone(), path.to_owned());
                perform(
                    client,
                    &uri,
                    position,
                    method,
                    rename,
                    cancellation.as_ref(),
                )
                .await
            }
            .await;
            match result {
                Ok(value) if method == "textDocument/diagnostic" => {
                    let merged = answer.get_or_insert_with(|| Value::Array(Vec::new()));
                    if let (Some(target), Some(items)) = (merged.as_array_mut(), value.as_array()) {
                        for item in items {
                            if !target.contains(item) {
                                target.push(item.clone());
                            }
                        }
                    }
                }
                Ok(value) => {
                    let empty = value.is_null()
                        || value.as_array().is_some_and(Vec::is_empty)
                        || value["items"].as_array().is_some_and(Vec::is_empty);
                    answer = Some(value);
                    if !empty {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => {
                    self.clients.remove(key);
                    last_error = error;
                }
            }
        }
        let result = answer.ok_or(last_error);
        result.map(|mut value| {
            if let Some(block) = &block {
                if method == "textDocument/completion" {
                    if let Some(items) = value.as_array_mut() {
                        items.retain(|item| edits_stay_in_block(item, block));
                    } else if let Some(items) = value["items"].as_array_mut() {
                        items.retain(|item| edits_stay_in_block(item, block));
                    }
                }
                if let Ok(original) = url::Url::from_file_path(path) {
                    restore_uri(&mut value, &uri, original.as_str());
                }
            }
            value
        })
    }
}

fn supports(capabilities: &Value, method: &str) -> bool {
    let name = match method {
        "textDocument/definition" => "definitionProvider",
        "textDocument/rename" => "renameProvider",
        "textDocument/references" => "referencesProvider",
        "textDocument/completion" => "completionProvider",
        "textDocument/formatting" => "documentFormattingProvider",
        _ => return true,
    };
    capabilities[name]
        .as_bool()
        .unwrap_or_else(|| capabilities[name].is_object())
}

async fn perform(
    client: &mut Client,
    uri: &str,
    position: Position,
    method: &str,
    rename: Option<&str>,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> io::Result<Value> {
    if method == "textDocument/diagnostic" {
        return client.document_diagnostics(uri).await;
    }
    let mut params = json!({"textDocument":{"uri":uri}});
    if method == "textDocument/formatting" {
        params["options"] = json!({"tabSize":4,"insertSpaces":true});
    } else {
        params["position"] = json!(position);
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration":false});
        }
        if let Some(name) = rename {
            params["newName"] = json!(name);
        }
    }
    client.call_cancellable(method, params, cancel).await
}

fn edits_stay_in_block(item: &Value, block: &embedded::Block) -> bool {
    let within = |edit: &Value| {
        let range = edit.get("range").or_else(|| edit.get("replace"));
        range.is_some_and(|range| {
            let start = range["start"]["line"].as_u64();
            let end = range["end"]["line"].as_u64();
            start.is_some_and(|line| line >= block.start as u64 && line < block.end as u64)
                && end.is_some_and(|line| line >= block.start as u64 && line < block.end as u64)
        })
    };
    item.get("textEdit").is_none_or(within)
        && item.get("additionalTextEdits").is_none_or(|edits| {
            edits
                .as_array()
                .is_some_and(|edits| edits.iter().all(within))
        })
}

fn restore_uri(value: &mut Value, projected: &str, original: &str) {
    match value {
        Value::Array(values) => {
            for value in values {
                restore_uri(value, projected, original);
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                if matches!(key.as_str(), "uri" | "targetUri")
                    && value
                        .as_str()
                        .is_some_and(|uri| super::same_document(uri, projected))
                {
                    *value = Value::String(original.to_owned());
                } else {
                    restore_uri(value, projected, original);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
