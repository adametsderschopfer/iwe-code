//! Route debugger commands to the paused target within one local launch.
use super::{Command, Launch, Paused, Update, Wire};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;

pub(super) struct Start {
    pub method: String,
    pub config: Value,
}

#[derive(Clone)]
pub(super) struct Requests {
    adapter: String,
    target_key: String,
    sender: mpsc::Sender<Start>,
}
impl Requests {
    pub(super) fn accept(&self, packet: &Value) -> bool {
        if packet["command"] != "startDebugging" {
            return false;
        }
        let args = &packet["arguments"];
        let Some(method @ ("attach" | "launch")) = args["request"].as_str() else {
            return false;
        };
        let config = &args["configuration"];
        let Some(id) = config[&self.target_key]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() < 512)
        else {
            return false;
        };
        if config["type"].as_str() != Some(&self.adapter) {
            return false;
        }
        let mut inherited = json!({"type":self.adapter,"name":config["name"]});
        inherited[&self.target_key] = json!(id);
        self.sender
            .try_send(Start {
                method: method.to_owned(),
                config: inherited,
            })
            .is_ok()
    }
}

pub(super) struct Reporter {
    id: u64,
    sender: mpsc::Sender<(u64, Update)>,
}
impl Reporter {
    pub(super) async fn send(&self, value: Update) -> io::Result<()> {
        self.sender
            .send((self.id, value))
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

struct Target {
    commands: mpsc::Sender<Command>,
    paused: Option<Paused>,
    verified: bool,
}
struct Group {
    launch: Arc<Launch>,
    jobs: JoinSet<(u64, io::Result<()>)>,
    entries: BTreeMap<u64, Target>,
    endpoint: Option<SocketAddr>,
    requests: Option<Requests>,
    sender: mpsc::Sender<(u64, Update)>,
    cancel: CancellationToken,
    active: Option<u64>,
    next: u64,
}
impl Group {
    fn add(&mut self, mut wire: Wire, start: Option<Start>) {
        let id = self.next;
        self.next += 1;
        wire.targets = self.requests.clone();
        let (commands, input) = mpsc::channel(8);
        self.entries.insert(
            id,
            Target {
                commands,
                paused: None,
                verified: false,
            },
        );
        let launch = self.launch.clone();
        let cancel = self.cancel.clone();
        let reporter = Reporter {
            id,
            sender: self.sender.clone(),
        };
        self.jobs.spawn(async move {
            let result = tokio::select! {
                biased;
                ()=cancel.cancelled()=>Ok(()),
                r=super::session(&mut wire,&launch,input,&reporter,start.as_ref())=>r,
            };
            wire.stop().await;
            (id, result)
        });
    }

    async fn show_paused_or_running(&mut self, out: &mpsc::Sender<Update>) -> io::Result<()> {
        self.active = None;
        if let Some((&id, target)) = self.entries.iter().find(|(_, t)| t.paused.is_some())
            && let Some(p) = &target.paused
        {
            self.active = Some(id);
            display(out, Update::Breakpoint(target.verified)).await?;
            return display(out, Update::Paused(p.clone())).await;
        }
        display(out, Update::Running).await
    }

    async fn update(
        &mut self,
        id: u64,
        value: Update,
        out: &mpsc::Sender<Update>,
    ) -> io::Result<()> {
        let Some(target) = self.entries.get_mut(&id) else {
            return Ok(());
        };
        match value {
            Update::Breakpoint(verified) => {
                target.verified = verified;
                if self.active.is_none_or(|active| active == id) {
                    display(out, Update::Breakpoint(verified)).await?;
                }
            }
            Update::Running => {
                target.paused = None;
                if self.active == Some(id) || self.active.is_none() {
                    self.show_paused_or_running(out).await?;
                }
            }
            Update::Paused(p) => {
                target.paused = Some(p.clone());
                if self.active.is_none_or(|active| active == id) {
                    self.active = Some(id);
                    display(out, Update::Breakpoint(target.verified)).await?;
                    display(out, Update::Paused(p)).await?;
                }
            }
            Update::Watch(_, _) if self.active == Some(id) => display(out, value).await?,
            Update::Watch(_, _) => {}
        }
        Ok(())
    }

    async fn handle(
        &mut self,
        mut commands: mpsc::Receiver<Command>,
        out: mpsc::Sender<Update>,
        mut messages: mpsc::Receiver<(u64, Update)>,
        mut starts: mpsc::Receiver<Start>,
    ) -> io::Result<()> {
        loop {
            tokio::select! {
                biased;
                ()=self.cancel.cancelled()=>return Ok(()),
                Some((id,value))=messages.recv()=>self.update(id,value,&out).await?,
                job=self.jobs.join_next()=>{
                    let (id,result)=job.ok_or(io::ErrorKind::BrokenPipe)?.map_err(io::Error::other)?;
                    self.entries.remove(&id);
                    if id==0{return result}
                    result?;
                    if self.active==Some(id){self.show_paused_or_running(&out).await?;}
                }
                Some(start)=starts.recv()=>{
                    let endpoint=self.endpoint.ok_or(io::ErrorKind::InvalidInput)?;
                    if self.entries.len()>=32{return Err(io::ErrorKind::InvalidData.into());}
                    let wire=tokio::time::timeout(Duration::from_secs(5),Wire::connect(endpoint)).await.map_err(io::Error::other)??;
                    self.add(wire,Some(start));
                }
                command=commands.recv()=>{
                    let Some(cmd)=command else{return Ok(())};
                    if let Some(target)=self.active.and_then(|id|self.entries.get(&id)){
                        let _=target.commands.send(cmd).await;
                    }
                }
            }
        }
    }
}

async fn display(out: &mpsc::Sender<Update>, value: Update) -> io::Result<()> {
    out.send(value)
        .await
        .map_err(|_| io::ErrorKind::BrokenPipe.into())
}

pub(super) async fn drive(
    root: Wire,
    launch: Launch,
    commands: mpsc::Receiver<Command>,
    out: mpsc::Sender<Update>,
    cancel: CancellationToken,
) -> io::Result<()> {
    let (sender, messages) = mpsc::channel(32);
    let (start, starts) = mpsc::channel(16);
    let requests = launch
        .adapter
        .child_target_key
        .as_ref()
        .map(|key| Requests {
            adapter: launch.adapter.id.clone(),
            target_key: key.clone(),
            sender: start,
        });
    let mut group = Group {
        launch: Arc::new(launch),
        jobs: JoinSet::new(),
        entries: BTreeMap::new(),
        endpoint: root.endpoint,
        requests,
        sender,
        cancel: cancel.child_token(),
        active: None,
        next: 0,
    };
    group.add(root, None);
    let result = group.handle(commands, out, messages, starts).await;
    group.cancel.cancel();
    while group.jobs.join_next().await.is_some() {}
    result
}

#[cfg(test)]
mod tests;
