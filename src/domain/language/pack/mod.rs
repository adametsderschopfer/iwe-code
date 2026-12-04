//! Validate versioned language profiles before activating their routes.

use semver::{Version, VersionReq};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, io, path::Path};

pub(crate) const MAX_PROFILE: usize = 256 * 1024;
pub(crate) const RUST_MACRO_EXPANSION: &str = "rust-analyzer/expandMacro";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Profile {
    pub schema: u32,
    pub id: String,
    pub version: Version,
    pub routes: Vec<Route>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Route {
    pub languages: BTreeMap<String, String>,
    #[serde(default)]
    pub root_files: Vec<String>,
    #[serde(default)]
    pub requires_packages: Vec<String>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub priority: i16,
    pub server: Server,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Server {
    pub program: Option<String>,
    pub npm_package: Option<String>,
    pub npm_version: Option<VersionReq>,
    #[serde(default)]
    pub requires_node_modules: Vec<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub initialization_options: Value,
    #[serde(default)]
    pub project_tools: Vec<ProjectTool>,
    pub project_tool_settings_file: Option<String>,
    pub project_settings: Option<ProjectSettings>,
    #[serde(default)]
    pub settings: Value,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ProjectSettings {
    pub file: String,
    pub section: String,
    pub choices: BTreeMap<String, Vec<Value>>,
}

impl ProjectSettings {
    fn valid(&self) -> bool {
        self.file.len() <= 256
            && self.file.split('/').all(token)
            && (self.file.ends_with(".toml") || self.file.ends_with(".json"))
            && token(&self.section)
            && !self.choices.is_empty()
            && self.choices.len() <= 32
            && self.choices.iter().all(|(key, values)| {
                key.len() <= 128
                    && key.split('.').all(token)
                    && !values.is_empty()
                    && values.len() <= 16
                    && values
                        .iter()
                        .all(|v| v.is_boolean() || v.as_str().is_some_and(token))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ProjectTool {
    pub root_files: Vec<String>,
    pub executable: String,
    pub enable_option: String,
    pub methods: Vec<String>,
}

impl ProjectTool {
    fn valid(&self) -> bool {
        !self.root_files.is_empty()
            && self.root_files.len() <= 16
            && self.root_files.iter().all(|s| token(s))
            && self.executable.len() <= 256
            && self.executable.split('/').all(token)
            && token(&self.enable_option)
            && self.methods.len() <= 16
            && self.methods.iter().all(|name| valid_method(name))
    }
}

fn token(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        && name != "."
        && name != ".."
}

fn npm_name(name: &str) -> bool {
    match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, package)| token(scope) && token(package)),
        None => token(name),
    }
}

fn valid_method(method: &str) -> bool {
    matches!(
        method,
        "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/typeDefinition"
            | "textDocument/implementation"
            | "textDocument/prepareCallHierarchy"
            | "textDocument/inlayHint"
            | "textDocument/signatureHelp"
            | "textDocument/references"
            | "textDocument/completion"
            | "textDocument/rename"
            | "textDocument/diagnostic"
            | "textDocument/semanticTokens/full"
            | "textDocument/documentSymbol"
            | "workspace/symbol"
            | "textDocument/codeAction"
            | "textDocument/formatting"
    )
}

pub(crate) struct TestRunner<'a> {
    pub adapter: &'a str,
    pub method: Option<&'a str>,
    pub suffix: Option<&'a str>,
}

impl Route {
    pub(crate) fn build_option(&self) -> Option<super::build_options::BuildOption> {
        use super::build_options::BuildOption;
        let option =
            serde_json::from_value(self.server.settings["qiwe"]["buildSelection"].clone()).ok()?;
        let init = &self.server.initialization_options;
        let settings = &self.server.settings;
        let object = |v: &Value| v.is_null() || v.is_object();
        let valid = object(init)
            && match option {
                BuildOption::CargoFeatures => {
                    object(&init["cargo"])
                        && object(&settings["rust-analyzer"])
                        && object(&settings["rust-analyzer"]["cargo"])
                }
                BuildOption::GoBuildTags => object(&settings["gopls"]),
            };
        valid.then_some(option)
    }
    pub(crate) fn expands_macros(&self) -> bool {
        self.server.settings["qiwe"]["macroExpansion"].as_str() == Some(RUST_MACRO_EXPANSION)
    }

    pub(crate) fn debugger(&self) -> Option<crate::domain::debugger::Adapter> {
        let adapter: crate::domain::debugger::Adapter =
            serde_json::from_value(self.server.settings["qiwe"]["debugAdapter"].clone()).ok()?;
        (token(&adapter.id)
            && token(&adapter.program)
            && adapter.commands.as_ref().is_none_or(|c| {
                let valid = |command: &[String]| {
                    !command.is_empty()
                        && command.len() <= 64
                        && command
                            .iter()
                            .all(|arg| !arg.is_empty() && arg.len() <= 2048 && !arg.contains('\0'))
                };
                c.run.contains_key("default")
                    && c.run.len() <= 16
                    && c.run.iter().all(|(mode, cmd)| token(mode) && valid(cmd))
                    && valid(&c.build)
                    && c.runtime.as_deref().is_none_or(token)
            })
            && adapter.child_target_key.as_deref().is_none_or(|key| {
                token(key) && adapter.transport == crate::domain::debugger::Transport::AnnouncedPort
            })
            && adapter.script.as_ref().is_none_or(|script| {
                token(&script.runtime)
                    && !script.file.is_empty()
                    && script.file.split('/').all(token)
            })
            && adapter.launch_defaults.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "hostname"
                        | "port"
                        | "runtimeArgs"
                        | "env"
                        | "console"
                        | "sourceMaps"
                        | "pauseForSourceMap"
                        | "runtimeSourcemapPausePatterns"
                        | "__workspaceFolder"
                )
            })
            && !adapter.example_program.trim().is_empty()
            && adapter.args.len() <= 16
            && adapter
                .args
                .iter()
                .all(|s| s.len() <= 512 && !s.contains('\0'))
            && !adapter.languages.is_empty()
            && adapter
                .languages
                .iter()
                .all(|l| self.languages.values().any(|v| v == l)))
        .then_some(adapter)
    }

    pub(crate) fn test_runner(&self) -> Option<TestRunner<'_>> {
        let settings = self.server.settings["qiwe"]["testRunner"].as_object()?;
        let optional = |name| settings.get(name).map(|v| v.as_str().ok_or(())).transpose();
        let adapter = settings.get("adapter")?.as_str().filter(|v| token(v))?;
        let method = optional("method").ok()?;
        if !matches!(
            method,
            None | Some("experimental/runnables" | "textDocument/codeLens")
        ) {
            return None;
        }
        let suffix = optional("suffix").ok()?;
        if suffix.is_some_and(|v| !token(v)) {
            return None;
        }
        Some(TestRunner {
            adapter,
            method,
            suffix,
        })
    }
    /// Reserved profile settings describe the separately installed project-model adapter.
    pub(crate) fn project_model(&self) -> Option<(Vec<&str>, &str)> {
        let model = &self.server.settings["qiwe"]["projectModel"];
        let adapter = model["adapter"].as_str().filter(|id| token(id))?;
        let names = model["manifests"].as_array()?;
        if names.is_empty() || names.len() > 8 {
            return None;
        }
        let manifests = names
            .iter()
            .map(|v| v.as_str().filter(|name| token(name)))
            .collect::<Option<Vec<_>>>()?;
        Some((manifests, adapter))
    }
    pub(crate) fn language(&self, path: &Path) -> Option<&str> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        let mut suffix = name.as_str();
        while let Some((_, rest)) = suffix.split_once('.') {
            if let Some(language) = self.languages.get(rest) {
                return Some(language);
            }
            suffix = rest;
        }
        None
    }

    fn valid(&self) -> bool {
        !self.languages.is_empty()
            && self.languages.len() <= 64
            && self
                .languages
                .iter()
                .all(|(extension, language)| token(extension) && token(language))
            && self.root_files.len() <= 32
            && self.root_files.iter().all(|name| token(name))
            && self.requires_packages.len() <= 32
            && self.requires_packages.iter().all(|name| {
                if self
                    .root_files
                    .iter()
                    .any(|marker| marker == "composer.json")
                {
                    name.split_once('/')
                        .is_some_and(|(vendor, package)| token(vendor) && token(package))
                } else {
                    npm_name(name)
                }
            })
            && self.server.program.as_deref().is_none_or(token)
            && self.server.npm_package.as_deref().is_none_or(npm_name)
            && (self.server.npm_version.is_none() || self.server.npm_package.is_some())
            && self.server.requires_node_modules.len() <= 32
            && self
                .server
                .requires_node_modules
                .iter()
                .all(|name| npm_name(name))
            && self.server.args.len() <= 64
            && self
                .server
                .args
                .iter()
                .all(|arg| arg.len() <= 2048 && !arg.contains('\0'))
            && self.methods.len() <= 16
            && self.methods.iter().all(|name| valid_method(name))
            && self
                .server
                .project_tool_settings_file
                .as_deref()
                .is_none_or(token)
            && self.server.project_tools.len() <= 16
            && self.server.project_tools.iter().all(ProjectTool::valid)
            && self
                .server
                .project_settings
                .as_ref()
                .is_none_or(ProjectSettings::valid)
            && (self.server.project_tools.is_empty()
                || self.server.initialization_options.is_null()
                || self.server.initialization_options.is_object())
            && (self.server.settings.is_null() || self.server.settings.is_object())
            && (self.server.settings["qiwe"]["projectModel"].is_null()
                || self.project_model().is_some())
            && (self.server.settings["qiwe"]["debugAdapter"].is_null() || self.debugger().is_some())
            && (self.server.settings["qiwe"]["macroExpansion"].is_null() || self.expands_macros())
            && (self.server.settings["qiwe"]["buildSelection"].is_null()
                || self.build_option().is_some())
            && (self.server.settings["qiwe"]["testRunner"].is_null()
                || self.test_runner().is_some())
    }
}

pub(crate) fn parse(bytes: &[u8]) -> io::Result<Profile> {
    if bytes.len() > MAX_PROFILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let profile: Profile = serde_json::from_slice(bytes)?;
    if profile.schema != 1
        || !token(&profile.id)
        || profile.routes.len() > 64
        || !profile.routes.iter().all(Route::valid)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(profile)
}

pub(crate) fn validate(bytes: &[u8]) -> bool {
    parse(bytes).is_ok()
}

#[cfg(test)]
mod tests;
