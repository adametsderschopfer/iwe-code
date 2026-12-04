//! Color documentation examples with the same grammars and palette as source files.

use super::{PALETTE, SYNTAXES, highlight_line};
use crate::ui::theme::{Theme, Tone, syntax};
use iced::widget::text::Span;
use std::{cell::RefCell, collections::HashMap, ops::Range};
use two_face::re_exports::syntect::easy::HighlightLines;

type Tokens = Vec<(Range<usize>, Tone)>;

/// A documentation card retains token ranges until its source changes.
#[derive(Default)]
pub(crate) struct Snippets {
    languages: RefCell<HashMap<String, HashMap<String, Tokens>>>,
}

impl Snippets {
    pub(crate) fn spans<'a>(
        &self,
        language: &str,
        source: &'a str,
        theme: &Theme,
    ) -> Vec<Span<'a>> {
        let mut languages = self.languages.borrow_mut();
        let snippets = languages.entry(language.to_owned()).or_default();
        if !snippets.contains_key(source) {
            snippets.insert(source.to_owned(), tokens(language, source));
        }
        let mut spans = Vec::new();
        let mut cursor = 0;
        for (range, tone) in &snippets[source] {
            if cursor < range.start {
                spans.push(Span::new(&source[cursor..range.start]));
            }
            spans.push(Span::new(&source[range.clone()]).color(tone.resolve(theme)));
            cursor = range.end;
        }
        if cursor < source.len() {
            spans.push(Span::new(&source[cursor..]));
        }
        spans
    }
}

fn tokens(language: &str, source: &str) -> Tokens {
    let language = match language {
        "typescriptreact" | "javascriptreact" | "jsx" => "tsx",
        "postcss" => "css",
        "cjs" | "mjs" | "javascript" => "js",
        "cts" | "mts" | "typescript" => "ts",
        other => other,
    };
    let Some(grammar) = SYNTAXES.find_syntax_by_token(language) else {
        return vec![];
    };
    let mut parser = HighlightLines::new(grammar, &PALETTE);
    let mut tokens = Vec::new();
    let roles = super::structure::Roles::parse(language, source);
    let mut offset = 0;
    let mut scratch = String::new();
    for (index, line) in source.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += line.len();
        let content = line.trim_end_matches(['\r', '\n']);
        if content.len() > 16 * 1024 {
            continue;
        }
        let mut spans = highlight_line(&mut parser, content, &mut scratch);
        if !roles.line(index).is_empty() {
            spans = super::structure::compose(&spans, roles.line(index));
        }
        for (range, tone) in spans {
            if tone != syntax::TEXT {
                tokens.push((start + range.start..start + range.end, tone));
            }
        }
    }
    tokens
}

/// Prepare a complete line for the same match highlighting used by source comparisons.
pub(crate) fn colored_line(language: &str, source: &str) -> Vec<(String, Tone)> {
    let mut segments = Vec::new();
    let mut cursor = 0;
    for (range, tone) in tokens(language, source) {
        if cursor < range.start {
            segments.push((source[cursor..range.start].to_owned(), syntax::TEXT));
        }
        segments.push((source[range.clone()].to_owned(), tone));
        cursor = range.end;
    }
    if cursor < source.len() {
        segments.push((source[cursor..].to_owned(), syntax::TEXT));
    }
    segments
}
