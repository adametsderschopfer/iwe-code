//! Apply the CSS grammar to literal text in a recognized tagged template.

use super::Roles;
use crate::{
    domain::language::tagged_styles,
    ui::code::{PALETTE, SYNTAXES, highlight_line},
};
use tree_sitter::{Node, Tree};
use two_face::re_exports::syntect::easy::HighlightLines;

pub(super) fn highlight(
    tree: &Tree,
    text: &str,
    template: Node<'_>,
    output: &mut Roles,
    cancelled: &impl Fn() -> bool,
) {
    if tagged_styles::imported_template(tree, text, template, true, true).is_none() {
        return;
    }
    let Some(ranges) = tagged_styles::literal_ranges(text, template) else {
        return;
    };
    let (Some(first), Some(last)) = (ranges.first(), ranges.last()) else {
        return;
    };
    let Some(grammar) = SYNTAXES.find_syntax_by_token("css") else {
        return;
    };

    // Preserve byte offsets and line breaks in interpolations. Paint only the literal ranges below.
    let mut masked = String::with_capacity(last.end - first.start);
    let mut position = first.start;
    for range in &ranges {
        masked.extend(
            text.as_bytes()[position..range.start]
                .iter()
                .map(|b| match b {
                    b'\n' => '\n',
                    b'\r' => '\r',
                    _ => ' ',
                }),
        );
        masked.push_str(&text[range.clone()]);
        position = range.end;
    }
    let mut parser = HighlightLines::new(grammar, &PALETTE);
    let mut scratch = String::new();
    let _ = highlight_line(&mut parser, "*{", &mut scratch);
    let point = template.start_position();
    let mut line_start = first.start;
    let mut pieces = ranges.iter().peekable();
    for (index, line) in masked.split_inclusive('\n').enumerate() {
        if cancelled() {
            return;
        }
        let column = if index == 0 { point.column + 1 } else { 0 };
        let content = line.trim_end_matches(['\r', '\n']);
        if content.len() <= 16 * 1024 {
            for (range, tone) in highlight_line(&mut parser, content, &mut scratch) {
                let start = line_start + range.start;
                let end = line_start + range.end;
                while let Some(literal) = pieces.peek() {
                    if literal.start >= end {
                        break;
                    }
                    let from = start.max(literal.start);
                    let to = end.min(literal.end);
                    if from < to {
                        output.lines.entry(point.row + index).or_default().push((
                            column + (from - line_start)..column + (to - line_start),
                            tone,
                        ));
                    }
                    if literal.end > end {
                        break;
                    }
                    pieces.next();
                }
            }
        }
        line_start += line.len();
    }
}
