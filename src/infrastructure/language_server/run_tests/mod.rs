//! Ask an installed language package how to run the test under the cursor.
mod execute;
mod rustdoc;
#[cfg(test)]
mod tests;
pub(crate) use execute::{Outcome, Report, run};

use super::{
    routing::Installed,
    service::{Query, Service},
};
use crate::domain::language::{Position, build_options::BuildSelections};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) struct Runner {
    executable: PathBuf,
    adapter: String,
    method: Option<String>,
    build_names: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Format {
    Libtest,
    RustDoc,
    #[serde(skip)]
    RustDocList,
    Executable,
    GoJson,
    GoBenchmark,
    GoPackage,
    Tap,
    Junit,
    JestJson,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    Package,
    Race,
    Fuzz,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Choice {
    pub mode: Mode,
    pub name: String,
    format: Format,
    arguments: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Test {
    pub name: String,
    #[serde(skip)]
    file: PathBuf,
    #[serde(skip)]
    workspace: PathBuf,
    program: String,
    format: Format,
    directory: PathBuf,
    arguments: Vec<String>,
    #[serde(default)]
    environment: BTreeMap<String, String>,
    #[serde(default)]
    pub choices: Vec<Choice>,
}

impl Test {
    pub(crate) fn executable(
        name: String,
        file: PathBuf,
        workspace: PathBuf,
        directory: PathBuf,
        program: String,
        arguments: Vec<String>,
        environment: BTreeMap<String, String>,
    ) -> Self {
        Self {
            name,
            file,
            workspace,
            directory,
            program,
            arguments,
            environment,
            format: Format::Executable,
            choices: Vec::new(),
        }
    }
    pub(crate) fn is_executable(&self) -> bool {
        self.format == Format::Executable
    }

    pub(crate) fn choice(&self, mode: Mode) -> Option<&Choice> {
        self.choices.iter().find(|choice| choice.mode == mode)
    }

    pub(crate) fn with_choice(&self, choice: &Choice) -> Self {
        Self {
            name: choice.name.clone(),
            arguments: choice.arguments.clone(),
            format: choice.format,
            ..self.clone()
        }
    }
}

pub(crate) fn runner(
    packs: &[Installed],
    path: &Path,
    selections: Option<&BuildSelections>,
) -> Option<Runner> {
    packs
        .iter()
        .filter(|p| p.enabled && p.executable.is_absolute())
        .find_map(|pack| {
            pack.profile.routes.iter().find_map(|route| {
                route.language(path)?;
                let spec = route.test_runner()?;
                if let Some(suffix) = spec.suffix
                    && !path.file_name()?.to_str()?.ends_with(suffix)
                {
                    return None;
                }
                Some(Runner {
                    executable: pack.executable.clone(),
                    adapter: spec.adapter.to_owned(),
                    method: spec.method.map(str::to_owned),
                    build_names: route
                        .build_option()
                        .and_then(|option| selections?.get(&option))
                        .cloned()
                        .unwrap_or_default(),
                })
            })
        })
}

pub(crate) async fn discover(
    service: &mut Service,
    runner: Runner,
    root: &Path,
    file: &Path,
    text: Arc<String>,
    cursor: Position,
    cancel: CancellationToken,
) -> io::Result<Option<Test>> {
    let response = if let Some(method) = &runner.method {
        service
            .request(
                root,
                file,
                &text,
                cursor,
                Query::Cancellable(method, cancel.clone()),
            )
            .await?
    } else {
        serde_json::Value::Null
    };
    let payload = serde_json::to_vec(
        &serde_json::json!({"file":file,"text":text.as_str(),"position":cursor,"response":response,"buildNames":runner.build_names}),
    )?;
    let mut cmd = tokio::process::Command::new(&runner.executable);
    cmd.arg("--test-target")
        .arg(&runner.adapter)
        .current_dir(root)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let work = async {
        let mut child = cmd.spawn()?;
        let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let send = async {
            stdin.write_all(&payload).await?;
            drop(stdin);
            Ok(())
        };
        let read = async {
            crate::infrastructure::process::bounded(stdout, 256 * 1024)
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
        };
        let ((), bytes, status) = tokio::try_join!(send, read, child.wait())?;
        if !status.success() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let Some(mut test) = serde_json::from_slice::<Option<Test>>(&bytes)? else {
            return Ok(None);
        };
        test.file = file.to_owned();
        test.workspace = root.to_owned();
        test.directory = dunce::canonicalize(test.directory)?;
        if !test.directory.starts_with(root)
            || test.name.is_empty()
            || test.program.is_empty()
            || !test
                .program
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Some(test))
    };
    tokio::select! {
        biased;
        ()=cancel.cancelled()=>Err(io::ErrorKind::Interrupted.into()),
        result=tokio::time::timeout(Duration::from_secs(30),work)=>result.map_err(io::Error::other)?,
    }
}
