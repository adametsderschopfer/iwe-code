//! Describe project launch settings and source-level debugger actions.
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Transport {
    Stdio,
    AnnouncedPort,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Adapter {
    pub id: String,
    pub example_program: String,
    pub commands: Option<ProjectCommands>,
    #[serde(skip)]
    pub build_flags: Vec<String>,
    #[serde(default)]
    pub script: Option<Script>,
    pub child_target_key: Option<String>,
    #[serde(default)]
    pub launch_defaults: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub supports_listen: bool,
    pub program: String,
    pub args: Vec<String>,
    pub transport: Transport,
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectCommands {
    pub runtime: Option<String>,
    pub run: BTreeMap<String, Vec<String>>,
    pub build: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProjectAction {
    Run,
    Build,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Script {
    pub runtime: String,
    pub file: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Configuration {
    pub name: String,
    #[serde(rename = "type")]
    pub adapter: String,
    #[serde(default)]
    pub program: PathBuf,
    #[serde(default)]
    pub listen: bool,
    pub port: Option<u16>,
    pub runtime_executable: Option<PathBuf>,
    #[serde(default)]
    pub runtime_args: Vec<String>,
    #[serde(default)]
    pub path_mappings: BTreeMap<String, PathBuf>,
    #[serde(default)]
    pub cwd: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    pub run_command: Option<Vec<String>>,
    pub build_command: Option<Vec<String>>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub mode: Option<String>,
    #[serde(default)]
    pub out_files: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub id: i64,
    pub name: String,
    pub source: Option<(PathBuf, u32)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Paused {
    pub frames: Vec<Frame>,
    pub selected: usize,
    pub locals: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Movement {
    Continue,
    Next,
    Into,
    Out,
}

#[derive(Clone, Debug)]
pub(crate) enum Command {
    Move(Movement),
    Frame(usize),
    Evaluate(String),
}

#[derive(Clone, Debug)]
pub(crate) enum Update {
    Breakpoint(bool),
    Running,
    Paused(Paused),
    Watch(String, Option<String>),
}

impl std::fmt::Debug for Configuration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Configuration")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
