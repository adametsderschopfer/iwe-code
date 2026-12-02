//! Describe the package catalog and decide whether a package fits this installation.

use super::modules::{LocalizedText, current_target, valid_digest, valid_id};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Module,
    Theme,
    Language,
}

impl Kind {
    pub(crate) fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Module => &["qiwe-module", "iwe-module"],
            Self::Language => &["qiwe-language", "iwe-language"],
            Self::Theme => &["json"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Detection {
    #[serde(default)]
    pub root_files: Vec<String>,
    #[serde(default)]
    pub requires_packages: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
}

impl Detection {
    fn valid(&self) -> bool {
        self.root_files.len() <= 64
            && self.extensions.len() <= 64
            && self.requires_packages.len() <= 64
            && self.root_files.iter().chain(&self.extensions).all(|s| {
                !s.is_empty()
                    && !matches!(s.as_str(), "." | "..")
                    && s.len() <= 128
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            })
            && self.requires_packages.iter().all(|s| {
                !s.is_empty()
                    && s.len() <= 256
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"@._/-".contains(&c))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Package {
    pub id: String,
    pub kind: Kind,
    pub name: LocalizedText,
    pub description: LocalizedText,
    pub author: String,
    pub version: Version,
    pub source: String,
    pub license: String,
    pub min_app_version: Version,
    pub platforms: Vec<String>,
    pub dependencies: BTreeMap<String, Version>,
    pub url: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect: Option<Detection>,
}

impl Package {
    pub(crate) fn compatible(&self) -> bool {
        Version::parse(env!("CARGO_PKG_VERSION")).is_ok_and(|host| host >= self.min_app_version)
            && self
                .platforms
                .iter()
                .any(|t| t == "all" || t == current_target())
    }

    pub(crate) fn valid(&self) -> bool {
        valid_id(&self.id)
            && valid_digest(&self.sha256)
            && self
                .detect
                .as_ref()
                .is_none_or(|d| self.kind == Kind::Language && d.valid())
            && !self.name.en.trim().is_empty()
            && !self.description.en.trim().is_empty()
            && !self.author.trim().is_empty()
            && !self.license.trim().is_empty()
            && !self.platforms.is_empty()
            && self.platforms.iter().all(|p| {
                matches!(
                    p.as_str(),
                    "all"
                        | "macos-aarch64"
                        | "macos-x86_64"
                        | "windows-x86_64"
                        | "windows-aarch64"
                        | "windows-x86"
                        | "linux-x86"
                        | "linux-aarch64"
                        | "linux-x86_64"
                )
            })
            && (!self.platforms.iter().any(|p| p == "all") || self.platforms.len() == 1)
            && self
                .dependencies
                .keys()
                .all(|id| valid_id(id) && id != &self.id)
            && release_asset(&self.source, &self.url, self.kind)
    }
}

fn release_asset(source: &str, artifact: &str, kind: Kind) -> bool {
    let github_path = |input: &str| {
        let parsed = url::Url::parse(input).ok()?;
        if parsed.scheme() != "https"
            || parsed.host_str() != Some("github.com")
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.port().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return None;
        }
        Some(
            parsed
                .path_segments()?
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    };
    let (Some(repo), Some(asset)) = (github_path(source), github_path(artifact)) else {
        return false;
    };
    repo.len() == 2
        && repo.iter().all(|s| !s.is_empty())
        && asset.len() == 6
        && asset[..2] == repo
        && asset[2] == "releases"
        && asset[3] == "download"
        && asset[4] != "latest"
        && asset[4..].iter().all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        })
        && asset[5]
            .rsplit_once('.')
            .is_some_and(|(_, ext)| kind.extensions().contains(&ext))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Catalog {
    schema_version: u32,
    pub packages: Vec<Package>,
}

impl Catalog {
    pub(crate) fn parse(bytes: &[u8]) -> Option<Self> {
        let catalog: Self = serde_json::from_slice(bytes).ok()?;
        if catalog.schema_version != 1 || catalog.packages.len() > 4096 {
            return None;
        }
        let by_id = catalog
            .packages
            .iter()
            .map(|p| (p.id.as_str(), p))
            .collect::<BTreeMap<_, _>>();
        if by_id.len() != catalog.packages.len() {
            return None;
        }
        let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut pending = BTreeMap::new();
        let mut ready = Vec::new();
        for package in &catalog.packages {
            if !package.valid() {
                return None;
            }
            for (id, version) in &package.dependencies {
                if by_id.get(id.as_str())?.version != *version {
                    return None;
                }
                dependents
                    .entry(id.as_str())
                    .or_default()
                    .push(package.id.as_str());
            }
            pending.insert(package.id.as_str(), package.dependencies.len());
            if package.dependencies.is_empty() {
                ready.push(package.id.as_str());
            }
        }
        let mut count = 0;
        while let Some(id) = ready.pop() {
            count += 1;
            for child in dependents.get(id).into_iter().flatten() {
                let remaining = pending.get_mut(child)?;
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push(child);
                }
            }
        }
        (count == catalog.packages.len()).then_some(catalog)
    }
}

#[cfg(test)]
mod tests;
