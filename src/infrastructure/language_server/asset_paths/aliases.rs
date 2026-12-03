//! Read asset aliases from the closest TypeScript or JavaScript project configuration.

use super::project_file;
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_CONFIG_BYTES: u64 = 512 * 1024;
const MAX_CONFIGS: usize = 16;

#[derive(Default)]
struct Options {
    base_url: Option<PathBuf>,
    paths: Option<(PathBuf, Paths)>,
}

type Paths = IndexMap<String, Vec<String>>;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CompilerOptions {
    base_url: Option<String>,
    paths: Option<Paths>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Config {
    extends: Value,
    compiler_options: CompilerOptions,
}

pub(super) fn resolve(root: &Path, directory: &Path, name: &str) -> Option<PathBuf> {
    let config = directory
        .ancestors()
        .take_while(|dir| dir.starts_with(root))
        .flat_map(|dir| ["tsconfig.json", "jsconfig.json"].map(|file| dir.join(file)))
        .find_map(|path| project_file(root, &path))?;
    let mut remaining = MAX_CONFIGS;
    let mut options = Options::default();
    options.load(root, &config, &mut Vec::new(), &mut remaining)?;
    if let Some((directory, paths)) = &options.paths
        && let Some((targets, capture)) = matching_paths(paths, name)
    {
        let base = options.base_url.as_ref().unwrap_or(directory);
        for target in targets {
            let target = match capture {
                Some(segment) => target.replacen('*', segment, 1),
                None => target.to_owned(),
            };
            if let Some(path) = project_file(root, &base.join(target)) {
                return Some(path);
            }
        }
    }
    project_file(root, &options.base_url?.join(name))
}

impl Options {
    fn load(
        &mut self,
        root: &Path,
        config: &Path,
        ancestors: &mut Vec<PathBuf>,
        remaining: &mut usize,
    ) -> Option<()> {
        if *remaining == 0 || ancestors.iter().any(|ancestor| ancestor == config) {
            return None;
        }
        *remaining -= 1;
        let directory = config.parent()?;
        let file = File::open(config).ok()?;
        if file.metadata().ok()?.len() > MAX_CONFIG_BYTES {
            return None;
        }
        let mut data = String::new();
        file.take(MAX_CONFIG_BYTES + 1)
            .read_to_string(&mut data)
            .ok()?;
        if data.len() as u64 > MAX_CONFIG_BYTES {
            return None;
        }
        json_strip_comments::strip(&mut data).ok()?;
        let config_data: Config = serde_json::from_str(data.trim_start_matches('\u{feff}')).ok()?;
        ancestors.push(config.to_owned());
        let extends = config_data.extends;
        for reference in extends.as_str().into_iter().chain(
            extends
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        ) {
            if reference.starts_with("./") || reference.starts_with("../") {
                let base = project_file(root, &directory.join(reference))
                    .or_else(|| project_file(root, &directory.join(format!("{reference}.json"))))?;
                self.load(root, &base, ancestors, remaining)?;
            }
        }
        ancestors.pop();
        if let Some(base) = config_data.compiler_options.base_url {
            self.base_url = Some(directory.join(base));
        }
        if let Some(paths) = config_data.compiler_options.paths {
            self.paths = Some((directory.to_owned(), paths));
        }
        Some(())
    }
}

/// TypeScript prefers exact aliases, then the wildcard with the longest matching prefix.
fn matching_paths<'a>(paths: &'a Paths, name: &'a str) -> Option<(&'a [String], Option<&'a str>)> {
    if let Some(targets) = paths.get(name) {
        return Some((targets, None));
    }
    paths
        .iter()
        // max_by_key selects the last match on ties. TypeScript uses declaration order.
        .rev()
        .filter_map(|(pattern, targets)| {
            let (prefix, suffix) = pattern.split_once('*')?;
            let matched = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
            Some((prefix.len(), targets.as_slice(), matched))
        })
        .max_by_key(|(length, ..)| *length)
        .map(|(_, targets, matched)| (targets, Some(matched)))
}
