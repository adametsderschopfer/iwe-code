//! Run language servers through their standard input and output streams.

pub(crate) mod asset_paths;
mod assets;
pub(crate) mod client;
mod completions;
pub(crate) mod css;
pub(crate) mod dependencies;
pub(crate) mod discovery;
mod environment;
mod fixes;
pub(crate) mod routing;
pub(crate) mod run_tests;
pub(crate) mod service;
mod tagged_styles;
use super::framing as transport;
pub(crate) mod usage_previews;
pub(crate) use transport::MAX_MESSAGE_BYTES;
mod vue_events;

use serde_json::{Value, json};
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::BufReader,
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::mpsc,
};

/// Compare local document identities without changing the URI sent to a server.
fn file_uri_key(uri: &str) -> Option<url::Url> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    url::Url::from_file_path(url.to_file_path().ok()?).ok()
}

fn same_document(left: &str, right: &str) -> bool {
    left == right || file_uri_key(left).is_some_and(|key| Some(key) == file_uri_key(right))
}

pub(crate) struct Session {
    child: Child,
    input: ChildStdin,
    messages: mpsc::Receiver<io::Result<Value>>,
    reader: tokio::task::JoinHandle<()>,
    next_request: u64,
}

impl Session {
    pub(crate) fn start(program: &Path, arguments: &[String], root: &Path) -> io::Result<Self> {
        let mut command = Command::new(program);
        #[cfg(target_os = "macos")]
        {
            let paths = discovery::search_directories(std::env::var_os("PATH").as_deref());
            let path = std::env::join_paths(paths).map_err(io::Error::other)?;
            command.env("PATH", path);
        }
        let mut child = command
            .args(arguments)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if cfg!(test) {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .kill_on_drop(true)
            .spawn()?;
        let input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let (sender, messages) = mpsc::channel(128);
        let reader = tokio::spawn(read_messages(output, sender));
        Ok(Self {
            child,
            input,
            messages,
            reader,
            next_request: 0,
        })
    }

    pub(crate) async fn notify(&mut self, method: &str, params: Value) -> io::Result<()> {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await
    }

    pub(crate) async fn request(&mut self, method: &str, params: Value) -> io::Result<u64> {
        self.next_request += 1;
        let id = self.next_request;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?;
        Ok(id)
    }

    pub(crate) async fn respond(&mut self, id: Value, result: Value) -> io::Result<()> {
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": result}))
            .await
    }

    pub(crate) async fn reject(&mut self, id: Value) -> io::Result<()> {
        self.send(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not supported"}})).await
    }

    pub(crate) async fn receive(&mut self) -> io::Result<Value> {
        self.messages
            .recv()
            .await
            .ok_or(io::ErrorKind::UnexpectedEof)?
    }

    pub(super) fn try_receive(&mut self) -> io::Result<Option<Value>> {
        match self.messages.try_recv() {
            Ok(result) => result.map(Some),
            Err(mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(mpsc::error::TryRecvError::Disconnected) => {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
        }
    }

    async fn send(&mut self, message: Value) -> io::Result<()> {
        tokio::time::timeout(
            Duration::from_secs(10),
            transport::write(&mut self.input, &message),
        )
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.reader.abort();
        let _ = self.child.start_kill();
    }
}

async fn read_messages(output: ChildStdout, sender: mpsc::Sender<io::Result<Value>>) {
    let mut reader = BufReader::new(output);
    loop {
        let message = transport::read(&mut reader).await;
        let failed = message.is_err();
        if sender.send(message).await.is_err() || failed {
            break;
        }
    }
}

pub(super) fn merge_diagnostics(target: &mut Vec<serde_json::Value>, items: &[serde_json::Value]) {
    for item in items {
        let duplicate = target.iter().any(|previous| {
            [
                "range",
                "message",
                "severity",
                "code",
                "codeDescription",
                "tags",
                "relatedInformation",
            ]
            .iter()
            .all(|key| previous[*key] == item[*key])
        });
        if !duplicate {
            target.push(item.clone());
        }
    }
}
