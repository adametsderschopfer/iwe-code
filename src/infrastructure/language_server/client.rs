//! Initialize a server and route responses while retaining document diagnostics.

use super::Session;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
    time::Duration,
};

const CSS_DATA_URI: &str = "qiwe-css://profile/custom-data.json";
mod inlays;
mod semantic;

#[cfg(test)]
mod tests;

pub(crate) struct Client {
    pub(super) identity: std::sync::Arc<()>,
    session: Session,
    pub capabilities: Value,
    diagnostics: Diagnostics,
    semantic: semantic::Cache,
    hints: Option<inlays::Snapshot>,
    hint_generation: u64,
    settings: Value,
    css_custom_data: Option<String>,
    sass_change_after_open: bool,
    folders: Value,
    documents: HashMap<String, (i32, String)>,
    last_save: HashMap<String, u64>,
    project_quiescent: Option<bool>,
    progress: HashSet<String>,
    pub(super) completed_progress: u64,
    first_index: tokio::time::Instant,
}

impl Client {
    pub(super) fn indexing(&self) -> bool {
        self.project_quiescent == Some(false) || !self.progress.is_empty()
    }

    pub(super) fn matches_document_versions(&self, edit: &Value) -> bool {
        edit["documentChanges"].as_array().is_none_or(|changes| {
            changes.iter().all(|change| {
                let document = &change["textDocument"];
                document["version"].is_null()
                    || document["uri"].as_str().is_some_and(|uri| {
                        // gopls and Phpactor use zero for files outside the open-document set.
                        // Rename preparation checks their spelling and disk contents before commit.
                        let expected = self.documents.get(uri).map_or(0, |(version, _)| *version);
                        document["version"].as_i64() == Some(i64::from(expected))
                    })
            })
        })
    }

    pub(super) fn document_version(&self, uri: &str) -> Option<i32> {
        self.documents.get(uri).map(|(version, _)| *version)
    }

    pub(crate) fn document_uris(&self) -> Vec<String> {
        self.documents.keys().cloned().collect()
    }
    #[cfg(test)]
    pub(crate) async fn connect(
        program: &Path,
        arguments: &[String],
        root: &Path,
    ) -> io::Result<Self> {
        Self::start(
            program,
            arguments,
            root,
            json!({"provideFormatter": true}),
            Value::Null,
            false,
        )
        .await
    }

    pub(super) async fn start(
        program: &Path,
        arguments: &[String],
        root: &Path,
        mut initialization: Value,
        settings: Value,
        sass_change_after_open: bool,
    ) -> io::Result<Self> {
        let root_uri = url::Url::from_directory_path(root)
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let folders = json!([{"uri":root_uri.as_str(),"name":root.file_name().and_then(|name| name.to_str()).unwrap_or("project")}]);
        let css_custom_data = initialization
            .as_object_mut()
            .and_then(|options| options.remove("qiweCssCustomData"))
            .and_then(|extensions| {
                let manifest = super::routing::read_manifest(&root.join("package.json"));
                let directives: Vec<_> = extensions
                    .as_object()?
                    .iter()
                    .filter(|(package, _)| {
                        [
                            "dependencies",
                            "devDependencies",
                            "optionalDependencies",
                            "peerDependencies",
                        ]
                        .iter()
                        .any(|kind| manifest[kind].get(package).is_some())
                    })
                    .filter_map(|(_, data)| data.get("atDirectives")?.as_array())
                    .flatten()
                    .collect();
                (!directives.is_empty())
                    .then(|| json!({"version":1.1,"atDirectives":directives}).to_string())
            });
        let session = Session::start(program, arguments, root)?;
        let mut client = Self {
            identity: Default::default(),
            session,
            settings,
            css_custom_data,
            sass_change_after_open,
            folders,
            capabilities: Value::Null,
            diagnostics: Diagnostics::default(),
            semantic: semantic::Cache::default(),
            hints: None,
            hint_generation: 0,
            documents: HashMap::new(),
            last_save: HashMap::new(),
            project_quiescent: None,
            progress: HashSet::new(),
            completed_progress: 0,
            first_index: tokio::time::Instant::now(),
        };
        let result = client.call("initialize", json!({
            "processId": std::process::id(),
            "initializationOptions": initialization,
            "rootUri": root_uri.as_str(),
            "workspaceFolders": client.folders,
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "window":{"workDoneProgress":true},
                "experimental": {"serverStatusNotification":true},
                "workspace": {"applyEdit":true,"configuration": true, "workspaceFolders": true, "fileOperations":{"willRename":true}, "workspaceEdit":{"documentChanges":true,"resourceOperations":["create"],"failureHandling":"transactional"}, "semanticTokens":{"refreshSupport":true},"inlayHint":{"refreshSupport":true}},
                "textDocument": {
                    "callHierarchy": {"dynamicRegistration": false},
                    "inlayHint": {"dynamicRegistration":false},
                    "synchronization": {"didSave": true},
                    "semanticTokens": semantic::capabilities(),
                    "documentSymbol": {"hierarchicalDocumentSymbolSupport":true},
                    "completion": {"completionItem": {"snippetSupport": false, "resolveSupport": {"properties":["documentation","detail","additionalTextEdits"]}, "documentationFormat": ["markdown", "plaintext"]}},
                    "codeAction": {"dataSupport":true,"isPreferredSupport":true,"resolveSupport":{"properties":["edit"]},"codeActionLiteralSupport":{"codeActionKind":{"valueSet":["quickfix","refactor","source.fixAll"]}}},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "definition": {"linkSupport": true},
                    "typeDefinition": {"linkSupport": true},
                    "implementation": {"linkSupport": true},
                    "signatureHelp": {"signatureInformation": {"parameterInformation": {"labelOffsetSupport": true}, "activeParameterSupport": true}},
                    "diagnostic": {"dynamicRegistration": false, "relatedDocumentSupport": false},
                    "publishDiagnostics": {"versionSupport": true}
                }
            }
        })).await?;
        client.capabilities = result["capabilities"].clone();
        if result["serverInfo"]["name"] == "rust-analyzer" && client.project_quiescent.is_none() {
            client.project_quiescent = Some(false);
        }
        if client.capabilities["positionEncoding"]
            .as_str()
            .is_some_and(|value| value != "utf-16")
        {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        client.session.notify("initialized", json!({})).await?;
        client.first_index = tokio::time::Instant::now() + Duration::from_secs(1);
        if client.css_custom_data.is_some() {
            client
                .notify("css/customDataChanged", json!([[CSS_DATA_URI]]))
                .await?;
        }
        if !client.settings.is_null() {
            client
                .session
                .notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings":client.settings}),
                )
                .await?;
        }
        Ok(client)
    }

    pub(crate) async fn notify(&mut self, method: &str, params: Value) -> io::Result<()> {
        self.session.notify(method, params).await
    }

    pub(crate) async fn synchronize(
        &mut self,
        uri: &str,
        language: &str,
        text: &str,
    ) -> io::Result<()> {
        let synchronization = &self.capabilities["textDocumentSync"];
        let kind = synchronization
            .as_u64()
            .or_else(|| synchronization["change"].as_u64())
            .unwrap_or(0);
        if let Some((version, previous)) = self.documents.get(uri) {
            if previous == text {
                return Ok(());
            }
            let version = version.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
            let change = match kind {
                1 => json!({"text": text}),
                2 => {
                    let line = previous.bytes().filter(|byte| *byte == b'\n').count();
                    let character = previous
                        .rsplit('\n')
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches('\r')
                        .encode_utf16()
                        .count();
                    json!({"range": {"start": {"line": 0, "character": 0}, "end": {"line": line, "character": character}}, "text": text})
                }
                _ => return Err(io::Error::from(io::ErrorKind::Unsupported)),
            };
            self.notify("textDocument/didChange", json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [change]})).await?;
            self.documents
                .insert(uri.to_owned(), (version, text.to_owned()));
        } else {
            self.notify("textDocument/didOpen", json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}})).await?;
            // Some Sass initially validates the saved file. A change validates the open Sass draft.
            let version = if self.sass_change_after_open && language == "sass" && kind == 2 {
                let origin = json!({"line":0,"character":0});
                self.notify(
                    "textDocument/didChange",
                    json!({
                        "textDocument":{"uri":uri,"version":2},
                        "contentChanges":[{"range":{"start":origin,"end":origin},"text":""}]
                    }),
                )
                .await?;
                2
            } else {
                1
            };
            self.documents
                .insert(uri.to_owned(), (version, text.to_owned()));
        }
        self.diagnostics.remove(uri);
        self.semantic.invalidate();
        self.invalidate_hints();
        Ok(())
    }

    pub(super) async fn document_saved(
        &mut self,
        uri: &str,
        token: u64,
        previous: &str,
        saved: &str,
    ) -> io::Result<()> {
        let Some((_, open)) = self.documents.get(uri) else {
            return Ok(());
        };
        let save = &self.capabilities["textDocumentSync"]["save"];
        if !(save == true || save.is_object())
            || self
                .last_save
                .get(uri)
                .is_some_and(|latest| *latest >= token)
        {
            return Ok(());
        }
        let mut params = json!({"textDocument":{"uri":uri}});
        if save["includeText"] == true {
            params["text"] = json!(saved);
        }
        // A later edit may already be visible to this server while the disk write finishes.
        if open == previous {
            self.synchronize(uri, "", saved).await?;
        }
        self.notify("textDocument/didSave", params).await?;
        self.last_save.insert(uri.to_owned(), token);
        Ok(())
    }

    pub(crate) async fn close(&mut self, uri: &str) -> io::Result<()> {
        if self.documents.contains_key(uri) {
            self.notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": uri}}),
            )
            .await?;
            self.documents.remove(uri);
            self.last_save.remove(uri);
            self.semantic.close(uri);
            self.invalidate_hints();
            self.diagnostics.remove(uri);
        }
        Ok(())
    }

    pub(crate) async fn call(&mut self, method: &str, params: Value) -> io::Result<Value> {
        self.call_cancellable(method, params, None).await
    }

    pub(super) async fn call_cancellable(
        &mut self,
        method: &str,
        params: Value,
        cancel: Option<&tokio_util::sync::CancellationToken>,
    ) -> io::Result<Value> {
        tokio::time::timeout(
            Duration::from_secs(30),
            self.call_inner(method, params, cancel),
        )
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }

    async fn call_inner(
        &mut self,
        method: &str,
        params: Value,
        cancel: Option<&tokio_util::sync::CancellationToken>,
    ) -> io::Result<Value> {
        if cancel.is_some_and(|token| token.is_cancelled()) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let request = self.session.request(method, params).await?;
        loop {
            let message = if let Some(token) = cancel {
                tokio::select! {
                    biased;
                    _ = token.cancelled() => {
                        self.session.notify("$/cancelRequest", json!({"id":request})).await?;
                        return Err(io::ErrorKind::Interrupted.into())
                    }
                    received = self.session.receive() => received?,
                }
            } else {
                self.session.receive().await?
            };
            if message.get("method").is_some() {
                self.handle(message).await?;
                continue;
            }
            if message["id"].as_u64() == Some(request) {
                if let Some(error) = message.get("error") {
                    return Err(response_error(error));
                }
                return message
                    .get("result")
                    .cloned()
                    .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData));
            }
        }
    }

    pub(super) async fn execute_edit_command(
        &mut self,
        params: Value,
        buffers: crate::infrastructure::editor::workspace_edits::Buffers,
        proposals: tokio::sync::mpsc::Sender<super::service::actions::command::Proposal>,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> io::Result<()> {
        use super::service::actions::command::{propose, synchronize_edits};
        synchronize_edits(self, &buffers).await?;
        let mut buffers = std::sync::Arc::new(buffers);
        let mut started = std::time::SystemTime::now();
        let request = self
            .session
            .request("workspace/executeCommand", params)
            .await?;
        let mut refused = false;
        loop {
            let message = tokio::select! {
                ()=cancel.cancelled()=>return Err(io::ErrorKind::Interrupted.into()),
                result=tokio::time::timeout(Duration::from_secs(30),self.session.receive())=>result.map_err(|_|io::ErrorKind::TimedOut)??,
            };
            if message["method"] == "workspace/applyEdit"
                && let Some(id) = message.get("id")
            {
                let edit = &message["params"]["edit"];
                let applied = if !refused && self.matches_document_versions(edit) {
                    propose(edit.clone(), buffers.clone(), started, &proposals, cancel).await
                } else {
                    None
                };
                self.session
                    .respond(id.clone(), json!({"applied":applied.is_some()}))
                    .await?;
                if let Some(next) = applied {
                    synchronize_edits(self, &next).await?;
                    buffers = std::sync::Arc::new(next);
                    started = std::time::SystemTime::now();
                } else {
                    refused = true;
                }
            } else if message.get("method").is_some() {
                self.handle(message).await?;
            } else if message["id"].as_u64() == Some(request) {
                if let Some(error) = message.get("error") {
                    return Err(response_error(error));
                }
                if refused || message["result"]["applied"] == false {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                return Ok(());
            }
        }
    }

    pub(crate) async fn poll(&mut self) -> io::Result<()> {
        let message = self.session.receive().await?;
        self.handle(message).await
    }

    /// Rust may answer a definition with no targets while it loads the Cargo workspace.
    pub(super) async fn wait_for_project(
        &mut self,
        deadline: tokio::time::Instant,
        cancel: Option<&tokio_util::sync::CancellationToken>,
    ) -> io::Result<()> {
        while self.project_quiescent == Some(false) {
            if !self.poll_until(deadline, cancel).await? {
                return Err(io::ErrorKind::WouldBlock.into());
            }
        }
        Ok(())
    }

    async fn poll_until(
        &mut self,
        deadline: tokio::time::Instant,
        cancel: Option<&tokio_util::sync::CancellationToken>,
    ) -> io::Result<bool> {
        if tokio::time::Instant::now() >= deadline {
            return Ok(false);
        }
        tokio::select! {
            biased;
            ()=async {match cancel {Some(token)=>token.cancelled().await,None=>std::future::pending().await}}=>Err(io::ErrorKind::Interrupted.into()),
            result=tokio::time::timeout_at(deadline,self.poll())=>match result {Ok(result)=>result.map(|()|true),Err(_)=>Ok(false)}
        }
    }

    /// Some servers start indexing after their first empty response. Retry once after progress ends.
    pub(super) async fn finished_index(
        &mut self,
        before: u64,
        cancel: Option<&tokio_util::sync::CancellationToken>,
    ) -> io::Result<bool> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
        loop {
            if self.progress.is_empty() && self.completed_progress != before {
                return Ok(true);
            }
            let next = if self.progress.is_empty() {
                self.first_index.min(deadline)
            } else {
                deadline
            };
            if !self.poll_until(next, cancel).await? {
                return Ok(false);
            }
        }
    }

    pub(crate) async fn document_diagnostics(&mut self, uri: &str) -> io::Result<Value> {
        if self.capabilities["diagnosticProvider"].is_object() {
            let result = self
                .call(
                    "textDocument/diagnostic",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await?;
            // A server can publish compiler errors separately from the diagnostics it returns.
            let mut items = result["items"].as_array().cloned().unwrap_or_default();
            let version = self.documents.get(uri).map(|(version, _)| *version);
            if let Some(published) = self
                .diagnostics
                .current(uri, version)
                .and_then(Value::as_array)
            {
                super::merge_diagnostics(&mut items, published);
            }
            return Ok(Value::Array(items));
        }
        while let Some(message) = self.session.try_receive()? {
            self.handle(message).await?;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_millis(150);
        loop {
            let version = self.documents.get(uri).map(|(version, _)| *version);
            if let Some(value) = self.diagnostics.current(uri, version) {
                return Ok(value.clone());
            }
            match tokio::time::timeout_at(deadline, self.poll()).await {
                Ok(result) => result?,
                Err(_) => return Ok(Value::Null),
            }
        }
    }

    async fn handle(&mut self, message: Value) -> io::Result<()> {
        let Some(method) = message["method"].as_str() else {
            // A canceled request can still receive its final response.
            return Ok(());
        };
        if let Some(id) = message.get("id") {
            let result = match method {
                "fs/content"
                    if message["params"]["uri"].as_str() == Some(CSS_DATA_URI)
                        && self.css_custom_data.is_some() =>
                {
                    json!(self.css_custom_data)
                }
                "workspace/applyEdit" => json!({"applied":false}),
                "workspace/workspaceFolders" => self.folders.clone(),
                "workspace/configuration" => Value::Array(
                    message["params"]["items"]
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .map(|item| configuration(&self.settings, item["section"].as_str()))
                                .collect()
                        })
                        .unwrap_or_default(),
                ),
                "workspace/semanticTokens/refresh" => {
                    self.semantic.invalidate();
                    Value::Null
                }
                "workspace/inlayHint/refresh" => {
                    self.invalidate_hints();
                    Value::Null
                }
                "window/workDoneProgress/create" => {
                    self.progress.insert(message["params"]["token"].to_string());
                    Value::Null
                }
                "client/registerCapability" | "client/unregisterCapability" => Value::Null,
                _ => return self.session.reject(id.clone()).await,
            };
            return self.session.respond(id.clone(), result).await;
        }
        if method == "$/progress" {
            let token = message["params"]["token"].to_string();
            match message["params"]["value"]["kind"].as_str() {
                Some("begin") => {
                    self.progress.insert(token);
                }
                Some("end") if self.progress.remove(&token) => {
                    self.completed_progress = self.completed_progress.wrapping_add(1);
                }
                _ => {}
            }
        } else if method == "textDocument/publishDiagnostics" {
            self.diagnostics.publish(message["params"].clone());
        } else if method == "experimental/serverStatus"
            && let Some(ready) = message["params"]["quiescent"].as_bool()
        {
            self.project_quiescent = Some(ready);
        }
        Ok(())
    }
}

fn response_error(error: &Value) -> io::Error {
    let kind = match error["code"].as_i64() {
        Some(-32801 | -32802) => io::ErrorKind::WouldBlock,
        Some(-32800) => io::ErrorKind::Interrupted,
        Some(-32601) => io::ErrorKind::Unsupported,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(
        kind,
        error["message"]
            .as_str()
            .unwrap_or("Language server request failed"),
    )
}

#[derive(Default)]
struct Diagnostics(HashMap<url::Url, Value>);

impl Diagnostics {
    fn publish(&mut self, params: Value) {
        if let Some(key) = params["uri"].as_str().and_then(super::file_uri_key) {
            self.0.insert(key, params);
        }
    }

    fn current(&self, uri: &str, version: Option<i32>) -> Option<&Value> {
        let report = self.0.get(&super::file_uri_key(uri)?)?;
        report["version"]
            .as_i64()
            .is_none_or(|published| Some(published) == version.map(i64::from))
            .then(|| &report["diagnostics"])
    }

    fn remove(&mut self, uri: &str) {
        if let Some(key) = super::file_uri_key(uri) {
            self.0.remove(&key);
        }
    }
}

fn configuration(settings: &Value, section: Option<&str>) -> Value {
    let Some(section) = section.filter(|section| !section.is_empty()) else {
        return settings.clone();
    };
    section
        .split('.')
        .try_fold(settings, |value, key| value.get(key))
        .cloned()
        .unwrap_or_default()
}
