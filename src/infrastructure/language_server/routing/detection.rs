//! Match the active local document and its nearest project manifests to catalog packages.

use crate::domain::{language::Language, store::Detection};
use regex::Regex;
use serde_json::Value;
use std::{collections::BTreeSet, fs, io::Read, path::Path, sync::LazyLock};

pub(crate) fn recommendations(
    workspace: &Path,
    path: &Path,
    text: &str,
    selectors: Vec<(String, Detection)>,
) -> Vec<String> {
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    if !parent
        .strip_prefix(workspace)
        .is_ok_and(crate::infrastructure::project_index::source_directory)
    {
        return Vec::new();
    }
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let lang = Language::for_path(path);
    let directories = parent
        .ancestors()
        .take_while(|dir| dir.starts_with(workspace));
    // A nested project owns its own dependencies, even when it does not use npm.
    const PROJECT_ROOTS: &[&str] = &[
        "package.json",
        "composer.json",
        "go.mod",
        "go.work",
        "pyproject.toml",
        "manage.py",
        "artisan",
    ];
    let boundary = std::cell::LazyCell::new(|| {
        directories
            .clone()
            .find(|dir| {
                PROJECT_ROOTS.iter().any(|name| dir.join(name).is_file())
                    || dir.join(".git").exists()
            })
            .unwrap_or(workspace)
    });
    let npm = std::cell::LazyCell::new(|| {
        package_dependencies(&boundary.join("package.json")).unwrap_or_default()
    });
    let mut limit = text.len().min(64 * 1024);
    while !text.is_char_boundary(limit) {
        limit -= 1;
    }
    let text = &text[..limit];
    selectors
        .iter()
        .filter_map(|(id, detect)| {
            let has_ext = |ext: &str| {
                detect
                    .extensions
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(ext))
            };
            let marker =
                filename != "package.json" && detect.root_files.iter().any(|name| name == filename);
            let exact = has_ext(&extension);
            if !detect.requires_packages.is_empty() {
                let jsx_source = match extension.as_str() {
                    "js" | "cjs" | "mjs" => has_ext("jsx"),
                    "ts" | "cts" | "mts" => has_ext("tsx"),
                    _ => false,
                };
                if !(exact || marker || jsx_source) {
                    return None;
                }
                let matches = detect.requires_packages.iter().any(|dependency| {
                    npm.contains(dependency)
                        && (exact || marker || uses_jsx_or_import(text, dependency))
                });
                return matches.then(|| id.clone());
            }
            let standalone = detect.root_files.is_empty()
                || lang.is_some_and(|language| language.provider().id == id)
                || extension == *id;
            (marker
                || exact
                    && (standalone
                        || directories
                            .clone()
                            .take_while(|dir| dir.starts_with(*boundary))
                            .any(|dir| {
                                detect
                                    .root_files
                                    .iter()
                                    .any(|name| dir.join(name).is_file())
                            })))
            .then(|| id.clone())
        })
        .collect()
}

fn package_dependencies(path: &Path) -> Option<BTreeSet<String>> {
    let mut bytes = Vec::new();
    let size = fs::File::open(path)
        .ok()?
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .ok()?;
    if size > 1_048_576 {
        return None;
    }
    let metadata: Value = serde_json::from_slice(&bytes).ok()?;
    Some(
        [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ]
        .into_iter()
        .filter_map(|key| metadata[key].as_object())
        .flat_map(|table| table.keys().cloned())
        .collect(),
    )
}

fn uses_jsx_or_import(text: &str, dependency: &str) -> bool {
    static JSX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?m)(?:\breturn\s*\(?\s*|=>\s*\(?\s*|^[\t ]*)<(?:[A-Za-z][\w.:-]*(?:[\s/>])|>)",
        )
        .unwrap()
    });
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)(?:\bfrom\s*|\b(?:import|require)\s*\(?\s*)["']([^"'\s]+)["']"#).unwrap()
    });
    (dependency == "react" && JSX.is_match(text))
        || IMPORT.captures_iter(text).any(|capture| {
            let module = &capture[1];
            module == dependency
                || module
                    .strip_prefix(dependency)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}
