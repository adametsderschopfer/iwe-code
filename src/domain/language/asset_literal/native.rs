//! Identify Rust includes, Go embed patterns, and quoted headers in cgo preambles.

use super::super::{Language, Position, byte_offset};
use std::ops::Range;
use tree_sitter::Parser;

pub(crate) enum Resource {
    Include(String),
    Embed(String),
    Header(String),
}

mod cgo;

pub(crate) fn at(language: Language, source: &str, position: Position) -> Option<Resource> {
    let index = byte_offset(source, position)?;
    let start = source[..index].rfind('\n').map_or(0, |i| i + 1);
    let line = source[start..].lines().next()?;
    let candidate = candidate(language, line, index - start)?;
    let grammar = match language {
        Language::Rust => tree_sitter_rust::LANGUAGE,
        Language::Go => tree_sitter_go::LANGUAGE,
        _ => return None,
    };
    let mut parser = Parser::new();
    parser.set_language(&grammar.into()).ok()?;
    let tree = parser.parse(source, None)?;
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(index, index + 1)?;
    if language == Language::Go {
        if cgo::header(line, index - start).is_some() {
            return (node.kind() == "comment" && cgo::preamble(source, node))
                .then(|| Resource::Header(line[candidate].to_owned()));
        }
        return (node.kind() == "comment"
            && node.start_byte() == start + line.len() - line.trim_start().len())
        .then(|| Resource::Embed(line[candidate].to_owned()));
    }
    while !matches!(node.kind(), "string_literal" | "raw_string_literal") {
        node = node.parent()?;
    }
    let arguments = node.parent()?;
    let call = arguments.parent()?;
    if arguments.kind() != "token_tree" || call.kind() != "macro_invocation" {
        return None;
    }
    let name = &source[call.child_by_field_name("macro")?.byte_range()];
    let name = name.trim_start_matches("::");
    let name = name
        .strip_prefix("std::")
        .or_else(|| name.strip_prefix("core::"))
        .unwrap_or(name);
    if !matches!(name, "include" | "include_str" | "include_bytes") {
        return None;
    }
    let mut cursor = arguments.walk();
    let mut children = arguments.children(&mut cursor).filter(|n| !n.is_extra());
    children.next()?;
    if children.next()? != node {
        return None;
    }
    let next = children.next()?;
    if next.kind() == "," {
        children.next()?;
    }
    if children.next().is_some() || arguments.has_error() {
        return None;
    }
    let literal = litrs::StringLit::parse(&source[node.byte_range()]).ok()?;
    literal
        .suffix()
        .is_empty()
        .then(|| Resource::Include(literal.into_value().into_owned()))
}

/// Cheap, line-local hit testing precedes syntax-tree validation.
pub(crate) fn candidate(language: Language, line: &str, byte: usize) -> Option<Range<usize>> {
    let before = line.get(..byte)?;
    if language == Language::Rust {
        let start = before.rfind('"')? + 1;
        let end = byte + line.get(byte..)?.find('"')?;
        return (byte < end).then_some(start..end);
    }
    if language != Language::Go {
        return None;
    }
    if let Some(header) = cgo::header(line, byte) {
        return Some(header);
    }
    let directive = line.trim_start().strip_prefix("//go:embed")?;
    if !directive.starts_with(char::is_whitespace) {
        return None;
    }
    let mut rest = directive.trim_start();
    while !rest.is_empty() {
        let first = rest.chars().next()?;
        let length = if matches!(first, '"' | '`') {
            let mut escaped = false;
            rest[1..].char_indices().find_map(|(i, ch)| {
                let closes = !escaped && ch == first;
                escaped = first == '"' && !escaped && ch == '\\';
                closes.then_some(i + 2)
            })?
        } else {
            rest.find(char::is_whitespace).unwrap_or(rest.len())
        };
        let start = line.len() - rest.len();
        let range = start..start + length;
        let next = &rest[length..];
        if !next.is_empty() && !next.starts_with(char::is_whitespace) {
            return None;
        }
        if range.contains(&byte) {
            return Some(range);
        }
        rest = next.trim_start();
    }
    None
}
