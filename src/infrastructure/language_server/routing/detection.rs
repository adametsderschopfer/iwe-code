//! Match catalog recommendations against files from the existing project index.

use crate::domain::store::Detection;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::Read,
    path::PathBuf,
};

pub(crate) fn recommendations(
    files: Vec<PathBuf>,
    selectors: Vec<(String, Detection)>,
) -> Vec<String> {
    let mut names = BTreeSet::new();
    let mut extensions = BTreeSet::new();
    let mut dependencies = HashMap::new();
    for path in &files {
        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            names.insert(name);
            if name == "package.json" {
                let mut bytes = Vec::new();
                if fs::File::open(path)
                    .and_then(|file| file.take(1_048_577).read_to_end(&mut bytes))
                    .is_ok()
                    && bytes.len() <= 1_048_576
                    && let Ok(meta) = serde_json::from_slice::<Value>(&bytes)
                {
                    let names: BTreeSet<_> = [
                        "dependencies",
                        "devDependencies",
                        "peerDependencies",
                        "optionalDependencies",
                    ]
                    .into_iter()
                    .filter_map(|key| meta[key].as_object())
                    .flat_map(|table| table.keys().cloned())
                    .collect();
                    dependencies.insert(path.parent(), names);
                }
            }
        }
        if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
            extensions.insert(ext.to_ascii_lowercase());
        }
    }
    selectors
        .into_iter()
        .filter_map(|(id, detect)| {
            let matches_marker = detect
                .root_files
                .iter()
                .any(|file| names.contains(file.as_str()));
            let matches_extension = detect.extensions.iter().any(|ext| extensions.contains(ext));
            let matches_dependency = dependencies
                .values()
                .any(|names| detect.requires_packages.iter().any(|p| names.contains(p)));
            ((detect.requires_packages.is_empty() && (matches_marker || matches_extension))
                || matches_dependency)
                .then_some(id)
        })
        .collect()
}
