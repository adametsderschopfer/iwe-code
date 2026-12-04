//! Run a selected server command while the editor reviews its workspace edits.
use super::{Client, Followup, Service};
use crate::infrastructure::editor::workspace_edits::Buffers;
use serde_json::Value;
use std::{
    io,
    path::Path,
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

type Answer = Option<Buffers>;

#[derive(Clone, Debug)]
pub(crate) struct Reply(Arc<Mutex<Option<oneshot::Sender<Answer>>>>);
impl Reply {
    pub(crate) fn channel() -> (Self, oneshot::Receiver<Answer>) {
        let (send, receive) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(send)))), receive)
    }
    pub(crate) fn finish(&self, buffers: Answer) {
        if let Some(send) = self.0.lock().expect("edit reply").take() {
            let _ = send.send(buffers);
        }
    }
}

pub(crate) struct Proposal {
    pub edit: Value,
    pub buffers: Arc<Buffers>,
    pub started: SystemTime,
    pub reply: Reply,
}

/// A waiting command reserves only its own server. Other language requests can continue.
pub(crate) struct Running {
    client: Client,
    command: Followup,
    cancel: CancellationToken,
}
impl Service {
    pub(crate) fn take_command(&mut self, command: Followup, root: &Path) -> io::Result<Running> {
        if self.root != root
            || self
                .clients
                .get(&command.provider)
                .is_none_or(|c| !command.identity.ptr_eq(&Arc::downgrade(&c.identity)))
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let client = self
            .clients
            .remove(&command.provider)
            .ok_or(io::ErrorKind::NotConnected)?;
        self.command_sessions
            .insert(command.provider.clone(), command.identity.clone());
        Ok(Running {
            client,
            command,
            cancel: self.cancellation.child_token(),
        })
    }
    pub(crate) fn return_command(&mut self, running: Running, connected: bool) {
        let key = running.command.provider;
        if self
            .command_sessions
            .get(&key)
            .is_some_and(|owner| owner.ptr_eq(&running.command.identity))
        {
            self.command_sessions.remove(&key);
            if connected && !self.cancellation.is_cancelled() {
                self.clients.insert(key, running.client);
            }
        }
    }
}
impl Running {
    pub(crate) async fn execute(
        &mut self,
        buffers: Buffers,
        proposals: mpsc::Sender<Proposal>,
    ) -> io::Result<()> {
        let mut params = self.command.command.clone();
        if let Some(command) = params.as_object_mut() {
            command.remove("title");
        }
        self.client
            .execute_edit_command(params, buffers, proposals, &self.cancel)
            .await
    }
}

pub(in crate::infrastructure::language_server) async fn propose(
    edit: Value,
    buffers: Arc<Buffers>,
    started: SystemTime,
    updates: &mpsc::Sender<Proposal>,
    cancel: &CancellationToken,
) -> Option<Buffers> {
    let (reply, receive) = Reply::channel();
    let proposal = Proposal {
        edit,
        buffers,
        started,
        reply,
    };
    tokio::select! { ()=cancel.cancelled()=>return None, result=updates.send(proposal)=>result.ok()? }
    tokio::select! { ()=cancel.cancelled()=>None, result=receive=>result.ok().flatten() }
}

pub(in crate::infrastructure::language_server) async fn synchronize_edits(
    client: &mut Client,
    buffers: &Buffers,
) -> io::Result<()> {
    for (path, (text, _)) in buffers {
        if let Ok(uri) = url::Url::from_file_path(path)
            && client.document_version(uri.as_str()).is_some()
        {
            client.synchronize(uri.as_str(), "", text).await?;
        }
    }
    Ok(())
}
