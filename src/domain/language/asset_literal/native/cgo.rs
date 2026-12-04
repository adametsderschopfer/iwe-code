//! Recognize quoted C headers only inside the comment group attached to a cgo import.

use std::ops::Range;
use tree_sitter::Node;

pub(super) fn header(line: &str, byte: usize) -> Option<Range<usize>> {
    let line_start = line.trim_start();
    let directive = line_start
        .strip_prefix("//")
        .or_else(|| line_start.strip_prefix("/*"))
        .unwrap_or(line_start)
        .trim_start()
        .strip_prefix('#')?
        .trim_start();
    let argument = directive
        .strip_prefix("include")?
        .trim_start()
        .strip_prefix('"')?;
    let end = argument.find('"')?;
    let path = &argument[..end];
    if path.is_empty() || path.contains(['\\', '\0']) || std::path::Path::new(path).is_absolute() {
        return None;
    }
    let start = line.len() - argument.len();
    let range = start..start + end;
    range.contains(&byte).then_some(range)
}

pub(super) fn preamble(source: &str, mut node: Node<'_>) -> bool {
    let line_prefix = source[..node.start_byte()]
        .rsplit('\n')
        .next()
        .unwrap_or_default();
    if !line_prefix.trim().is_empty() {
        return false;
    }
    loop {
        let Some(next) = node.next_named_sibling() else {
            return false;
        };
        let gap = &source[node.end_byte()..next.start_byte()];
        if !gap.trim().is_empty() || next.start_position().row != node.end_position().row + 1 {
            return false;
        }
        match next.kind() {
            "comment" => node = next,
            "import_spec" => return c_import(source, next),
            "import_declaration" => {
                let mut children = next.walk();
                let Some(body) = next
                    .named_children(&mut children)
                    .find(|child| !child.is_extra())
                else {
                    return false;
                };
                if body.kind() == "import_spec" {
                    return c_import(source, body);
                }
                let mut cursor = body.walk();
                let mut inside = body.named_children(&mut cursor);
                // A spec's own documentation takes precedence over the declaration's documentation.
                return inside.next().is_some_and(|spec| c_import(source, spec))
                    && inside.next().is_none();
            }
            _ => return false,
        }
    }
}

fn c_import(source: &str, node: Node<'_>) -> bool {
    node.kind() == "import_spec"
        && node.child_by_field_name("name").is_none()
        && node
            .child_by_field_name("path")
            .is_some_and(|p| matches!(&source[p.byte_range()], "\"C\"" | "`C`"))
}
