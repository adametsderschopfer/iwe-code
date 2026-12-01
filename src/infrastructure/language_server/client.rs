//! Initialize a server and route responses while retaining document diagnostics.

use super::Session;
use serde_json::{Value, json};
use std::{collections::HashMap, io, path::Path, time::Duration};

#[cfg(test)]
mod tests;

pub(crate) struct Client {
    session: Session,
    pub capabilities: Value,
    diagnostics: Diagnostics,
    settings: Value,
    folders: Value,
    documents: HashMap<String, (i32, String)>,
}

impl Client {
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
        )
        .await
    }

    pub(super) async fn start(
        program: &Path,
        arguments: &[String],
        root: &Path,
        initialization: Value,
        settings: Value,
    ) -> io::Result<Self> {
        let root_uri = url::Url::from_directory_path(root)
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let folders = json!([{"uri":root_uri.as_str(),"name":root.file_name().and_then(|name| name.to_str()).unwrap_or("project")}]);
        let session = Session::start(program, arguments, root)?;
        let mut client = Self {
            session,
            settings,
            folders,
            capabilities: Value::Null,
            diagnostics: Diagnostics::default(),
            documents: HashMap::new(),
        };
        let result = client.call("initialize", json!({
            "processId": std::process::id(),
            "initializationOptions": initialization,
            "rootUri": root_uri.as_str(),
            "workspaceFolders": client.folders,
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "workspace": {"configuration": true, "workspaceFolders": true},
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "completion": {"completionItem": {"snippetSupport": false, "documentationFormat": ["plaintext"]}},
                    "definition": {"linkSupport": true},
                    "publishDiagnostics": {"versionSupport": true}
                }
            }
        })).await?;
        client.capabilities = result["capabilities"].clone();
        if client.capabilities["positionEncoding"]
            .as_str()
            .is_some_and(|value| value != "utf-16")
        {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        client.session.notify("initialized", json!({})).await?;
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
        if let Some((version, previous)) = self.documents.get(uri) {
            if previous == text {
                return Ok(());
            }
            let version = version.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
            let synchronization = &self.capabilities["textDocumentSync"];
            let kind = synchronization
                .as_u64()
                .or_else(|| synchronization["change"].as_u64())
                .unwrap_or(0);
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
            self.documents.insert(uri.to_owned(), (1, text.to_owned()));
        }
        self.diagnostics.remove(uri);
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
                if message.get("error").is_some() {
                    return Err(io::Error::from(io::ErrorKind::Other));
                }
                return message
                    .get("result")
                    .cloned()
                    .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData));
            }
        }
    }

    pub(crate) async fn poll(&mut self) -> io::Result<()> {
        let message = self.session.receive().await?;
        self.handle(message).await
    }

    pub(crate) async fn document_diagnostics(&mut self, uri: &str) -> io::Result<Value> {
        if self.capabilities["diagnosticProvider"].is_object() {
            let result = self
                .call(
                    "textDocument/diagnostic",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await?;
            return Ok(result["items"].clone());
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
                "client/registerCapability"
                | "client/unregisterCapability"
                | "window/workDoneProgress/create" => Value::Null,
                _ => return self.session.reject(id.clone()).await,
            };
            return self.session.respond(id.clone(), result).await;
        }
        if method == "textDocument/publishDiagnostics" {
            self.diagnostics.publish(message["params"].clone());
        }
        Ok(())
    }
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
