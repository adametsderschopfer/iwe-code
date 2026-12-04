//! Resolve literal resource paths to existing files inside the active workspace.

mod aliases;

use percent_encoding::percent_decode_str;
use std::{
    borrow::Cow,
    path::{Component, Path, PathBuf},
};

pub(crate) fn resolve(root: &Path, source: &Path, specifier: &str) -> Option<PathBuf> {
    resolve_path(root, source, specifier, true)
}

/// Stylesheet imports follow URL rules and do not require loading TypeScript configuration.
pub(super) fn resolve_url(root: &Path, source: &Path, specifier: &str) -> Option<PathBuf> {
    resolve_path(root, source, specifier, false)
}

fn resolve_path(root: &Path, source: &Path, specifier: &str, aliases: bool) -> Option<PathBuf> {
    let path = local_path(specifier)?;
    let root = dunce::canonicalize(root).ok()?;
    let source = dunce::canonicalize(source).ok()?;
    let directory = source.parent()?;
    if !directory.starts_with(&root) {
        return None;
    }
    if let Some(path) = path.strip_prefix('/') {
        let package = directory
            .ancestors()
            .take_while(|dir| dir.starts_with(&root))
            .find(|dir| dir.join("package.json").is_file())
            .unwrap_or(&root);
        let relative = normalized_relative(Path::new(path))?;
        return project_file(&root, &package.join("public").join(&relative))
            .or_else(|| project_file(&root, &package.join(relative)));
    }
    project_file(&root, &directory.join(path.as_ref())).or_else(|| {
        if aliases && !path.starts_with("./") && !path.starts_with("../") {
            aliases::resolve(&root, directory, &path)
        } else {
            None
        }
    })
}

fn local_path(reference: &str) -> Option<Cow<'_, str>> {
    let raw = reference.split(['?', '#']).next()?;
    // Encoded separators cannot change a relative resource into a rooted path.
    if raw
        .as_bytes()
        .windows(3)
        .any(|s| s.eq_ignore_ascii_case(b"%2f"))
    {
        return None;
    }
    let path = percent_decode_str(raw).decode_utf8().ok()?;
    if matches!(path.rsplit('/').next(), Some("" | "." | ".."))
        || path.starts_with("//")
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
    {
        return None;
    }
    Some(path)
}

fn normalized_relative(relative: &Path) -> Option<PathBuf> {
    let mut result = PathBuf::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) => result.push(name),
            Component::CurDir => {}
            Component::ParentDir if result.pop() => {}
            _ => return None,
        }
    }
    Some(result)
}

pub(super) fn project_file(root: &Path, candidate: &Path) -> Option<PathBuf> {
    let relative = normalized_relative(candidate.strip_prefix(root).ok()?)?;
    let path = dunce::canonicalize(root.join(relative)).ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}

#[cfg(test)]
mod tests;
