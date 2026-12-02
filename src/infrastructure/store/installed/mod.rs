//! Commit versioned language packages and themes through one atomic registry replacement.

use super::{Error, atomic_write, read, root};
use crate::{
    domain::{
        modules::{current_target, valid_component, valid_digest, valid_entry_path},
        store::{Kind, Package},
        theme::Definition,
    },
    infrastructure::{
        modules::{install::mark_executable, package},
        registry_lock::RegistryLock,
        themes,
    },
};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Installed {
    pub package: Package,
    pub enabled: bool,
    #[serde(default)]
    pub disabled_projects: BTreeSet<PathBuf>,
    entry: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Registry {
    pub packages: BTreeMap<String, Installed>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

impl Registry {
    fn theme_ids(&self) -> BTreeSet<String> {
        self.packages
            .values()
            .filter(|r| r.package.kind == Kind::Theme)
            .map(|r| r.package.id.clone())
            .collect()
    }

    pub(super) fn load(root: &Path) -> io::Result<Self> {
        match read(&root.join("installed.json"), 4 * 1024 * 1024) {
            Ok(bytes) => {
                let registry: Self = serde_json::from_slice(&bytes)?;
                for (id, item) in &registry.packages {
                    if id != &item.package.id
                        || !item.package.valid()
                        || item
                            .entry
                            .as_deref()
                            .is_some_and(|name| !valid_component(name))
                    {
                        return Err(invalid());
                    }
                }
                Ok(registry)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    fn save(&self, root: &Path) -> Result<(), Error> {
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Storage)?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(Error::Storage);
        }
        atomic_write(&root.join("installed.json"), &bytes)
    }
}

fn directory(root: &Path, item: &Package) -> PathBuf {
    root.join("packages")
        .join(&item.id)
        .join(item.version.to_string())
}

pub(crate) fn language_packs(project: &Path) -> io::Result<Vec<(PathBuf, PathBuf, bool)>> {
    let root = root()?;
    let registry = Registry::load(&root)?;
    Ok(language_paths(&root, &registry, project))
}

fn language_paths(
    root: &Path,
    registry: &Registry,
    project: &Path,
) -> Vec<(PathBuf, PathBuf, bool)> {
    let mut disabled = registry
        .packages
        .values()
        .filter(|record| !record.enabled || record.disabled_projects.contains(project))
        .map(|record| record.package.id.as_str())
        .collect::<BTreeSet<_>>();
    loop {
        let previous = disabled.len();
        for record in registry.packages.values() {
            if record
                .package
                .dependencies
                .keys()
                .any(|id| disabled.contains(id.as_str()))
            {
                disabled.insert(&record.package.id);
            }
        }
        if previous == disabled.len() {
            break;
        }
    }
    registry
        .packages
        .values()
        .filter(|record| record.package.kind == Kind::Language)
        .map(|record| {
            let dir = directory(root, &record.package);
            let executable = record
                .entry
                .as_ref()
                .map(|n| dir.join("binaries").join(current_target()).join(n))
                .unwrap_or_default();
            (
                dir.join("assets/language.json"),
                executable,
                !disabled.contains(record.package.id.as_str()),
            )
        })
        .collect()
}

pub(crate) fn enabled_themes() -> io::Result<Vec<Definition>> {
    let root = root()?;
    let registry = Registry::load(&root)?;
    Ok(registry
        .packages
        .values()
        .filter(|r| r.package.kind == Kind::Theme && r.enabled)
        .filter_map(|r| {
            themes::read(&directory(&root, &r.package).join(format!("{}.json", r.package.id)))
                .ok()
                .map(|v| v.0)
        })
        .collect())
}

fn writer(root: &Path) -> Result<RegistryLock, Error> {
    RegistryLock::acquire(root, ".install.lock").map_err(|_| Error::Storage)
}

pub(crate) fn import_theme(path: &Path) -> Result<Definition, themes::Error> {
    let root = root().map_err(|_| themes::Error::Save)?;
    import_theme_at(&root, path)
}

pub(crate) fn import_theme_at(root: &Path, path: &Path) -> Result<Definition, themes::Error> {
    let directory = root.with_file_name("themes");
    let theme = themes::read(path)?;
    let _lock = writer(root).map_err(|_| themes::Error::Save)?;
    let registry = Registry::load(root).map_err(|_| themes::Error::Save)?;
    themes::check_slot(
        &theme.0.id,
        &themes::imported_ids(&directory),
        &registry.theme_ids(),
    )?;
    themes::write(theme, &directory)
}

#[derive(Debug, Clone)]
pub(crate) enum Change {
    Enable(bool),
    Project(PathBuf, bool),
    Remove,
}

pub(crate) fn modify(id: &str, action: Change) -> Result<Registry, Error> {
    modify_at(&root().map_err(|_| Error::Storage)?, id, action)
}

fn modify_at(root: &Path, id: &str, action: Change) -> Result<Registry, Error> {
    let _lock = writer(root)?;
    let mut registry = Registry::load(root).map_err(|_| Error::Storage)?;
    if matches!(action, Change::Remove)
        && registry
            .packages
            .values()
            .any(|p| p.package.dependencies.contains_key(id))
    {
        return Err(Error::Dependency);
    }
    let item = registry.packages.get_mut(id).ok_or(Error::Invalid)?;
    let dir = directory(root, &item.package);
    let remove = matches!(action, Change::Remove);
    match action {
        Change::Enable(enabled) => item.enabled = enabled,
        Change::Project(path, enabled) if item.package.kind == Kind::Language => {
            if enabled {
                item.disabled_projects.remove(&path);
            } else {
                item.disabled_projects.insert(path);
            }
        }
        Change::Remove => {
            registry.packages.remove(id);
        }
        _ => return Err(Error::Invalid),
    }
    registry.save(root)?;
    if remove {
        let _ = fs::remove_dir_all(dir);
    }
    Ok(registry)
}

/// Resolve a single catalog selection, including packages that require the updated dependency.
pub(crate) fn plan(
    registry: &Registry,
    modules: &crate::domain::modules::ModuleRegistry,
    catalog: &crate::domain::store::Catalog,
    target: &Package,
) -> Result<Vec<Package>, Error> {
    let mut todo = vec![target];
    let mut planned = BTreeMap::new();
    let mut result = Vec::new();
    while let Some(item) = todo.pop() {
        if planned.contains_key(&item.id) {
            continue;
        }
        if !item.compatible() {
            return Err(Error::Incompatible);
        }
        if item.kind == Kind::Module && item.id != target.id {
            return Err(Error::Dependency);
        }
        if registry
            .packages
            .get(&item.id)
            .is_some_and(|old| old.package.kind != item.kind || old.package.version >= item.version)
        {
            return Err(Error::Conflict);
        }
        planned.insert(item.id.clone(), item.version.clone());
        result.push(item.clone());
        for (dependency, version) in &item.dependencies {
            if registry
                .packages
                .get(dependency)
                .is_some_and(|r| r.package.version == *version)
                || modules
                    .get(dependency)
                    .is_some_and(|m| m.manifest.version == *version)
            {
                continue;
            }
            let dep = catalog
                .packages
                .iter()
                .find(|p| p.id == *dependency && p.version == *version)
                .ok_or(Error::Dependency)?;
            todo.push(dep);
        }
        for record in registry.packages.values() {
            if record
                .package
                .dependencies
                .get(&item.id)
                .is_some_and(|v| v != &item.version)
            {
                let update = catalog
                    .packages
                    .iter()
                    .find(|p| {
                        p.id == record.package.id
                            && p.version > record.package.version
                            && p.dependencies
                                .get(&item.id)
                                .is_none_or(|v| v == &item.version)
                    })
                    .ok_or(Error::Dependency)?;
                todo.push(update);
            }
        }
    }
    if result.len() > 1 && target.kind == Kind::Module {
        return Err(Error::Dependency);
    }
    Ok(result)
}

pub(crate) fn install_data(items: Vec<(Package, super::Download)>) -> Result<Registry, Error> {
    let files = items
        .iter()
        .map(|(item, file)| (item, file.path.as_ref().as_ref()))
        .collect::<Vec<_>>();
    install_batch(
        &root().map_err(|_| Error::Storage)?,
        &files,
        package::PACKAGE_KEYS,
    )
}

fn install_batch(
    root: &Path,
    files: &[(&Package, &Path)],
    keys: &[[u8; 32]],
) -> Result<Registry, Error> {
    let _lock = writer(root)?;
    let previous = Registry::load(root).map_err(|_| Error::Storage)?;
    let mut registry = previous.clone();
    let mut published = Vec::new();
    let mut imported = None;
    let commit = (|| {
        for (item, file) in files {
            let prior = previous.packages.get(&item.id);
            if !item.valid() || !item.compatible() {
                return Err(Error::Incompatible);
            }
            if prior
                .is_some_and(|r| r.package.kind != item.kind || r.package.version >= item.version)
            {
                return Err(Error::Conflict);
            }
            if item.kind == Kind::Theme {
                let ids = imported
                    .get_or_insert_with(|| themes::imported_ids(&root.with_file_name("themes")));
                themes::check_slot(&item.id, &registry.theme_ids(), ids).map_err(Error::Theme)?;
            }
            let entry = stage_item(root, item, file, keys)?;
            published.push(directory(root, item));
            registry.packages.insert(
                item.id.clone(),
                Installed {
                    package: (*item).clone(),
                    entry,
                    enabled: prior.is_none_or(|p| p.enabled),
                    disabled_projects: prior
                        .map(|p| p.disabled_projects.clone())
                        .unwrap_or_default(),
                },
            );
        }
        let mut modules = None;
        for record in registry.packages.values() {
            for (id, version) in &record.package.dependencies {
                if registry
                    .packages
                    .get(id)
                    .is_some_and(|r| r.package.version == *version)
                {
                    continue;
                }
                if modules.is_none() {
                    modules = Some(
                        crate::infrastructure::modules::registry::load()
                            .map_err(|_| Error::Storage)?,
                    );
                }
                if modules
                    .as_ref()
                    .and_then(|m| m.get(id))
                    .is_none_or(|m| m.manifest.version != *version)
                {
                    return Err(Error::Dependency);
                }
            }
        }
        registry.save(root)
    })();
    if let Err(e) = commit {
        for path in published {
            let _ = fs::remove_dir_all(path);
        }
        return Err(e);
    }
    for (item, _) in files {
        if let Some(old) = previous.packages.get(&item.id) {
            let _ = fs::remove_dir_all(directory(root, &old.package));
        }
    }
    Ok(registry)
}

fn stage_item(
    root: &Path,
    item: &Package,
    archive: &Path,
    keys: &[[u8; 32]],
) -> Result<Option<String>, Error> {
    if package::digest_file(archive).map_err(|_| Error::Storage)? != item.sha256 {
        return Err(Error::Integrity);
    }
    let dest = directory(root, item);
    let home = dest.parent().ok_or(Error::Storage)?;
    fs::create_dir_all(home).map_err(|_| Error::Storage)?;
    let temp = tempfile::tempdir_in(home).map_err(|_| Error::Storage)?;
    let entry = match item.kind {
        Kind::Theme => {
            let data = themes::read(archive).map_err(|_| Error::Invalid)?;
            let theme = themes::write(data, temp.path()).map_err(|_| Error::Storage)?;
            if theme.id != item.id {
                return Err(Error::Invalid);
            }
            None
        }
        Kind::Language => unpack_language(item, archive, temp.path(), keys)?,
        Kind::Module => return Err(Error::Invalid),
    };
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|_| Error::Storage)?;
    }
    fs::rename(temp.path(), &dest).map_err(|_| Error::Storage)?;
    Ok(entry)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    version: Version,
    min_app_version: Version,
    entry: BTreeMap<String, String>,
    digests: BTreeMap<String, String>,
}

fn unpack_language(
    item: &Package,
    archive: &Path,
    stage: &Path,
    keys: &[[u8; 32]],
) -> Result<Option<String>, Error> {
    let bytes = package::signed_manifest(archive, Some(keys)).map_err(|_| Error::Integrity)?;
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
    if manifest.id != item.id
        || manifest.version != item.version
        || manifest.min_app_version != item.min_app_version
        || !manifest.digests.contains_key("assets/language.json")
        || !manifest
            .digests
            .iter()
            .all(|(p, v)| valid_entry_path(p) && valid_digest(v))
        || !manifest
            .entry
            .iter()
            .all(|(t, n)| valid_component(t) && valid_component(n))
    {
        return Err(Error::Invalid);
    }
    let name = manifest.entry.get(current_target());
    if !manifest.entry.is_empty() && name.is_none() {
        return Err(Error::Incompatible);
    }
    package::unpack(archive, stage).map_err(|_| Error::Invalid)?;
    if read(&stage.join("manifest.json"), 256 * 1024).map_err(|_| Error::Invalid)? != bytes {
        return Err(Error::Integrity);
    }
    package::verify_digests(stage, &manifest.digests).map_err(|_| Error::Integrity)?;
    let descriptor =
        read(&stage.join("assets/language.json"), 256 * 1024).map_err(|_| Error::Invalid)?;
    let profile: serde_json::Value =
        serde_json::from_slice(&descriptor).map_err(|_| Error::Invalid)?;
    if !crate::domain::language::pack::validate(&descriptor)
        || profile["id"] != item.id.as_str()
        || profile["version"] != item.version.to_string()
    {
        return Err(Error::Invalid);
    }
    if manifest.entry.iter().any(|(target, name)| {
        !manifest
            .digests
            .contains_key(&format!("binaries/{target}/{name}"))
    }) {
        return Err(Error::Invalid);
    }
    if let Some(name) = name {
        mark_executable(&stage.join("binaries").join(current_target()).join(name))
            .map_err(|_| Error::Invalid)?;
    }
    Ok(name.cloned())
}

#[cfg(test)]
mod tests;
