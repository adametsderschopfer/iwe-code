//! A resolved package identity belongs to one project model, including its version and origin.

use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize)]
pub(crate) struct Graph {
    schema: u32,
    #[serde(default, rename = "managesDependencies")]
    pub manages_dependencies: bool,
    pub members: Vec<String>,
    pub packages: BTreeMap<String, Package>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Package {
    pub name: String,
    pub version: String,
    pub installed: Option<bool>,
    #[serde(rename = "installedVersion")]
    pub installed_version: Option<String>,
    #[serde(rename = "platformStatus")]
    pub platform_status: Option<PlatformStatus>,
    pub interpreter: Option<Interpreter>,
    #[serde(rename = "sourceKind")]
    pub source_kind: Option<SourceKind>,
    pub origin: Origin,
    pub manifest: Option<PathBuf>,
    #[serde(default, rename = "sourceRoots")]
    pub source_roots: Vec<PathBuf>,
    pub source: Option<PathBuf>,
    #[serde(default, rename = "buildTargets")]
    pub build_targets: Vec<BuildTarget>,
    #[serde(rename = "activeFeatures")]
    pub active_features: Option<Vec<String>>,
    pub archive: Option<Archive>,
    pub locked: Option<Target>,
    pub dependencies: Vec<Edge>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct BuildTarget {
    pub name: String,
    pub kind: String,
    pub source: PathBuf,
    pub edition: String,
    pub requires: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Interpreter {
    pub executable: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub(crate) struct Archive {
    pub path: PathBuf,
    pub name: String,
    pub checksum: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PlatformStatus {
    Success,
    Failed,
    Missing,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SourceKind {
    Stub,
    Declaration,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Edge {
    pub package: String,
    pub alias: String,
    pub requirement: Option<String>,
    pub kind: Kind,
    pub platform: Option<String>,
    pub optional: bool,
    #[serde(default)]
    pub indirect: bool,
    pub declared: Option<bool>,
}

impl Edge {
    pub fn declared(&self) -> bool {
        self.declared.unwrap_or(!self.indirect)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Origin {
    Workspace,
    Local,
    Registry,
    Git,
    Standard,
    Extension,
    Runtime,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Normal,
    Dev,
    Build,
    Peer,
    Test,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Target {
    pub path: PathBuf,
    pub line: u32,
    #[serde(default)]
    pub character: u32,
}

impl Graph {
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let graph: Self = serde_json::from_slice(bytes).ok()?;
        (graph.schema == 1
            && graph
                .members
                .iter()
                .all(|id| graph.packages.contains_key(id))
            && graph.packages.values().all(|p| {
                !p.name.is_empty()
                    && p.interpreter
                        .as_ref()
                        .is_none_or(|i| i.executable.is_absolute() && !i.version.is_empty())
                    && p.archive.as_ref().is_none_or(|a| {
                        a.path.is_absolute()
                            && a.name == p.name
                            && a.checksum.len() == 128
                            && a.checksum.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    && p.source_roots.iter().all(|p| p.is_absolute())
                    && p.build_targets.iter().all(|target| {
                        target.source.is_absolute()
                            && !target.name.is_empty()
                            && !target.kind.is_empty()
                    })
                    && p.dependencies
                        .iter()
                        .all(|edge| graph.packages.contains_key(&edge.package))
                    && [
                        p.manifest.as_deref(),
                        p.source.as_deref(),
                        p.locked.as_ref().map(|t| t.path.as_path()),
                    ]
                    .into_iter()
                    .flatten()
                    .all(Path::is_absolute)
            }))
        .then_some(graph)
    }

    /// Prefer the deepest workspace member containing the active file.
    pub(crate) fn member_for(&self, path: &Path) -> Option<&str> {
        self.members
            .iter()
            .filter_map(|id| {
                let root = self.packages.get(id)?.manifest.as_deref()?.parent()?;
                path.starts_with(root)
                    .then_some((root.components().count(), id.as_str()))
            })
            .max_by_key(|item| item.0)
            .map(|item| item.1)
    }

    /// An installed dependency can be nested inside the consuming package's directory.
    pub(crate) fn packages_for(&self, path: &Path) -> Vec<&str> {
        let path = dunce::simplified(path);
        let mut owners = Vec::new();
        let mut depth = 0;
        for (id, pkg) in &self.packages {
            let roots = pkg
                .source_roots
                .iter()
                .map(PathBuf::as_path)
                .chain(pkg.manifest.as_deref().and_then(Path::parent));
            let Some(level) = roots
                .map(dunce::simplified)
                .filter(|root| path.starts_with(root))
                .map(|p| p.components().count())
                .max()
            else {
                continue;
            };
            if level > depth {
                owners.clear();
                depth = level;
            }
            if level == depth {
                owners.push(id.as_str());
            }
        }
        owners
    }

    /// Keep one shortest explanation for each reachable package. Dev edges can contain cycles.
    pub(crate) fn parents<'a>(&'a self, member: &'a str) -> BTreeMap<&'a str, &'a str> {
        let mut found = BTreeMap::new();
        for include_indirect in [false, true] {
            let mut pending = VecDeque::from([member]);
            pending.extend(found.keys().copied());
            while let Some(id) = pending.pop_front() {
                if let Some(package) = self.packages.get(id) {
                    for edge in &package.dependencies {
                        if (include_indirect || !edge.indirect)
                            && edge.package != member
                            && let std::collections::btree_map::Entry::Vacant(slot) =
                                found.entry(edge.package.as_str())
                        {
                            slot.insert(id);
                            pending.push_back(&edge.package);
                        }
                    }
                }
            }
        }
        found
    }
}
