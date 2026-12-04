//! Convert protocol hints to positions in the unmodified source document.
use super::{Position, Range, byte_offset};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Type,
    Parameter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hint {
    pub byte: usize,
    pub kind: Kind,
    pub label: String,
}

pub(crate) type Hints = BTreeMap<usize, Vec<Hint>>;

pub(crate) fn decode(text: &str, range: Range, value: &Value) -> Hints {
    let mut hints = Hints::new();
    let start = (range.start.line, range.start.character);
    let end = (range.end.line, range.end.character);
    if start > end {
        return hints;
    }
    let lines: Vec<_> = text
        .split('\n')
        .skip(range.start.line as usize)
        .take((range.end.line - range.start.line) as usize + 1)
        .collect();
    for item in value.as_array().into_iter().flatten() {
        let Ok(pos) = serde_json::from_value::<Position>(item["position"].clone()) else {
            continue;
        };
        if !(start..=end).contains(&(pos.line, pos.character)) {
            continue;
        }
        let Some(line) = lines.get((pos.line - range.start.line) as usize) else {
            continue;
        };
        let Some(byte) = byte_offset(
            line,
            Position {
                line: 0,
                character: pos.character,
            },
        ) else {
            continue;
        };
        let kind = match item["kind"].as_u64() {
            Some(1) => Kind::Type,
            Some(2) => Kind::Parameter,
            _ => continue,
        };
        let label = match &item["label"] {
            Value::String(label) => label.clone(),
            Value::Array(parts) => {
                let Some(values) = parts
                    .iter()
                    .map(|part| part["value"].as_str())
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                values.concat()
            }
            _ => continue,
        };
        if label.trim().is_empty() || label.chars().any(char::is_control) {
            continue;
        }
        let mut label = label;
        if item["paddingLeft"] == true {
            label.insert(0, ' ');
        }
        if item["paddingRight"] == true {
            label.push(' ');
        }
        hints
            .entry(pos.line as usize)
            .or_default()
            .push(Hint { byte, kind, label });
    }
    for row in hints.values_mut() {
        row.sort_by_key(|hint| hint.byte);
        row.dedup();
    }
    hints
}

#[cfg(test)]
mod tests;
