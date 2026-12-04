//! Resolve installed language profiles within the selected project.

use super::discovery;
pub(crate) mod detection;

use crate::domain::language::{
    Language,
    pack::{self, Profile, Route},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Installed {
    pub profile: Profile,
    pub enabled: bool,
    pub executable: PathBuf,
}

pub(crate) fn load(paths: Vec<(PathBuf, PathBuf, bool)>) -> io::Result<Vec<Installed>> {
    paths
        .into_iter()
        .map(|(path, executable, enabled)| {
            let mut bytes = Vec::new();
            fs::File::open(path)?
                .take(pack::MAX_PROFILE as u64 + 1)
                .read_to_end(&mut bytes)?;
            Ok(Installed {
                profile: pack::parse(&bytes)?,
                executable,
                enabled,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Source {
    Legacy(&'static str),
    Package(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    source: Source,
    pub root: PathBuf,
    project_tools: u16,
}

pub(super) struct Provider {
    pub key: Key,
    pub language: String,
    legacy: Option<Language>,
}

#[derive(Default)]
pub(super) struct Roots {
    files: HashMap<PathBuf, bool>,
    dependencies: HashMap<PathBuf, Value>,
}

pub(super) fn read_manifest(path: &Path) -> Value {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(1_048_577).read_to_end(&mut bytes))
        .ok()
        .filter(|size| *size <= 1_048_576)
        .and_then(|_| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn package_manifest(markers: &[String]) -> (&'static str, &'static [&'static str]) {
    if markers.iter().any(|name| name == "composer.json") {
        ("composer.json", &["require", "require-dev"])
    } else {
        (
            "package.json",
            &[
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ],
        )
    }
}

impl Roots {
    fn root(&mut self, workspace: &Path, path: &Path, route: &Route) -> Option<PathBuf> {
        let ancestors = path
            .parent()?
            .ancestors()
            .take_while(|dir| dir.starts_with(workspace));
        for dir in ancestors {
            let marked = route.root_files.iter().any(|file| {
                *self
                    .files
                    .entry(dir.join(file))
                    .or_insert_with_key(|path| path.is_file())
            });
            if !(marked || dir == workspace && route.root_files.is_empty()) {
                continue;
            }
            if !route.requires_packages.is_empty() {
                let (manifest, fields) = package_manifest(&route.root_files);
                let package = self
                    .dependencies
                    .entry(dir.join(manifest))
                    .or_insert_with_key(|path| read_manifest(path));
                let matches = fields.iter().any(|field| {
                    route
                        .requires_packages
                        .iter()
                        .any(|name| package[*field].get(name).is_some())
                });
                if !matches {
                    return None;
                }
            }
            return Some(dir.to_owned());
        }
        None
    }

    fn active_tools(&mut self, root: &Path, route: &Route) -> u16 {
        let settings = route
            .server
            .project_tool_settings_file
            .as_ref()
            .map(|file| {
                &*self
                    .dependencies
                    .entry(root.join(file))
                    .or_insert_with_key(|path| read_manifest(path))
            });
        let mut mask = 0;
        for (index, tool) in route.server.project_tools.iter().enumerate() {
            let mut exists = |file: &str| {
                *self
                    .files
                    .entry(root.join(file))
                    .or_insert_with_key(|p| p.is_file())
            };
            if !settings.is_some_and(|s| s[&tool.enable_option] == false)
                && tool.root_files.iter().any(|name| exists(name))
                && exists(&tool.executable)
            {
                mask |= 1 << index;
            }
        }
        mask
    }
}

pub(super) fn providers(
    profiles: &[Installed],
    roots: &mut Roots,
    workspace: &Path,
    path: &Path,
    method: &str,
    legacy: Option<Language>,
) -> Vec<Provider> {
    let mut found = Vec::new();
    let mut covered = false;
    for (p, installed) in profiles.iter().enumerate() {
        for (r, route) in installed.profile.routes.iter().enumerate() {
            let Some(language) = route.language(path) else {
                continue;
            };
            let same_program = legacy
                .and_then(Language::server_command)
                .is_some_and(|(name, _)| route.server.program.as_deref() == Some(name));
            if !installed.enabled {
                covered |= same_program;
                continue;
            }
            let base_method =
                route.methods.is_empty() || route.methods.iter().any(|item| item == method);
            if !base_method
                && !route
                    .server
                    .project_tools
                    .iter()
                    .any(|t| t.methods.iter().any(|m| m == method))
            {
                continue;
            }
            if method == crate::domain::language::pack::RUST_MACRO_EXPANSION
                && !route.expands_macros()
            {
                continue;
            }
            let Some(root) = roots.root(workspace, path, route) else {
                continue;
            };
            let project_tools = roots.active_tools(&root, route);
            if !base_method
                && !route.server.project_tools.iter().enumerate().any(|(i, t)| {
                    project_tools & (1 << i) != 0 && t.methods.iter().any(|m| m == method)
                })
            {
                continue;
            }
            covered |= same_program;
            found.push((
                route.priority,
                Provider {
                    key: Key {
                        source: Source::Package(p, r),
                        root,
                        project_tools,
                    },
                    language: language.to_owned(),
                    legacy,
                },
            ));
        }
    }
    found.sort_by_key(|(priority, _)| std::cmp::Reverse(*priority));
    let mut providers: Vec<_> = found.into_iter().map(|(_, provider)| provider).collect();
    if !covered
        && method != crate::domain::language::pack::RUST_MACRO_EXPANSION
        && let Some(language) = legacy
        && language.server_command().is_some()
    {
        providers.push(Provider {
            key: Key {
                source: Source::Legacy(language.provider().id),
                root: workspace.to_owned(),
                project_tools: 0,
            },
            language: language.id().to_owned(),
            legacy,
        });
    }
    providers
}

#[derive(Clone, Debug)]
pub(crate) enum SetupIssue {
    Program(String),
    Version(String),
    Dependency(String),
    TypeScriptSdk,
    Interpreter,
    Adapter,
}

impl std::fmt::Display for SetupIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Language support setup: {self:?}")
    }
}
impl std::error::Error for SetupIssue {}
impl SetupIssue {
    fn error(self) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, self)
    }
}

pub(super) struct Launch {
    pub server: discovery::Server,
    pub initialization: Value,
    pub settings: Value,
    pub sass_change_after_open: bool,
}

impl Key {
    pub(super) fn tools_current(&self, packs: &[Installed], roots: &mut Roots) -> bool {
        match self.source {
            Source::Legacy(_) => true,
            Source::Package(p, r) => {
                self.project_tools == roots.active_tools(&self.root, &packs[p].profile.routes[r])
            }
        }
    }
    pub(super) fn name<'a>(&self, packs: &'a [Installed]) -> &'a str {
        match self.source {
            Source::Legacy(id) => id,
            Source::Package(i, _) => &packs[i].profile.id,
        }
    }
}

impl Provider {
    /// Make a specialized route available before its first request starts the server.
    pub(super) fn declares(&self, method: &str, profiles: &[Installed]) -> bool {
        let Source::Package(package, route) = self.key.source else {
            return false;
        };
        profiles[package].profile.routes[route]
            .methods
            .iter()
            .any(|item| item == method)
    }

    /// Automatically trying a bundled default does not opt the user into setup notices.
    pub(super) fn setup_requested(&self, configured: &BTreeMap<String, String>) -> bool {
        match self.key.source {
            Source::Package(..) => true,
            Source::Legacy(id) => configured.contains_key(id),
        }
    }

    pub(super) fn supports_unadvertised(&self, method: &str, profiles: &[Installed]) -> bool {
        // The HTML, CSS, and JSON servers omit completionProvider when snippetSupport is false.
        // They still answer with plain items and documentation. The editor filters snippet edits.
        let profile = match self.key.source {
            Source::Legacy(_) => self.legacy.map(Language::provider),
            Source::Package(package, route) => {
                let program = profiles[package].profile.routes[route]
                    .server
                    .program
                    .as_deref();
                program.and_then(|name| {
                    crate::domain::language::compatibility()
                        .iter()
                        .find(|entry| entry.program == Some(name))
                })
            }
        };
        profile.is_some_and(|entry| entry.unadvertised_methods.contains(&method))
    }

    pub fn launch(
        &self,
        profiles: &[Installed],
        configured: &BTreeMap<String, String>,
        workspace: &Path,
        python: Option<&Path>,
    ) -> io::Result<Launch> {
        let managed = discovery::managed_directories().ok_or(io::ErrorKind::NotFound)?;
        let Source::Package(p, r) = self.key.source else {
            let language = self.legacy.ok_or(io::ErrorKind::Unsupported)?;
            let server = discovery::discover_configured(
                language,
                &managed,
                configured.get(language.provider().id).map(String::as_str),
            )
            .filter(|server| server.program.is_file())
            .ok_or_else(|| {
                SetupIssue::Program(
                    language
                        .provider()
                        .program
                        .unwrap_or(language.id())
                        .to_owned(),
                )
                .error()
            })?;
            return Ok(Launch {
                server,
                sass_change_after_open: false,
                initialization: server_initialization(
                    language.server_command().map(|(program, _)| program),
                    json!({"provideFormatter":true}),
                ),
                settings: server_settings(
                    language.server_command().map(|(program, _)| program),
                    Value::Null,
                ),
            });
        };
        let installed = &profiles[p];
        let spec = &installed.profile.routes[r].server;
        let root = &self.key.root;
        let project_directories = root
            .ancestors()
            .take_while(|dir| dir.starts_with(workspace));
        for module in &spec.requires_node_modules {
            if !project_directories.clone().any(|dir| {
                dir.join("node_modules")
                    .join(module)
                    .join("package.json")
                    .is_file()
            }) {
                return Err(SetupIssue::Dependency(module.clone()).error());
            }
        }
        let sdk = project_directories
            .map(|dir| dir.join("node_modules/typescript/lib"))
            .find(|dir| dir.join("typescript.js").is_file());
        let interpreter = python.map(Path::to_owned).or_else(|| {
            [".venv", "venv"]
                .iter()
                .map(|name| {
                    root.join(name).join(if cfg!(windows) {
                        "Scripts/python.exe"
                    } else {
                        "bin/python"
                    })
                })
                .find(|path| path.is_file())
        });
        let needs_sdk = spec
            .args
            .iter()
            .any(|argument| argument.contains("${typescriptSdk}"))
            || spec
                .initialization_options
                .to_string()
                .contains("${typescriptSdk}")
            || spec.settings.to_string().contains("${typescriptSdk}");
        if needs_sdk && sdk.is_none() {
            return Err(SetupIssue::TypeScriptSdk.error());
        }
        if spec.settings.to_string().contains("${pythonInterpreter}")
            && interpreter.as_ref().is_some_and(|p| !p.is_file())
        {
            return Err(SetupIssue::Interpreter.error());
        }
        let expand = |text: &str| -> Option<String> {
            let mut text = text.replace("${root}", dunce::simplified(root).to_str()?);
            for (key, path) in [
                ("${typescriptSdk}", sdk.as_deref()),
                ("${pythonInterpreter}", interpreter.as_deref()),
            ] {
                if text.contains(key) {
                    text = text.replace(key, dunce::simplified(path?).to_str()?);
                }
            }
            Some(text)
        };
        let args = spec
            .args
            .iter()
            .map(|arg| expand(arg).ok_or(io::ErrorKind::NotFound))
            .collect::<Result<Vec<_>, _>>()?;
        let server = if let Some(program) = &spec.program {
            let override_path = configured.get(&installed.profile.id).or_else(|| {
                self.legacy
                    .filter(|language| {
                        language
                            .server_command()
                            .is_some_and(|(name, _)| name == program)
                    })
                    .and_then(|language| configured.get(language.provider().id))
            });
            let arguments: Vec<_> = args.iter().map(String::as_str).collect();
            discovery::discover(
                program,
                &arguments,
                spec.npm_package.as_deref(),
                &managed,
                override_path.map(String::as_str),
            )
            .filter(|server| server.program.is_file())
            .ok_or_else(|| SetupIssue::Program(program.clone()).error())?
        } else {
            if !installed.executable.is_file() {
                return Err(SetupIssue::Adapter.error());
            }
            discovery::Server {
                program: installed.executable.clone(),
                arguments: args,
            }
        };
        if let (Some(package), Some(required)) = (&spec.npm_package, &spec.npm_version)
            && let Some(installed) = server.npm_version(package)
            && !required.matches(&installed)
        {
            return Err(SetupIssue::Version(format!("{package} {required}")).error());
        }
        let mut initialization =
            expand_value(&spec.initialization_options, &expand).unwrap_or_default();
        for (index, tool) in spec.project_tools.iter().enumerate() {
            if self.key.project_tools & (1 << index) != 0 {
                initialization[&tool.enable_option] = Value::Bool(true);
            }
        }
        let mut settings = expand_value(&spec.settings, &expand).unwrap_or_default();
        if let Some(options) = &spec.project_settings {
            project_settings(root, options, &mut initialization, &mut settings);
        }
        Ok(Launch {
            server,
            sass_change_after_open: spec.program.as_deref() == Some("some-sass-language-server"),
            initialization: server_initialization(spec.program.as_deref(), initialization),
            settings: server_settings(spec.program.as_deref(), settings),
        })
    }
}

/// Forward only the scalar choices declared by the installed language package.
fn project_settings(
    root: &Path,
    spec: &pack::ProjectSettings,
    init: &mut Value,
    settings: &mut Value,
) {
    let path = root.join(&spec.file);
    let Ok(metadata) = fs::metadata(&path) else {
        return;
    };
    if !metadata.is_file() || metadata.len() > 256 * 1024 {
        return;
    }
    let mut text = String::new();
    if fs::File::open(&path)
        .and_then(|f| f.take(256 * 1024 + 1).read_to_string(&mut text))
        .is_err()
        || text.len() > 256 * 1024
    {
        return;
    }
    let data: Option<Value> = if spec.file.ends_with(".toml") {
        toml::from_str(&text).ok()
    } else {
        serde_json::from_str(&text).ok()
    };
    let Some(data) = data else { return };
    fn insert(root: &mut Value, key: &str, value: &Value) {
        let mut dest = root;
        for part in key.split('.') {
            if !(dest.is_null() || dest.is_object()) {
                return;
            }
            dest = &mut dest[part];
        }
        *dest = value.clone();
    }
    for (key, choices) in &spec.choices {
        if let Some(value) = key.split('.').try_fold(&data, |v, k| v.get(k))
            && choices.contains(value)
        {
            insert(init, key, value);
            insert(&mut settings[&spec.section], key, value);
        }
    }
}

fn server_initialization(program: Option<&str>, mut options: Value) -> Value {
    // The syntax-only worker returns partial project renames and completions during cold startup.
    if program == Some("typescript-language-server")
        && (options.is_null() || options.is_object())
        && (options["tsserver"].is_null() || options["tsserver"].is_object())
        && options["tsserver"]["useSyntaxServer"].is_null()
    {
        options["tsserver"]["useSyntaxServer"] = json!("never");
    }
    options
}

fn server_settings(program: Option<&str>, mut settings: Value) -> Value {
    if program == Some("vscode-css-language-server") {
        for language in ["css", "scss", "less"] {
            if settings[language].is_null() {
                settings[language] = json!({});
            }
        }
    }
    settings
}

fn expand_value(value: &Value, expand: &impl Fn(&str) -> Option<String>) -> Option<Value> {
    match value {
        Value::String(text) => expand(text).map(Value::String),
        Value::Object(object) => Some(Value::Object(
            object
                .iter()
                .filter_map(|(key, val)| Some((key.clone(), expand_value(val, expand)?)))
                .collect(),
        )),
        Value::Array(array) => Some(Value::Array(
            array
                .iter()
                .filter_map(|value| expand_value(value, expand))
                .collect(),
        )),
        other => Some(other.clone()),
    }
}

#[cfg(test)]
mod tests;
