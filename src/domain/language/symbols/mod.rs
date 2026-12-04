//! Read the hierarchy and exact navigation range of language server symbols.
use super::Range;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Symbol {
    pub name: String,
    pub container: String,
    pub path: PathBuf,
    pub range: Range,
}

pub(crate) fn read(value: &Value, document: Option<&Path>) -> Vec<Symbol> {
    let mut found = Vec::new();
    let mut pending = Vec::new();
    for item in value.as_array().into_iter().flatten().rev() {
        pending.push((item, String::new()));
    }
    while let Some((item, parent)) = pending.pop() {
        let Some(name) = item["name"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        let container = item["containerName"].as_str().unwrap_or(&parent);
        let qualified = if container.is_empty() {
            name.to_owned()
        } else {
            format!("{container} › {name}")
        };
        for child in item["children"].as_array().into_iter().flatten().rev() {
            pending.push((child, qualified.clone()));
        }
        let location = item.get("location");
        let path = match location {
            Some(location) => location["uri"]
                .as_str()
                .and_then(|uri| url::Url::parse(uri).ok()?.to_file_path().ok()),
            None => document.map(Path::to_owned),
        };
        let Some(path) = path else { continue };
        let range = item
            .get("selectionRange")
            .or_else(|| location?.get("range"));
        let Some(range) = range.and_then(|v| serde_json::from_value::<Range>(v.clone()).ok())
        else {
            continue;
        };
        if (range.end.line, range.end.character) < (range.start.line, range.start.character) {
            continue;
        }
        found.push(Symbol {
            name: name.to_owned(),
            container: container.to_owned(),
            path,
            range,
        });
    }
    found
}

#[cfg(test)]
mod tests;
