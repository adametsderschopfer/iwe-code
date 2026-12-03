//! Interpret language-server documentation without changing the source text.

use super::{Range, byte_offset};
use serde_json::Value;
use std::{ops, path::Path};

pub(crate) fn is_stylesheet(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| {
            ["css", "scss", "sass", "less", "pcss", "postcss", "styl"]
                .iter()
                .any(|value| ext.eq_ignore_ascii_case(value))
        })
}

pub(crate) fn word(line: &str, at: usize, css: bool) -> Option<ops::Range<usize>> {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$') || (css && c == '-');
    let (left, right) = line.split_at_checked(at)?;
    let before = left.trim_end_matches(part);
    let start = before.len();
    let end = line.len() - right.trim_start_matches(part).len();
    (start < end).then_some(start..end)
}

/// A CSS server can return one declaration's documentation even when pointing at its value.
pub(crate) fn property<'a>(hover: &Value, source: &'a str) -> Option<&'a str> {
    let range: Range = serde_json::from_value(hover.get("range")?.clone()).ok()?;
    let start = byte_offset(source, range.start)?;
    let end = byte_offset(source, range.end)?;
    if source.get(end..)?.trim_start().starts_with(['{', ',']) {
        return None;
    }
    let (name, _) = source.get(start..end)?.split_once(':')?;
    let name = name.trim();
    (!name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
    .then_some(name)
}

#[derive(Clone, Debug)]
pub(crate) enum Block {
    Plain(String),
    Markdown(String),
    Code { language: String, source: String },
}

pub(crate) fn blocks(content: &Value) -> Vec<Block> {
    let mut result = Vec::new();
    let values = match content.as_array() {
        Some(values) => values.as_slice(),
        None => std::slice::from_ref(content),
    };
    let mut remaining = 64 * 1024;
    for value in values.iter().take(64) {
        let Some(raw) = value.as_str().or_else(|| value["value"].as_str()) else {
            continue;
        };
        let mut end = raw.len().min(remaining);
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        let body = raw[..end].trim();
        if !body.is_empty() {
            result.push(if let Some(language) = value["language"].as_str() {
                Block::Code {
                    language: language.into(),
                    source: raw[..end].into(),
                }
            } else if value["kind"] == "plaintext" {
                Block::Plain(body.into())
            } else {
                Block::Markdown(body.into())
            });
        }
        remaining -= end;
        if remaining == 0 {
            break;
        }
    }
    result
}

pub(crate) fn keyword<'a>(items: &'a Value, token: &str) -> Option<(&'a str, &'a Value)> {
    let list = items.as_array().or_else(|| items["items"].as_array())?;
    list.iter().find_map(|item| {
        let name = item["label"].as_str()?;
        let bare = name.trim_start_matches([':', '@']).trim_end_matches("()");
        (bare.eq_ignore_ascii_case(token) && !item["documentation"].is_null())
            .then_some((name, &item["documentation"]))
    })
}

#[cfg(test)]
mod tests;
