//! Validate versioned language profiles before activating their routes.

use semver::{Version, VersionReq};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, io, path::Path};

pub(crate) const MAX_PROFILE: usize = 256 * 1024;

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
    pub settings: Value,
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

impl Route {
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
            && self.requires_packages.iter().all(|name| npm_name(name))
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
            && self.methods.iter().all(|method| {
                matches!(
                    method.as_str(),
                    "textDocument/hover"
                        | "textDocument/definition"
                        | "textDocument/references"
                        | "textDocument/completion"
                        | "textDocument/rename"
                        | "textDocument/diagnostic"
                        | "textDocument/codeAction"
                        | "textDocument/formatting"
                )
            })
            && (self.server.settings.is_null() || self.server.settings.is_object())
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
