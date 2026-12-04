//! Launch a local program and inspect its paused source through DAP.
use crate::domain::debugger::{
    Adapter, Command, Configuration, Frame, Movement, Paused, Transport, Update,
};
mod config;
mod project;
#[cfg(test)]
pub(crate) use config::CONFIG_PATH;
use config::launch_arguments;
pub(crate) use config::{configurations, prepare_configuration_file};
pub(crate) use project::run_project;
use serde_json::{Value, json};
use std::{io, path::PathBuf, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
mod targets;
mod wire;
use targets::Reporter;
use wire::Wire;

async fn program(name: &str) -> io::Result<PathBuf> {
    if let Some(server) = super::language_server::discovery::discover(name, &[], None, &[], None) {
        return Ok(server.program);
    }
    #[cfg(target_os = "macos")]
    if let Ok(bytes) = super::process::run("xcrun", &["--find", name], None).await
        && let Ok(path) = std::str::from_utf8(&bytes)
    {
        let path = PathBuf::from(path.trim());
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

pub(crate) struct Launch {
    pub root: PathBuf,
    pub file: PathBuf,
    pub line: u32,
    pub config: Configuration,
    pub adapter: Adapter,
}

pub(crate) async fn run(
    launch: Launch,
    commands: mpsc::Receiver<Command>,
    updates: mpsc::Sender<Update>,
    cancel: CancellationToken,
) -> io::Result<()> {
    let wire = tokio::select! {
        biased;
        ()=cancel.cancelled()=>return Ok(()),
        r=tokio::time::timeout(Duration::from_secs(15),Wire::open(&launch.adapter,&launch.root))=>r.map_err(io::Error::other)??,
    };
    targets::drive(wire, launch, commands, updates, cancel).await
}

async fn notify(updates: &Reporter, value: Update) -> io::Result<()> {
    updates.send(value).await
}

async fn initialize(
    wire: &mut Wire,
    launch: &Launch,
    updates: &Reporter,
    child: Option<&targets::Start>,
) -> io::Result<Value> {
    let caps = wire
        .request(
            "initialize",
            json!({
                "clientID": "qiwe", "adapterID": launch.adapter.id, "pathFormat": "path",
                "linesStartAt1": true, "columnsStartAt1": true, "supportsStartDebuggingRequest":launch.adapter.child_target_key.is_some()
            }),
        )
        .await?;
    if let Some(start) = child {
        wire.send(&start.method, start.config.clone()).await?;
    } else {
        wire.send(
            "launch",
            launch_arguments(&launch.root, &launch.file, &launch.config, &launch.adapter)?,
        )
        .await?;
    }
    loop {
        let event = wire.event().await?;
        match event["event"].as_str() {
            Some("initialized") => break,
            Some("terminated" | "exited") => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => {}
        }
    }
    let line = launch
        .line
        .checked_add(1)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let points = wire
        .request(
            "setBreakpoints",
            json!({
                "source": {"path": launch.file}, "breakpoints": [{"line": line}]
            }),
        )
        .await?;
    let point = points["breakpoints"]
        .get(0)
        .cloned()
        .ok_or(io::ErrorKind::InvalidData)?;
    notify(updates, Update::Breakpoint(point["verified"] == true)).await?;
    if caps["supportsConfigurationDoneRequest"] == true {
        wire.request("configurationDone", json!({})).await?;
    }
    Ok(point["id"].clone())
}

async fn breakpoint(updates: &Reporter, id: &Value, event: &Value) -> io::Result<()> {
    let point = &event["body"]["breakpoint"];
    if !id.is_null() && point["id"] == *id {
        notify(updates, Update::Breakpoint(point["verified"] == true)).await?;
    }
    Ok(())
}

async fn stack(wire: &mut Wire, thread: i64) -> io::Result<Vec<Frame>> {
    let stack = wire
        .request(
            "stackTrace",
            json!({
                "threadId": thread, "startFrame": 0, "levels": 48
            }),
        )
        .await?;
    let frames = stack["stackFrames"]
        .as_array()
        .ok_or(io::ErrorKind::InvalidData)?
        .iter()
        .take(48)
        .filter_map(|f| {
            let line = f["line"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .and_then(|line| line.checked_sub(1));
            let source = f["source"]["path"]
                .as_str()
                .zip(line)
                .map(|(path, line)| (PathBuf::from(path), line));
            Some(Frame {
                id: f["id"].as_i64()?,
                name: f["name"].as_str()?.to_owned(),
                source,
            })
        })
        .collect::<Vec<_>>();
    if frames.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(frames)
}

async fn session(
    wire: &mut Wire,
    launch: &Launch,
    mut commands: mpsc::Receiver<Command>,
    updates: &Reporter,
    child: Option<&targets::Start>,
) -> io::Result<()> {
    let point = tokio::time::timeout(
        Duration::from_secs(60),
        initialize(wire, launch, updates, child),
    )
    .await
    .map_err(io::Error::other)??;
    notify(updates, Update::Running).await?;
    let mut paused = None;
    loop {
        let command = tokio::select! {
            event = wire.event() => {
                let packet = event?;
                match packet["event"].as_str() {
                    Some("terminated" | "exited") => return Ok(()),
                    Some("breakpoint") => breakpoint(updates, &point, &packet).await?,
                    Some("stopped") => {
                        let thread = match packet["body"]["threadId"].as_i64() {
                            Some(id) => id,
                            None => wire.request("threads",json!({})).await?["threads"][0]["id"]
                                .as_i64().ok_or(io::ErrorKind::InvalidData)?,
                        };
                        let frames = stack(wire, thread).await?;
                        let hit_requested = packet["body"]["reason"]=="breakpoint" && (
                            packet["body"]["hitBreakpointIds"].as_array().is_some_and(|ids|!point.is_null() && ids.contains(&point))
                            || frames[0].source.as_ref().is_some_and(|(file,line)|file==&launch.file && *line==launch.line)
                        );
                        if hit_requested { notify(updates,Update::Breakpoint(true)).await?; }

                        inspect(wire, updates, &frames, 0).await?;
                        paused = Some((thread, frames, 0));
                    }
                    _ => {}
                }
                continue;
            },
            command = commands.recv() => match command {
                Some(cmd) => cmd, None => return Ok(()),
            },
        };
        let Some((thread, frames, selected)) = &mut paused else {
            continue;
        };
        match command {
            Command::Move(movement) => {
                let method = match movement {
                    Movement::Continue => "continue",
                    Movement::Next => "next",
                    Movement::Into => "stepIn",
                    Movement::Out => "stepOut",
                };
                wire.request(method, json!({"threadId":thread})).await?;
                paused = None;
                notify(updates, Update::Running).await?;
            }
            Command::Frame(index) if index < frames.len() => {
                *selected = index;
                inspect(wire, updates, frames, index).await?;
            }
            Command::Frame(_) => {}
            Command::Evaluate(expression) => {
                let value = wire.request("evaluate",json!({
                    "expression": expression, "context": "watch", "frameId": frames[*selected].id
                })).await;
                let value = match value {
                    Ok(body) => body["result"]
                        .as_str()
                        .map(|s| s.chars().take(8192).collect()),
                    Err(e) if e.kind() == io::ErrorKind::Unsupported => None,
                    Err(e) => return Err(e),
                };
                notify(updates, Update::Watch(expression, value)).await?;
            }
        }
    }
}

fn is_local_scope(scope: &Value) -> bool {
    match scope["presentationHint"].as_str() {
        Some(hint) => matches!(hint, "locals" | "arguments"),
        None => scope["name"].as_str().is_some_and(|name| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "local" | "locals" | "arguments" | "parameters" | "closure"
            ) || name.starts_with("Closure (")
        }),
    }
}

async fn inspect(
    w: &mut Wire,
    updates: &Reporter,
    frames: &[Frame],
    selected: usize,
) -> io::Result<()> {
    let scopes = w
        .request("scopes", json!({"frameId":frames[selected].id}))
        .await?;
    let mut locals = Vec::new();
    for scope in scopes["scopes"].as_array().into_iter().flatten().take(16) {
        if scope["expensive"] == true || !is_local_scope(scope) {
            continue;
        }
        let Some(id) = scope["variablesReference"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let values = w
            .request(
                "variables",
                json!({"variablesReference":id,"start":0,"count":128}),
            )
            .await?;
        for v in values["variables"]
            .as_array()
            .into_iter()
            .flatten()
            .take(128usize.saturating_sub(locals.len()))
        {
            if let (Some(name), Some(value)) = (v["name"].as_str(), v["value"].as_str()) {
                locals.push((name.to_owned(), value.chars().take(2048).collect()));
            }
        }
        if locals.len() >= 128 {
            break;
        }
    }
    notify(
        updates,
        Update::Paused(Paused {
            frames: frames.to_vec(),
            selected,
            locals,
        }),
    )
    .await
}

#[cfg(test)]
mod tests;
