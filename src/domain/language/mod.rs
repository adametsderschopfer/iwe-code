//! Describe language documents and validate edits independently of the editor widget.

use serde::{Deserialize, Serialize};
use std::path::Path;
pub(crate) mod asset_literal;
pub(crate) mod build_options;
pub(crate) mod component_styles;
pub(crate) mod css;
pub(crate) mod dependencies;
pub(crate) mod embedded;
pub(crate) mod hover;
pub(crate) mod inlays;
pub(crate) mod pack;
pub(crate) mod semantic;
pub(crate) mod symbols;
pub(crate) mod tagged_styles;
pub(crate) mod vue_events;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Language {
    Python,
    Go,
    JavaScript,
    JavaScriptReact,
    TypeScript,
    TypeScriptReact,
    Php,
    Rust,
    Markdown,
    Json,
    JsonComments,
    Yaml,
    Toml,
    Env,
    Shell,
    Html,
    Css,
}

impl Language {
    pub(crate) fn for_path(path: &Path) -> Option<Self> {
        let filename = path.file_name()?.to_str()?;
        let extension = path.extension().and_then(|ext| ext.to_str());
        compatibility()
            .iter()
            .find(|entry| {
                entry.filenames.contains(&filename)
                    || entry
                        .prefixes
                        .iter()
                        .any(|prefix| filename.starts_with(prefix))
            })
            .or_else(|| {
                compatibility().iter().find(|entry| {
                    entry
                        .extensions
                        .iter()
                        .any(|ext| extension.is_some_and(|value| value.eq_ignore_ascii_case(ext)))
                })
            })
            .map(|entry| entry.language)
    }

    pub(crate) fn server_command(self) -> Option<(&'static str, &'static [&'static str])> {
        let server = self.provider();
        Some((server.program?, &server.args))
    }

    pub(crate) fn id(self) -> &'static str {
        self.entry().id
    }
    pub(crate) fn provider(self) -> &'static Compatibility {
        let entry = self.entry();
        entry
            .provider
            .and_then(|id| compatibility().iter().find(|row| row.id == id))
            .unwrap_or(entry)
    }
    fn entry(self) -> &'static Compatibility {
        compatibility()
            .iter()
            .find(|entry| entry.language == self)
            .expect("compatibility catalog includes each built-in document kind")
    }
}

/// Built-in profiles preserve local tools configured before package support.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Compatibility {
    pub language: Language,
    pub id: &'static str,
    extensions: Vec<&'static str>,
    #[serde(default)]
    filenames: Vec<&'static str>,
    #[serde(default)]
    prefixes: Vec<&'static str>,
    provider: Option<&'static str>,
    pub program: Option<&'static str>,
    pub name: Option<&'static str>,
    pub guide: Option<&'static str>,
    pub npm_package: Option<&'static str>,
    #[serde(default)]
    pub unadvertised_methods: Vec<&'static str>,
    #[serde(default)]
    args: Vec<&'static str>,
}

pub(crate) fn compatibility() -> &'static [Compatibility] {
    static TABLE: std::sync::OnceLock<Vec<Compatibility>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("compatibility.json"))
            .expect("valid bundled language profiles")
    })
}

/// LSP positions use UTF-16 code units until a different encoding is negotiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TextEdit {
    pub range: Range,
    pub new_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Diagnostic {
    pub range: Range,
    pub severity: Option<u8>,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<DiagnosticCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub(crate) enum DiagnosticCode {
    Text(String),
    Number(i64),
}

impl std::fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(code) => f.write_str(code),
            Self::Number(code) => write!(f, "{code}"),
        }
    }
}

impl Diagnostic {
    pub(crate) fn origin(&self) -> Option<String> {
        match (self.source.as_deref().filter(|s| !s.is_empty()), &self.code) {
            (Some(source), Some(code)) => Some(format!("{source} [{code}]")),
            (Some(source), None) => Some(source.to_owned()),
            (None, Some(code)) => Some(code.to_string()),
            (None, None) => None,
        }
    }
}

pub(crate) fn byte_offset(text: &str, position: Position) -> Option<usize> {
    let mut start = 0;
    for _ in 0..position.line {
        start += text.get(start..)?.find('\n')? + 1;
    }
    let line = text
        .get(start..)?
        .split('\n')
        .next()?
        .trim_end_matches('\r');
    let mut units = 0;
    for (offset, character) in line.char_indices() {
        if units == position.character {
            return Some(start + offset);
        }
        units += character.len_utf16() as u32;
    }
    (units == position.character).then_some(start + line.len())
}

/// Validate every edit before constructing a replacement document.
pub(crate) fn apply_edits(text: &str, edits: &[TextEdit]) -> Option<String> {
    apply_edits_with(text, edits, |_, _| {})
}

/// Report the original and replacement byte ranges in the order used to build the document.
pub(crate) fn apply_edits_with(
    text: &str,
    edits: &[TextEdit],
    mut changed: impl FnMut(std::ops::Range<usize>, std::ops::Range<usize>),
) -> Option<String> {
    let mut ranges = Vec::with_capacity(edits.len());
    let mut size = text.len();
    for edit in edits {
        let start = byte_offset(text, edit.range.start)?;
        let end = byte_offset(text, edit.range.end)?;
        size = size
            .checked_sub(end.checked_sub(start)?)?
            .checked_add(edit.new_text.len())?;
        ranges.push((start, end, &edit.new_text));
    }
    if size > super::editor::LIMIT {
        return None;
    }
    // A server can insert several fragments at one position. Preserve their protocol order.
    ranges.sort_by_key(|(start, _, _)| *start);
    let mut result = String::with_capacity(size);
    let mut copied = 0;
    for (start, end, replacement) in ranges {
        result.push_str(text.get(copied..start)?);
        let inserted = result.len();
        result.push_str(replacement);
        changed(start..end, inserted..result.len());
        copied = end;
    }
    result.push_str(&text[copied..]);
    Some(result)
}

#[cfg(test)]
mod tests;
