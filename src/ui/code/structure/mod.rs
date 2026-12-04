//! Refine lexical spans with the roles assigned by a language grammar.
mod php;
mod styles;
#[cfg(test)]
mod tests;
use crate::ui::theme::{Tone, syntax};
use std::{collections::BTreeMap, ops::Range, sync::LazyLock};
use tree_sitter::{
    Language, ParseOptions, Parser, Query, QueryCursor, QueryCursorOptions, StreamingIterator,
};

pub(crate) type Span = (Range<usize>, Tone);

struct Grammar {
    language: Language,
    query: Query,
    roles: Vec<Tone>,
    template: Option<u32>,
}

impl Grammar {
    fn new(language: Language, source: &str) -> Self {
        let query = Query::new(&language, source).expect("Valid bundled highlighting query");
        let roles = query
            .capture_names()
            .iter()
            .map(|name| match *name {
                "template" => syntax::TEXT,
                "type" => syntax::TYPE,
                "type-parameter" => syntax::TYPE_PARAMETER,
                "namespace" => syntax::NAMESPACE,
                "constant" => syntax::CONSTANT,
                "keyword" => syntax::KEYWORD,
                "function" => syntax::FUNCTION,
                "method" => syntax::METHOD,
                "variable" => syntax::VARIABLE,
                "field" => syntax::FIELD,
                "parameter" => syntax::PARAMETER,
                "lifetime" => syntax::LIFETIME,
                "macro" => syntax::MACRO,
                "attribute" => syntax::DECORATOR,
                _ => unreachable!("Unknown bundled highlighting capture"),
            })
            .collect();
        Self {
            language,
            template: query.capture_index_for_name("template"),
            query,
            roles,
        }
    }
}

fn grammar(extension: &str) -> Option<&'static LazyLock<Grammar>> {
    static RUST: LazyLock<Grammar> =
        LazyLock::new(|| Grammar::new(tree_sitter_rust::LANGUAGE.into(), include_str!("rust.scm")));
    static PHP: LazyLock<Grammar> = LazyLock::new(|| {
        Grammar::new(
            tree_sitter_php::LANGUAGE_PHP.into(),
            include_str!("php.scm"),
        )
    });
    static GO: LazyLock<Grammar> =
        LazyLock::new(|| Grammar::new(tree_sitter_go::LANGUAGE.into(), include_str!("go.scm")));
    static TS: LazyLock<Grammar> = LazyLock::new(|| {
        Grammar::new(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            include_str!("typescript.scm"),
        )
    });
    static TSX: LazyLock<Grammar> = LazyLock::new(|| {
        Grammar::new(
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            concat!(include_str!("typescript.scm"), include_str!("tsx.scm")),
        )
    });
    Some(match extension {
        "rust" | "rs" => &RUST,
        "php" | "phtml" => &PHP,
        "go" => &GO,
        "ts" | "cts" | "mts" | "typescript" => &TS,
        "js" | "jsx" | "tsx" | "javascript" | "mjs" | "cjs" | "javascriptreact"
        | "typescriptreact" => &TSX,
        _ => return None,
    })
}

#[derive(Debug, Default)]
pub(crate) struct Roles {
    lines: BTreeMap<usize, Vec<Span>>,
}

impl Roles {
    pub(crate) fn supports(extension: &str) -> bool {
        grammar(extension).is_some()
    }

    pub(crate) fn parse(extension: &str, text: &str) -> Self {
        Self::parse_until(extension, text, || false)
    }

    pub(crate) fn parse_until(extension: &str, text: &str, cancelled: impl Fn() -> bool) -> Self {
        let mut roles = Self::default();
        let Some(grammar) = grammar(extension) else {
            return roles;
        };
        let mut parser = Parser::new();
        parser
            .set_language(&grammar.language)
            .expect("Compatible bundled grammar");
        let options = ParseOptions::new();
        let mut stop_parse = |_: &tree_sitter::ParseState| cancelled();
        let Some(tree) = parser.parse_with_options(
            &mut |offset, _| &text.as_bytes()[offset..],
            None,
            Some(options.progress_callback(&mut stop_parse)),
        ) else {
            return roles;
        };
        let mut cursor = QueryCursor::new();
        let mut stop_query = |_: &tree_sitter::QueryCursorState| cancelled();
        let options = QueryCursorOptions::new().progress_callback(&mut stop_query);
        let mut captures = cursor.captures_with_options(
            &grammar.query,
            tree.root_node(),
            text.as_bytes(),
            options,
        );
        let mut styles = Self::default();
        let has_styles = grammar.template.is_some()
            && (text.contains("styled-components") || text.contains("@emotion/"));
        let mut previous_pattern = 0;
        let mut php_parameters = php::Parameters::default();
        while let Some((matched, index)) = captures.next() {
            let capture = matched.captures[*index];
            if Some(capture.index) == grammar.template {
                if has_styles {
                    styles::highlight(&tree, text, capture.node, &mut styles, &cancelled);
                }
                continue;
            }
            let start = capture.node.start_position();
            let end = capture.node.end_position();
            if start.row == end.row && start.column < end.column {
                let range = start.column..end.column;
                let mut tone = grammar.roles[capture.index as usize];
                if tone == syntax::VARIABLE
                    && matches!(extension, "php" | "phtml")
                    && php_parameters.contains(capture.node, text)
                {
                    tone = syntax::PARAMETER;
                }
                let spans = roles.lines.entry(start.row).or_default();
                if let Some((previous, current)) = spans.last_mut()
                    && *previous == range
                {
                    // A later query pattern can refine a general capture of the same identifier.
                    if matched.pattern_index >= previous_pattern {
                        *current = tone;
                        previous_pattern = matched.pattern_index;
                    }
                } else {
                    spans.push((range, tone));
                    previous_pattern = matched.pattern_index;
                }
            }
        }
        for (line, mut spans) in styles.lines {
            spans.sort_by_key(|(range, _)| range.start);
            let host = roles.lines.entry(line).or_default();
            *host = compose(host, &spans);
        }
        roles
    }

    pub(crate) fn line(&self, line: usize) -> &[Span] {
        self.lines.get(&line).map_or(&[], Vec::as_slice)
    }

    pub(super) fn reserved_bytes(&self) -> usize {
        self.lines
            .values()
            .map(|line| {
                std::mem::size_of::<(usize, Vec<Span>)>()
                    + line.capacity() * std::mem::size_of::<Span>()
            })
            .sum()
    }
}

/// Overlay ordered, disjoint symbol ranges. Preserve lexical colors on either side.
pub(crate) fn compose(lower: &[Span], upper: &[Span]) -> Vec<Span> {
    let mut output: Vec<Span> = Vec::with_capacity(lower.len() + upper.len());
    let mut emit = |start, end, tone| {
        if start < end {
            if let Some((range, previous)) = output.last_mut()
                && range.end == start
                && *previous == tone
            {
                range.end = end;
            } else {
                output.push((start..end, tone));
            }
        }
    };
    let mut index = 0;
    let mut consumed = 0;
    for (top, tone) in upper {
        if top.start < consumed {
            continue;
        }
        while let Some((bottom, lexical)) = lower.get(index) {
            if bottom.start >= top.start {
                break;
            }
            emit(
                bottom.start.max(consumed),
                bottom.end.min(top.start),
                *lexical,
            );
            if bottom.end > top.start {
                break;
            }
            index += 1;
        }
        emit(top.start, top.end, *tone);
        consumed = top.end;
        while lower
            .get(index)
            .is_some_and(|(range, _)| range.end <= consumed)
        {
            index += 1;
        }
    }
    for (range, tone) in &lower[index..] {
        emit(range.start.max(consumed), range.end, *tone);
    }
    output
}
