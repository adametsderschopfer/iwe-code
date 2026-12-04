//! Exchange framed requests and events with a local debug adapter.
use super::{Adapter, Transport};
use crate::infrastructure::framing;
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use serde_json::{Value, json};
use std::{collections::VecDeque, io, net::SocketAddr, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, BufReader},
    sync::mpsc,
};

pub(super) struct Wire {
    child: Option<Box<dyn ChildWrapper>>,
    pub(super) endpoint: Option<SocketAddr>,
    pub(super) targets: Option<super::targets::Requests>,
    writer: Box<dyn AsyncWrite + Send + Unpin>,
    input: mpsc::Receiver<io::Result<Value>>,
    reader: tokio::task::JoinHandle<()>,
    events: VecDeque<Value>,
    seq: u64,
}

impl Wire {
    pub(super) async fn open(spec: &Adapter, root: &Path) -> io::Result<Self> {
        let script = spec.script.as_ref().and_then(|s| {
            let path = crate::infrastructure::paths::data_dir()?
                .join("debuggers")
                .join(&s.file);
            path.is_file().then_some((&s.runtime, path))
        });
        let (program, entry) = match script {
            Some((runtime, path)) => (super::program(runtime).await?, Some(path)),
            None => (super::program(&spec.program).await?, None),
        };
        let mut wrapped = CommandWrap::with_new(&program, |cmd| {
            if let Some(entry) = &entry {
                cmd.arg(entry);
            }
            cmd.args(&spec.args)
                .current_dir(root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(0x08000000);
        });
        wrapped.wrap(KillOnDrop);
        #[cfg(unix)]
        wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        wrapped.wrap(process_wrap::tokio::JobObject);
        let mut child = wrapped.spawn()?;
        let stdin = child.stdin().take().ok_or(io::ErrorKind::BrokenPipe)?;
        let stdout = child.stdout().take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut endpoint = None;
        let (input, writer): (
            Box<dyn AsyncRead + Send + Unpin>,
            Box<dyn AsyncWrite + Send + Unpin>,
        ) = match spec.transport {
            Transport::Stdio => (Box::new(stdout), Box::new(stdin)),
            Transport::AnnouncedPort => {
                let mut reader = BufReader::new(stdout);
                let mut announced = String::new();
                let count = (&mut reader).take(1025).read_line(&mut announced).await?;
                let address = announced
                    .split_whitespace()
                    .last()
                    .and_then(|v| v.parse::<SocketAddr>().ok())
                    .filter(|a| {
                        a.ip().is_loopback()
                            && a.port() != 0
                            && count <= 1024
                            && announced.ends_with('\n')
                    })
                    .ok_or(io::ErrorKind::InvalidData)?;
                endpoint = Some(address);
                let stream = tokio::net::TcpStream::connect(address).await?;
                tokio::spawn(async move {
                    let _ = tokio::io::copy(&mut reader, &mut tokio::io::sink()).await;
                });
                let (read, write) = stream.into_split();
                (Box::new(read), Box::new(write))
            }
        };
        Ok(Self::from_streams(input, writer, Some(child), endpoint))
    }
    pub(super) async fn connect(endpoint: SocketAddr) -> io::Result<Self> {
        let stream = tokio::net::TcpStream::connect(endpoint).await?;
        let (read, write) = stream.into_split();
        Ok(Self::from_streams(
            Box::new(read),
            Box::new(write),
            None,
            Some(endpoint),
        ))
    }
    fn from_streams(
        input: Box<dyn AsyncRead + Send + Unpin>,
        writer: Box<dyn AsyncWrite + Send + Unpin>,
        child: Option<Box<dyn ChildWrapper>>,
        endpoint: Option<SocketAddr>,
    ) -> Self {
        let (send, input_events) = mpsc::channel(32);
        let reader = tokio::spawn(async move {
            let mut input = BufReader::new(input);
            loop {
                let message = framing::read(&mut input).await;
                let last = message.is_err();
                if send.send(message).await.is_err() || last {
                    break;
                }
            }
        });
        Self {
            child,
            endpoint,
            targets: None,
            writer,
            input: input_events,
            reader,
            events: VecDeque::new(),
            seq: 0,
        }
    }

    pub(super) async fn send(&mut self, cmd: &str, args: Value) -> io::Result<u64> {
        self.seq += 1;
        framing::write(
            &mut self.writer,
            &json!({"seq":self.seq,"type":"request","command":cmd,"arguments":args}),
        )
        .await?;
        Ok(self.seq)
    }

    async fn receive(&mut self) -> io::Result<Value> {
        loop {
            let packet = self
                .input
                .recv()
                .await
                .ok_or(io::ErrorKind::UnexpectedEof)??;
            if packet["type"] == "request" {
                let accepted = self
                    .targets
                    .as_ref()
                    .is_some_and(|requests| requests.accept(&packet));
                self.seq += 1;
                framing::write(&mut self.writer,&json!({"type":"response","seq":self.seq,"request_seq":packet["seq"],"command":packet["command"],"success":accepted})).await?;
                continue;
            }
            return Ok(packet);
        }
    }

    fn stash(&mut self, p: Value) -> io::Result<()> {
        if matches!(
            p["event"].as_str(),
            Some("initialized" | "stopped" | "terminated" | "exited" | "breakpoint")
        ) {
            if self.events.len() >= 128 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.events.push_back(p);
        } else if p["type"] == "response" && p["command"] == "launch" && p["success"] == false {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(())
    }

    pub(super) async fn request(&mut self, cmd: &str, args: Value) -> io::Result<Value> {
        tokio::time::timeout(Duration::from_secs(20), async {
            let seq = self.send(cmd, args).await?;
            loop {
                let mut p = self.receive().await?;
                if p["type"] == "response" && p["request_seq"].as_u64() == Some(seq) {
                    return if p["success"] == true {
                        Ok(p["body"].take())
                    } else {
                        Err(io::ErrorKind::Unsupported.into())
                    };
                }
                self.stash(p)?;
            }
        })
        .await
        .map_err(io::Error::other)?
    }

    pub(super) async fn event(&mut self) -> io::Result<Value> {
        loop {
            if let Some(p) = self.events.pop_front() {
                return Ok(p);
            }
            let p = self.receive().await?;
            self.stash(p)?;
        }
    }

    pub(super) async fn stop(&mut self) {
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            self.request("disconnect", json!({"terminateDebuggee":true})),
        )
        .await;
        if let Some(child) = &mut self.child {
            let _ = Box::into_pin(child.kill()).await;
        }
    }
}
impl Drop for Wire {
    fn drop(&mut self) {
        self.reader.abort();
    }
}
