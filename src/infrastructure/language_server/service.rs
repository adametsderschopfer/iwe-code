//! Reuse language sessions for requests in one project.

use super::{
    assets,
    client::Client,
    merge_diagnostics,
    routing::{self, Installed, Roots},
};
pub(crate) mod actions;
mod file_moves;
pub(crate) mod hierarchy;
use crate::domain::language::{Language, Position, embedded};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::domain::language::inlays::Hints;

pub(crate) enum Query<'a> {
    Method(&'a str),
    Cancellable(&'a str, tokio_util::sync::CancellationToken),
    WorkspaceSymbols(&'a str, tokio_util::sync::CancellationToken),
    Rename(&'a str),
    MoveFile(&'a url::Url),
    Inlays(std::ops::Range<usize>, &'a mut Option<Arc<Hints>>),
    Actions(actions::Request<'a>, tokio_util::sync::CancellationToken),
}

impl<'a> From<&'a str> for Query<'a> {
    fn from(method: &'a str) -> Self {
        Self::Method(method)
    }
}

pub(crate) use super::completions::Resolver as CompletionResolver;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NavigationSupport {
    pub actions: bool,
    pub hierarchy: bool,
    pub type_definition: bool,
    pub implementation: bool,
    pub signature: bool,
    pub outline: bool,
    pub symbols: bool,
}

#[derive(Default)]
pub(crate) struct Service {
    hierarchy_provider: Option<routing::Key>,
    configured: std::collections::BTreeMap<String, String>,
    root: PathBuf,
    clients: HashMap<routing::Key, Client>,
    command_sessions: HashMap<routing::Key, std::sync::Weak<()>>,
    cancellation: tokio_util::sync::CancellationToken,
    packs: Arc<Vec<Installed>>,
    interpreter: Option<PathBuf>,
    pub(crate) setup_issue: Option<routing::SetupIssue>,
    origins: HashMap<String, PathBuf>,
    tagged_styles: super::tagged_styles::Cache,
    buffers: Vec<(PathBuf, Arc<String>)>,
    resolver: Option<CompletionResolver>,
}

impl Service {
    /// Some workspace indexes select a whole declaration. Refine only the selected result.
    pub(crate) async fn symbol_selection(
        &mut self,
        root: &Path,
        symbol: &crate::domain::language::symbols::Symbol,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Option<crate::domain::language::Range> {
        use crate::domain::language::symbols;
        use tokio::io::AsyncReadExt;
        let range = symbol.range;
        if range.start.line == range.end.line
            && range.end.character.checked_sub(range.start.character)
                == u32::try_from(symbol.name.encode_utf16().count()).ok()
        {
            return Some(range);
        }
        let text = match self.buffers.iter().find(|(path, _)| path == &symbol.path) {
            Some((_, text)) => Arc::clone(text),
            None => {
                let limit = crate::domain::editor::LIMIT;
                let metadata = tokio::fs::metadata(&symbol.path).await.ok()?;
                if !metadata.is_file() || metadata.len() > limit as u64 {
                    return None;
                }
                let file = tokio::fs::File::open(&symbol.path).await.ok()?;
                let mut text = String::new();
                file.take(limit as u64 + 1)
                    .read_to_string(&mut text)
                    .await
                    .ok()?;
                if text.len() > limit {
                    return None;
                }
                Arc::new(text)
            }
        };
        let value = self
            .request(
                root,
                &symbol.path,
                &text,
                range.start,
                Query::Cancellable("textDocument/documentSymbol", cancel),
            )
            .await
            .ok()?;
        let pos = |p: Position| (p.line, p.character);
        let outline = symbols::read(&value, Some(&symbol.path));
        let mut matches = outline.iter().filter(|entry| {
            entry.name == symbol.name
                && entry.path == symbol.path
                && pos(range.start) <= pos(entry.range.start)
                && pos(entry.range.end) <= pos(range.end)
        });
        let candidate = matches.next()?;
        matches.next().is_none().then_some(candidate.range)
    }

    pub(crate) fn navigation_support(&self, root: &Path, path: &Path) -> NavigationSupport {
        let mut roots = Roots::default();
        let mut available = |method| {
            routing::providers(
                &self.packs,
                &mut roots,
                root,
                path,
                method,
                Language::for_path(path),
            )
            .iter()
            .any(|provider| {
                self.clients.get(&provider.key).map_or_else(
                    || provider.declares(method, &self.packs),
                    |client| supports(&client.capabilities, method),
                )
            })
        };
        NavigationSupport {
            actions: available("textDocument/codeAction"),
            hierarchy: available(hierarchy::PREPARE),
            type_definition: available("textDocument/typeDefinition"),
            implementation: available("textDocument/implementation"),
            signature: available("textDocument/signatureHelp"),
            outline: available("textDocument/documentSymbol"),
            symbols: available("workspace/symbol"),
        }
    }
    fn snapshot(&self, path: &Path, text: &str) -> Arc<String> {
        self.buffers
            .iter()
            .find(|(file, value)| file == path && value.as_str() == text)
            .map_or_else(|| Arc::new(text.to_owned()), |(_, value)| Arc::clone(value))
    }

    pub(crate) fn with_packs(packs: Arc<Vec<Installed>>, interpreter: Option<PathBuf>) -> Self {
        Self {
            packs,
            interpreter,
            ..Self::default()
        }
    }

    pub(crate) fn completion_resolver(&self) -> Option<CompletionResolver> {
        self.resolver.clone()
    }

    /// Reuse the providers synchronized during the diagnostic pass.
    pub(crate) async fn semantic_tokens(
        &mut self,
        root: &Path,
        path: &Path,
        text: &str,
    ) -> Option<Arc<crate::domain::language::semantic::Tokens>> {
        let uri = url::Url::from_file_path(path).ok()?;
        let providers = routing::providers(
            &self.packs,
            &mut Roots::default(),
            root,
            path,
            "textDocument/semanticTokens/full",
            Language::for_path(path),
        );
        for provider in providers {
            if let Some(client) = self.clients.get_mut(&provider.key) {
                let response = tokio::select! {
                    () = self.cancellation.cancelled() => return None,
                    response = client.semantic_tokens(uri.as_str(), text) => response,
                };
                if let Ok(Some(tokens)) = response {
                    return Some(tokens);
                }
            }
        }
        None
    }

    /// Request hints from a synchronized language provider for the visible part of the document.
    pub(crate) async fn inlay_hints(
        &mut self,
        root: &Path,
        path: &Path,
        text: &str,
        rows: std::ops::Range<usize>,
    ) -> Option<Arc<crate::domain::language::inlays::Hints>> {
        let mut result = None;
        self.request(
            root,
            path,
            text,
            Position {
                line: 0,
                character: 0,
            },
            Query::Inlays(rows, &mut result),
        )
        .await
        .ok()?;
        result
    }

    /// A server can invalidate its completion cache with the next completion list.
    pub(crate) async fn resolve_completion(
        &mut self,
        resolver: &CompletionResolver,
        mut item: Value,
    ) -> io::Result<Value> {
        if !self
            .resolver
            .as_ref()
            .is_some_and(|current| current.same_list(resolver))
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let key = resolver
            .provider(&mut item)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let client = self
            .clients
            .get_mut(key)
            .ok_or(io::ErrorKind::NotConnected)?;
        client.call("completionItem/resolve", item).await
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
            self.command_sessions.clear();
            self.resolver = None;
            self.origins.clear();
            self.buffers.clear();
            self.tagged_styles = Default::default();
            return;
        }
        if self.root != root || buffers.is_empty() {
            self.clients.clear();
            self.command_sessions.clear();
            self.resolver = None;
            self.origins.clear();
            self.root = root.to_owned();
        }
        let mut roots = routing::Roots::default();
        self.clients
            .retain(|key, _| key.tools_current(&self.packs, &mut roots));
        self.command_sessions
            .retain(|key, _| key.tools_current(&self.packs, &mut roots));
        self.tagged_styles.retain(&buffers);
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
    pub(crate) async fn document_saved(
        &mut self,
        path: &Path,
        token: u64,
        previous: &str,
        saved: &str,
    ) {
        let Ok(uri) = url::Url::from_file_path(path) else {
            return;
        };
        if self
            .origins
            .get(uri.as_str())
            .is_none_or(|origin| origin != path)
        {
            return;
        }
        let mut disconnected = Vec::new();
        for (key, client) in &mut self.clients {
            if client
                .document_saved(uri.as_str(), token, previous, saved)
                .await
                .is_err()
            {
                disconnected.push(key.clone());
            }
        }
        for key in disconnected {
            self.clients.remove(&key);
        }
    }
    pub(crate) fn configure(&mut self, configured: &std::collections::BTreeMap<String, String>) {
        if &self.configured != configured {
            self.clients.clear();
            self.command_sessions.clear();
            self.resolver = None;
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
        let mut actions = None;
        let mut inlays = None;
        let (method, argument, cancellation) = match query {
            Query::Inlays(rows, out) => {
                inlays = Some((rows, out));
                ("textDocument/inlayHint", None, None)
            }
            Query::Actions(request, cancel) => {
                actions = Some(request);
                ("textDocument/codeAction", None, Some(cancel))
            }
            Query::Method(method) => (method, None, None),
            Query::Cancellable(method, token) => (method, None, Some(token)),
            Query::MoveFile(target) => ("workspace/willRenameFiles", Some(target.as_str()), None),
            Query::Rename(name) => ("textDocument/rename", Some(name), None),
            Query::WorkspaceSymbols(query, token) => ("workspace/symbol", Some(query), Some(token)),
        };
        if self.root != root {
            self.clients.clear();
            self.command_sessions.clear();
            self.resolver = None;
            self.root = root.to_owned();
        }
        if method == "textDocument/completion" {
            self.resolver = None;
        }
        let language = Language::for_path(path);
        if language == Some(Language::Env) {
            return Ok(super::environment::request(root, path, text, position, method).await);
        }
        let block = if inlays.is_some() || method == "workspace/willRenameFiles" {
            None
        } else if language == Some(Language::Markdown) {
            embedded::at(text, position)
        } else if method == "textDocument/definition"
            && path.extension().is_some_and(|v| v == "svelte")
            && text.contains("<style")
            && text.contains("lang")
        {
            let snapshot = self.snapshot(path, text);
            let projection = tokio::task::spawn_blocking(move || {
                crate::domain::language::component_styles::at(&snapshot, position)
            })
            .await
            .map_err(io::Error::other)?;
            projection.filter(|block| {
                self.packs.iter().any(|pack| {
                    pack.enabled
                        && pack.profile.id
                            == match block.extension {
                                "styl" => "stylus",
                                language => language,
                            }
                })
            })
        } else if let Some(language) = language
            && matches!(method, "textDocument/completion" | "textDocument/hover")
        {
            let enabled = |id: &str| {
                self.packs
                    .iter()
                    .any(|pack| pack.enabled && pack.profile.id == id)
            };
            let styled = enabled("styled-components");
            let emotion = enabled("emotion");
            let angular = enabled("angular")
                && language == Language::TypeScript
                && text.contains("@angular/core")
                && text.contains("styles");
            if matches!(
                language,
                Language::JavaScript
                    | Language::JavaScriptReact
                    | Language::TypeScript
                    | Language::TypeScriptReact
            ) && (angular
                || (text.contains('`')
                    && ((styled && text.contains("styled-components"))
                        || (emotion && text.contains("@emotion/")))))
            {
                let snapshot = self.snapshot(path, text);
                self.tagged_styles
                    .project(
                        path,
                        snapshot,
                        language,
                        position,
                        super::tagged_styles::Hosts {
                            styled,
                            emotion,
                            angular,
                        },
                    )
                    .await
            } else {
                None
            }
        } else {
            None
        };
        let projected_path = block.as_ref().map(|block| {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            if block.editable.is_some() {
                if block.extension == "css" {
                    path.with_file_name(format!("{file}.qiwe-template.css"))
                } else {
                    path.with_file_name(format!(
                        "{file}.qiwe-style-{}.{}",
                        block.start, block.extension
                    ))
                }
            } else {
                path.with_file_name(format!(
                    "{file}.iwe-block-{}.{}",
                    block.start, block.extension
                ))
            }
        });
        if actions.is_some() && block.is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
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
        let has_providers = !providers.is_empty();
        if has_providers
            && method == "textDocument/definition"
            && let Some(native @ (Language::Go | Language::Rust)) = language
            && match native {
                Language::Go => text.contains("//go:embed") || text.contains("include"),
                _ => text.contains("include"),
            }
        {
            let snapshot = self.snapshot(server_path, server_text);
            let request = assets::native(root, path, native, snapshot, position);
            let found = if let Some(token) = &cancellation {
                tokio::select! {
                    () = token.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
                    result = request => result,
                }
            } else {
                request.await
            };
            if let Some(found) = found {
                return Ok(found);
            }
        }
        let css = language == Some(Language::Css) && has_providers;
        let variable = method == "qiwe/cssVariable";
        if (css && variable)
            || (method == "textDocument/definition" && assets::supports(server_path))
        {
            let work_root = root.to_owned();
            let work_path = path.to_owned();
            let syntax = server_path.to_owned();
            let snapshot = self.snapshot(server_path, server_text);
            let buffers = if css {
                self.buffers.clone()
            } else {
                Vec::new()
            };
            let work = tokio::task::spawn_blocking(move || {
                if css {
                    let method = if variable {
                        "qiwe/cssVariable"
                    } else {
                        "textDocument/definition"
                    };
                    super::css::request(
                        &work_root, &work_path, &snapshot, position, method, buffers,
                    )
                } else {
                    assets::definition(
                        &work_root,
                        &work_path,
                        &syntax,
                        &snapshot,
                        position,
                        has_providers,
                    )
                }
            });
            let result = if let Some(token) = &cancellation {
                tokio::select! {
                    () = token.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
                    result = work => result,
                }
            } else {
                work.await
            }
            .map_err(io::Error::other)?;
            if let Some(result) = result {
                return Ok(result);
            }
        }
        if method == "qiwe/cssVariable" {
            return Ok(Value::Null);
        }
        let mut last_error = io::ErrorKind::Unsupported.into();
        let mut answer: Option<Value> = None;
        let mut completions = None;
        for provider in providers {
            if cancellation
                .as_ref()
                .is_some_and(|token| token.is_cancelled())
            {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let key = &provider.key;
            if self
                .command_sessions
                .get(key)
                .is_some_and(|owner| owner.strong_count() > 0)
            {
                last_error = io::ErrorKind::WouldBlock.into();
                continue;
            }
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
                    launch.sass_change_after_open,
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
            if !supports(&client.capabilities, method)
                && !provider.supports_unadvertised(method, &self.packs)
            {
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
                if provider.language == "rust"
                    && (actions.is_some()
                        || matches!(
                            method,
                            "textDocument/definition"
                                | hierarchy::PREPARE
                                | "textDocument/hover"
                                | "textDocument/signatureHelp"
                                | "textDocument/implementation"
                                | "textDocument/references"
                                | "textDocument/rename"
                                | "textDocument/typeDefinition"
                                | "workspace/symbol"
                                | "workspace/willRenameFiles"
                                | "experimental/runnables"
                                | crate::domain::language::pack::RUST_MACRO_EXPANSION
                        ))
                {
                    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
                    client
                        .wait_for_project(deadline, cancellation.as_ref())
                        .await?;
                }
                if let Some((rows, out)) = inlays.as_mut() {
                    if let Some(hints) = client
                        .inlay_hints(&uri, server_text, rows.clone(), &self.cancellation)
                        .await?
                        && !hints.is_empty()
                    {
                        **out = Some(hints);
                        return Ok(Value::Bool(true));
                    }
                    return Ok(Value::Null);
                }
                if let Some(request) = actions.as_mut() {
                    if provider.language == "php" {
                        client
                            .finished_index(client.completed_progress, cancellation.as_ref())
                            .await?;
                    }
                    request
                        .collect(
                            client,
                            key,
                            key.name(&self.packs),
                            &uri,
                            cancellation.as_ref(),
                        )
                        .await?;
                    return Ok(Value::Null);
                }
                let progress = client.completed_progress;
                let mut result = perform(
                    client,
                    &uri,
                    position,
                    method,
                    argument,
                    cancellation.as_ref(),
                )
                .await?;
                if provider.language == "php"
                    && (method == "textDocument/rename"
                        || (matches!(
                            method,
                            "textDocument/definition"
                                | "textDocument/hover"
                                | "textDocument/references"
                                | "textDocument/implementation"
                                | "workspace/symbol"
                                | hierarchy::PREPARE
                        ) && (result.is_null()
                            || result.as_array().is_some_and(Vec::is_empty))))
                    && client
                        .finished_index(progress, cancellation.as_ref())
                        .await?
                {
                    result = perform(
                        client,
                        &uri,
                        position,
                        method,
                        argument,
                        cancellation.as_ref(),
                    )
                    .await?;
                }
                if method == "textDocument/rename" && client.indexing() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                if method == "textDocument/definition" && provider.language == "vue" {
                    return super::vue_events::follow(
                        client,
                        (&key.root, &self.buffers),
                        &uri,
                        server_text,
                        position,
                        result,
                        cancellation.as_ref(),
                    )
                    .await;
                }
                Ok(result)
            }
            .await;
            match result {
                // An empty response from the selected formatter means the document already matches its style.
                Ok(value) if method == "textDocument/formatting" => {
                    return Ok(if value.is_null() { json!([]) } else { value });
                }
                Err(error)
                    if method == "textDocument/formatting"
                        && error.kind() != io::ErrorKind::Unsupported =>
                {
                    return Err(error);
                }
                Ok(value) if method == "textDocument/completion" => {
                    let owner = (block.is_none()
                        && client.capabilities["completionProvider"]["resolveProvider"] == true)
                        .then_some(key);
                    completions
                        .get_or_insert_with(super::completions::Collection::default)
                        .add(value, owner);
                }
                Ok(value) if method == "textDocument/diagnostic" => {
                    let merged = answer.get_or_insert_with(|| Value::Array(Vec::new()));
                    if let (Some(target), Some(items)) = (merged.as_array_mut(), value.as_array()) {
                        merge_diagnostics(target, items);
                    }
                }
                Ok(value) => {
                    let empty = value.is_null()
                        || value.as_array().is_some_and(Vec::is_empty)
                        || value["items"].as_array().is_some_and(Vec::is_empty);
                    answer = Some(value);
                    if !empty {
                        if method == hierarchy::PREPARE {
                            self.hierarchy_provider = Some(key.clone());
                        }
                        break;
                    }
                }
                Err(error)
                    if method == "textDocument/rename"
                        && error.kind() == io::ErrorKind::WouldBlock =>
                {
                    return Err(error);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                // The process remains healthy while its project index changes.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Unsupported
                    ) =>
                {
                    last_error = error;
                }
                Err(error) => {
                    if self.resolver.as_ref().is_some_and(|r| r.owns(key)) {
                        self.resolver = None;
                    }
                    self.clients.remove(key);
                    last_error = error;
                }
            }
        }
        if let Some(completions) = completions {
            let (items, resolver) = completions.finish();
            self.resolver = resolver;
            answer = Some(items);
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
                if method != hierarchy::PREPARE
                    && let Ok(original) = url::Url::from_file_path(path)
                {
                    restore_uri(&mut value, &uri, original.as_str());
                }
            }
            value
        })
    }
}

fn supports(capabilities: &Value, method: &str) -> bool {
    let name = match method {
        "workspace/willRenameFiles" => {
            return capabilities["workspace"]["fileOperations"]["willRename"].is_object();
        }
        hierarchy::PREPARE => "callHierarchyProvider",
        "textDocument/inlayHint" => "inlayHintProvider",
        "textDocument/hover" => "hoverProvider",
        "textDocument/definition" => "definitionProvider",
        "textDocument/documentSymbol" => "documentSymbolProvider",
        "textDocument/codeLens" => "codeLensProvider",
        "workspace/symbol" => "workspaceSymbolProvider",
        "textDocument/typeDefinition" => "typeDefinitionProvider",
        "textDocument/implementation" => "implementationProvider",
        "textDocument/signatureHelp" => "signatureHelpProvider",
        "textDocument/rename" => "renameProvider",
        "textDocument/references" => "referencesProvider",
        "textDocument/completion" => "completionProvider",
        "textDocument/formatting" => "documentFormattingProvider",
        "textDocument/codeAction" => "codeActionProvider",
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
    argument: Option<&str>,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> io::Result<Value> {
    if method == "textDocument/diagnostic" {
        return client.document_diagnostics(uri).await;
    }
    if method == "workspace/willRenameFiles" {
        return file_moves::request(
            client,
            uri,
            argument.ok_or(io::ErrorKind::InvalidInput)?,
            cancel,
        )
        .await;
    }
    if method == "workspace/symbol" {
        return client
            .call_cancellable(
                method,
                json!({"query":argument.unwrap_or_default()}),
                cancel,
            )
            .await;
    }
    if matches!(
        method,
        "textDocument/documentSymbol" | "textDocument/codeLens"
    ) {
        return client
            .call_cancellable(method, json!({"textDocument":{"uri":uri}}), cancel)
            .await;
    }
    if method == "textDocument/codeAction" {
        return super::fixes::document_edits(client, uri, position, cancel).await;
    }
    let mut params = json!({"textDocument":{"uri":uri}});
    if method == "textDocument/formatting" {
        let path = url::Url::parse(uri)
            .ok()
            .and_then(|url| url.to_file_path().ok())
            .ok_or(io::ErrorKind::InvalidInput)?;
        let indentation =
            tokio::task::spawn_blocking(move || crate::infrastructure::editor::indentation(&path))
                .await
                .map_err(io::Error::other)?;
        params["options"] = json!({
            "tabSize": if indentation.tabs { indentation.tab_width } else { indentation.width },
            "insertSpaces": !indentation.tabs
        });
    } else {
        params["position"] = json!(position);
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration":false});
        }
        if let Some(name) = argument {
            params["newName"] = json!(name);
        }
    }
    let value = client.call_cancellable(method, params, cancel).await?;
    if method == "textDocument/definition"
        && (uri.ends_with(".scss") || uri.ends_with(".sass"))
        && (value.is_null() || value.as_array().is_some_and(Vec::is_empty))
        && client.capabilities["documentLinkProvider"].is_object()
    {
        let links = client
            .call_cancellable(
                "textDocument/documentLink",
                json!({"textDocument": {"uri": uri}}),
                cancel,
            )
            .await?;
        if let Some(target) = document_link_at(&links, position) {
            return Ok(target);
        }
    }
    if method == "textDocument/rename" && !client.matches_document_versions(&value) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(value)
}

fn document_link_at(links: &Value, position: Position) -> Option<Value> {
    let coordinates = |p: Position| (p.line, p.character);
    for link in links.as_array()? {
        let Some(range) = link.get("range").and_then(|value| {
            serde_json::from_value::<crate::domain::language::Range>(value.clone()).ok()
        }) else {
            continue;
        };
        if coordinates(range.start) <= coordinates(position)
            && coordinates(position) < coordinates(range.end)
            && let Some(target) = link["target"].as_str()
            && url::Url::parse(target).is_ok_and(|url| url.to_file_path().is_ok())
        {
            let start = json!({"line": 0, "character": 0});
            return Some(json!([{"uri": target, "range": {"start": start, "end": start}}]));
        }
    }
    None
}

fn edits_stay_in_block(item: &Value, block: &embedded::Block) -> bool {
    let contained = |value: &Value| {
        let Ok(range) = serde_json::from_value::<crate::domain::language::Range>(value.clone())
        else {
            return false;
        };
        let key = |p: Position| (p.line, p.character);
        if key(range.start) > key(range.end) {
            return false;
        }
        if let Some(spans) = &block.editable {
            return spans.iter().any(|span| {
                key(span.start) <= key(range.start) && key(range.end) <= key(span.end)
            });
        }
        range.start.line as usize >= block.start && (range.end.line as usize) < block.end
    };
    let within = |edit: &Value| {
        if let Some(range) = edit.get("range") {
            contained(range)
        } else {
            edit.get("insert").is_some_and(contained) && edit.get("replace").is_some_and(contained)
        }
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
