//! Review a command from the installed project reader and report actual package file changes.
#[cfg(test)]
mod tests;
use super::Reader;
use crate::{domain::Failure, infrastructure::process};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::io::AsyncReadExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Action {
    Add,
    Update,
    Remove,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Request {
    pub action: Action,
    pub name: String,
    pub version: String,
    pub alias: String,
    pub kind: String,
    pub platform: Option<String>,
    pub resolved: String,
}

#[derive(Debug, Deserialize)]
struct Command {
    program: String,
    arguments: Vec<String>,
    files: Vec<PathBuf>,
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub directory: PathBuf,
    pub root: PathBuf,
    command: Command,
    snapshots: Vec<Option<Vec<u8>>>,
}

impl Plan {
    pub fn files(&self) -> &[PathBuf] {
        &self.command.files
    }
    pub fn display(&self) -> String {
        std::iter::once(&self.command.program)
            .chain(&self.command.arguments)
            .map(|arg| {
                if arg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-._/@:=".contains(c))
                {
                    arg.clone()
                } else {
                    format!("{arg:?}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const LIMIT: u64 = 32 * 1024 * 1024;

async fn snapshot(root: &Path, path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    let parent = path.parent().ok_or(Failure::Access)?;
    let directory = tokio::fs::canonicalize(parent)
        .await
        .map_err(|_| Failure::Access)?;
    if !dunce::simplified(&directory).starts_with(root) {
        return Err(Failure::Access);
    }
    match tokio::fs::symlink_metadata(path).await {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(meta) if meta.is_file() && meta.len() <= LIMIT => {}
        Ok(meta) if meta.len() > LIMIT => return Err(Failure::TooLarge),
        _ => return Err(Failure::Read),
    }
    let file = tokio::fs::File::open(path)
        .await
        .map_err(|_| Failure::Read)?;
    let mut bytes = vec![];
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| Failure::Read)?;
    (bytes.len() as u64 <= LIMIT)
        .then_some(Some(bytes))
        .ok_or(Failure::TooLarge)
}

pub(crate) async fn prepare(
    reader: &Reader,
    root: &Path,
    manifest: &Path,
    request: Request,
) -> Result<Arc<Plan>, Failure> {
    let root = tokio::fs::canonicalize(root)
        .await
        .map_err(|_| Failure::Access)?;
    let root = dunce::simplified(&root).to_owned();
    let manifest = tokio::fs::canonicalize(manifest)
        .await
        .map_err(|_| Failure::Read)?;
    let manifest = dunce::simplified(&manifest);
    let directory = manifest
        .parent()
        .filter(|p| p.starts_with(&root))
        .ok_or(Failure::Access)?
        .to_owned();
    let data = serde_json::to_string(&request).map_err(|_| Failure::Read)?;
    let bytes = process::run_with_output_limit(
        reader.executable.to_str().ok_or(Failure::MissingTool)?,
        &["--dependency-command", &reader.adapter, &data],
        Some(&directory),
        Duration::from_secs(15),
        &[],
        2 * 1024 * 1024,
    )
    .await?;
    let mut command: Command = serde_json::from_slice(&bytes).map_err(|_| Failure::Read)?;
    if command.arguments.is_empty()
        || command.arguments.len() > 32
        || command.files.len() > 4096
        || command.program.is_empty()
        || !command
            .program
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || command
            .arguments
            .iter()
            .any(|s| s.is_empty() || s.len() > 2048 || s.chars().any(char::is_control))
    {
        return Err(Failure::Read);
    }
    for path in &mut command.files {
        *path = dunce::simplified(path).to_owned();
        if !path.starts_with(&root)
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(Failure::Access);
        }
    }
    if !command.files.iter().any(|p| p == manifest) {
        return Err(Failure::Read);
    }
    let mut snapshots = vec![];
    let mut total = 0;
    for file in &command.files {
        let contents = snapshot(&root, file).await?;
        total += contents.as_ref().map_or(0, Vec::len);
        if total > 128 * 1024 * 1024 {
            return Err(Failure::TooLarge);
        }
        snapshots.push(contents);
    }
    Ok(Arc::new(Plan {
        root,
        directory,
        command,
        snapshots,
    }))
}

#[derive(Debug)]
pub(crate) struct Change {
    pub path: PathBuf,
    pub preview: String,
}

#[derive(Debug)]
pub(crate) struct Report {
    pub result: Result<(), Failure>,
    pub changes: Vec<Change>,
}

async fn run_manager(plan: &Plan) -> Result<(), Failure> {
    use crate::infrastructure::language_server::discovery;
    let name = plan.command.program.clone();
    let tool = tokio::task::spawn_blocking(move || {
        let node_package =
            matches!(name.as_str(), "npm" | "pnpm" | "yarn").then_some(name.as_str());
        discovery::discover(&name, &[], node_package, &[], None).or_else(|| {
            if cfg!(windows) && node_package.is_some() {
                discovery::discover(&name, &[], Some("corepack"), &[], None)
            } else {
                None
            }
        })
    })
    .await
    .map_err(|_| Failure::Unavailable)?
    .ok_or(Failure::MissingTool)?;
    let args: Vec<_> = tool
        .arguments
        .iter()
        .chain(&plan.command.arguments)
        .map(String::as_str)
        .collect();
    process::run_with_env(
        tool.program.to_str().ok_or(Failure::MissingTool)?,
        &args,
        Some(&plan.directory),
        Duration::from_secs(600),
        &[("CI", "1"), ("COMPOSER_NO_INTERACTION", "1")],
    )
    .await
    .map(|_| ())
}

pub(crate) async fn apply(plan: Arc<Plan>) -> Report {
    let mut report = Report {
        result: Ok(()),
        changes: vec![],
    };
    for (path, original) in plan.files().iter().zip(&plan.snapshots) {
        match snapshot(&plan.root, path).await {
            Ok(current) if &current == original => {}
            _ => {
                report.result = Err(Failure::Storage);
                return report;
            }
        }
    }
    report.result = run_manager(&plan).await;
    for (i, (path, original)) in plan.files().iter().zip(&plan.snapshots).enumerate() {
        let current = match snapshot(&plan.root, path).await {
            Ok(current) => current,
            Err(error) => {
                report.result = Err(error);
                continue;
            }
        };
        if &current == original {
            continue;
        }
        let source = Arc::clone(&plan);
        let preview = tokio::task::spawn_blocking(move || {
            let before = source.snapshots[i].as_deref().unwrap_or_default();
            let after = current.as_deref().unwrap_or_default();
            let (Ok(before), Ok(after)) = (std::str::from_utf8(before), std::str::from_utf8(after))
            else {
                return String::new();
            };
            let diff = similar::TextDiff::configure()
                .timeout(Duration::from_millis(150))
                .diff_lines(before, after);
            let mut rows = vec![];
            for change in diff
                .iter_all_changes()
                .filter(|c| c.tag() != similar::ChangeTag::Equal)
                .take(33)
            {
                if rows.len() == 32 {
                    rows.push("…".to_owned());
                    break;
                }
                let mut line = change.value().trim_end().chars();
                let part: String = line.by_ref().take(180).collect();
                rows.push(format!(
                    "{}{part}{}",
                    change.tag(),
                    if line.next().is_some() { "…" } else { "" }
                ));
            }
            rows.join("\n")
        })
        .await
        .unwrap_or_default();
        report.changes.push(Change {
            path: path.clone(),
            preview,
        });
    }
    report
}
