//! Locate event declarations inside Vue script setup components.

use super::{Position, Range};
use tree_sitter::Node;

pub(crate) fn position(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    Position {
        line: before.bytes().filter(|c| *c == b'\n').count() as u32,
        character: before
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .encode_utf16()
            .count() as u32,
    }
}

pub(crate) fn declarations(source: &str, event: &str) -> Vec<Range> {
    let mut found = Vec::new();
    let mut search = 0;
    while let Some(start) = source[search..].find("<script") {
        let tag = search + start;
        let Some(close) = source[tag..].find('>') else {
            break;
        };
        let body = tag + close + 1;
        let Some(length) = source[body..].find("</script>") else {
            break;
        };
        search = body + length + 9;
        if !source[tag + 7..body - 1]
            .split_whitespace()
            .any(|a| a == "setup")
        {
            continue;
        }
        let script = &source[body..body + length];
        let Some(tree) = crate::domain::language::tagged_styles::parse(
            script,
            crate::domain::language::Language::TypeScript,
        ) else {
            continue;
        };
        let mut cursor = tree.walk();
        loop {
            let node = cursor.node();
            if node.kind() == "call_expression"
                && node
                    .child_by_field_name("function")
                    .is_some_and(|f| script.get(f.byte_range()) == Some("defineEmits"))
            {
                let mut names = Vec::new();
                if let Some(args) = node
                    .child_by_field_name("type_arguments")
                    .and_then(|n| n.named_child(0))
                    .filter(|n| n.kind() == "object_type")
                {
                    for field in args.named_children(&mut args.walk()) {
                        if let Some(name) = field.child_by_field_name("name") {
                            names.push(name);
                        }
                        if field.kind() == "call_signature"
                            && let Some(param) = field
                                .child_by_field_name("parameters")
                                .and_then(|n| n.named_child(0))
                                .and_then(|p| p.child_by_field_name("type"))
                                .and_then(|n| n.named_child(0))
                                .filter(|n| n.kind() == "literal_type")
                                .and_then(|n| n.named_child(0))
                        {
                            names.push(param);
                        }
                    }
                }
                if let Some(arg) = node
                    .child_by_field_name("arguments")
                    .and_then(|n| n.named_child(0))
                {
                    for child in arg.named_children(&mut arg.walk()) {
                        if arg.kind() == "array" && child.kind() == "string" {
                            names.push(child);
                        }
                        if arg.kind() == "object"
                            && let Some(key) = child.child_by_field_name("key")
                        {
                            names.push(key);
                        }
                    }
                }
                for name in names {
                    if let Some(range) = event_range(name, event, script, body, source) {
                        found.push(range);
                    }
                }
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break;
                }
            }
            if cursor.node() == tree.root_node() {
                break;
            }
        }
    }
    found
}

fn event_range(
    name: Node<'_>,
    event: &str,
    script: &str,
    body: usize,
    source: &str,
) -> Option<Range> {
    let named = if name.kind() == "string" {
        name.named_child(0)?
    } else {
        name
    };
    let value = script.get(named.byte_range())?;
    if value != event
        && !value
            .chars()
            .flat_map(|ch| {
                let separator = ch.is_ascii_uppercase().then_some('-');
                separator
                    .into_iter()
                    .chain(std::iter::once(ch.to_ascii_lowercase()))
            })
            .eq(event.chars())
    {
        return None;
    }
    Some(Range {
        start: position(source, body + named.start_byte()),
        end: position(source, body + named.end_byte()),
    })
}

#[cfg(test)]
mod tests;
