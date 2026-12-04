//! Project CSS from imported tagged templates while preserving source UTF-16 positions.

pub(crate) mod angular;

use super::{Language, Position, Range, byte_offset, embedded::Block};
use std::ops::Range as Bytes;
use tree_sitter::{Node, Parser};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Tag {
    Styled,
    Css,
}

/// A tagged template only owns its literal spans. Interpolations continue using TypeScript.
pub(crate) fn parse(text: &str, language: Language) -> Option<tree_sitter::Tree> {
    let grammar = match language {
        Language::JavaScriptReact | Language::TypeScriptReact | Language::JavaScript => {
            tree_sitter_typescript::LANGUAGE_TSX
        }
        Language::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        _ => return None,
    };
    let mut parser = Parser::new();
    parser.set_language(&grammar.into()).ok()?;
    parser.parse(text, None)
}

pub(crate) fn at(
    tree: &tree_sitter::Tree,
    text: &str,
    position: Position,
    styled: bool,
    emotion: bool,
) -> Option<Block> {
    let offset = byte_offset(text, position)?;
    let root = tree.root_node();
    let mut node = root.descendant_for_byte_range(offset, offset)?;
    loop {
        match node.kind() {
            "template_substitution" => return None,
            "template_string" => break,
            _ => node = node.parent()?,
        }
    }
    imported_template(tree, text, node, styled, emotion)?;
    project(text, node, offset, true)
}

/// Share import and scope checks between CSS language requests and source highlighting.
pub(crate) fn imported_template(
    tree: &tree_sitter::Tree,
    text: &str,
    node: Node<'_>,
    styled: bool,
    emotion: bool,
) -> Option<()> {
    let root = tree.root_node();
    let call = node.parent()?;
    let typed_tree;
    let tag = if call.kind() == "call_expression"
        && call.child_by_field_name("arguments") == Some(node)
    {
        call.child_by_field_name("function")?
    } else {
        // The TSX grammar can parse a generic tagged template as two comparison operators.
        // Parse its prefix as a typed call and require a real type argument list.
        let prefix = text.get(..node.start_byte())?;
        if !prefix.ends_with('>') {
            return None;
        }
        let mut parser = Parser::new();
        parser.set_language(&tree.language()).ok()?;
        typed_tree = parser.parse(format!("{prefix}()"), None)?;
        let mut args = typed_tree
            .root_node()
            .descendant_for_byte_range(prefix.len() + 1, prefix.len() + 1)?;
        while args.kind() != "arguments" {
            args = args.parent()?;
        }
        let typed_call = args.parent()?;
        typed_call.child_by_field_name("type_arguments")?;
        typed_call.child_by_field_name("function")?
    };
    let mut head = tag;
    while !matches!(head.kind(), "identifier") {
        head = match head.kind() {
            "member_expression" => head.child_by_field_name("object")?,
            "call_expression" | "instantiation_expression" => {
                head.child_by_field_name("function")?
            }
            _ => return None,
        };
    }
    let name = source(text, head)?;
    let kind = imported(root, text, name, styled, emotion)?;
    if kind == Tag::Css && head != tag {
        return None;
    }
    if head == tag && kind == Tag::Styled {
        return None;
    }
    // Helpers supplied by another function can shadow the module import.
    let mut scope = call;
    while let Some(parent) = scope.parent() {
        if let Some(parameters) = parent
            .child_by_field_name("parameters")
            .or_else(|| parent.child_by_field_name("parameter"))
            && binds(parameters, text, name)
        {
            return None;
        }
        if parent.kind() == "statement_block" && local_binding(parent, text, name) {
            return None;
        }
        scope = parent;
    }
    Some(())
}

fn source<'s>(text: &'s str, node: Node<'_>) -> Option<&'s str> {
    text.get(node.byte_range())
}

fn binds(node: Node<'_>, text: &str, name: &str) -> bool {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => source(text, node) == Some(name),
        "required_parameter" | "optional_parameter" | "variable_declarator" => node
            .child_by_field_name("pattern")
            .or_else(|| node.child_by_field_name("name"))
            .is_some_and(|v| binds(v, text, name)),
        "pair_pattern" => node
            .child_by_field_name("value")
            .is_some_and(|v| binds(v, text, name)),
        "assignment_pattern" => node
            .child_by_field_name("left")
            .is_some_and(|v| binds(v, text, name)),
        "formal_parameters" | "object_pattern" | "array_pattern" | "rest_pattern" => node
            .named_children(&mut node.walk())
            .any(|v| binds(v, text, name)),
        _ => false,
    }
}

fn local_binding(scope: Node<'_>, text: &str, name: &str) -> bool {
    scope
        .named_children(&mut scope.walk())
        .any(|child| match child.kind() {
            "lexical_declaration" | "variable_declaration" => child
                .named_children(&mut child.walk())
                .any(|v| binds(v, text, name)),
            "function_declaration" | "class_declaration" => {
                child
                    .child_by_field_name("name")
                    .and_then(|v| source(text, v))
                    == Some(name)
            }
            _ => false,
        })
}

fn imported(root: Node<'_>, text: &str, binding: &str, styled: bool, emotion: bool) -> Option<Tag> {
    for import in root
        .named_children(&mut root.walk())
        .filter(|n| n.kind() == "import_statement")
    {
        if import
            .children(&mut import.walk())
            .any(|node| node.kind() == "type")
        {
            continue;
        }
        let Some(module_node) = import.child_by_field_name("source") else {
            continue;
        };
        let module = source(text, module_node)?.trim_matches(['\'', '"']);
        let default = match module {
            "styled-components" | "styled-components/native" if styled => Some(Tag::Styled),
            "@emotion/styled" if emotion => Some(Tag::Styled),
            "@emotion/react" | "@emotion/css" if emotion => None,
            _ => continue,
        };
        let Some(clause) = import
            .named_children(&mut import.walk())
            .find(|n| n.kind() == "import_clause")
        else {
            continue;
        };
        for local in clause.named_children(&mut clause.walk()) {
            if local.kind() == "identifier" && source(text, local) == Some(binding) {
                return default;
            }
            if local.kind() != "named_imports" {
                continue;
            }
            for spec in local.named_children(&mut local.walk()) {
                if spec
                    .children(&mut spec.walk())
                    .any(|node| node.kind() == "type")
                {
                    continue;
                }
                let Some(name) = spec.child_by_field_name("name") else {
                    continue;
                };
                if source(text, spec.child_by_field_name("alias").unwrap_or(name)) != Some(binding)
                {
                    continue;
                }
                return match source(text, name)? {
                    "default" | "styled" => default,
                    "css" if module != "@emotion/styled" => Some(Tag::Css),
                    _ => None,
                };
            }
        }
    }
    None
}

/// Source byte ranges that belong to CSS. Template delimiters and host expressions stay outside.
pub(crate) fn literal_ranges(text: &str, template: Node<'_>) -> Option<Vec<Bytes<usize>>> {
    let begin = template.start_byte() + 1;
    let delimiter = text.as_bytes().get(template.start_byte())?;
    let end = template.end_byte()
        - usize::from(
            template.end_byte() > begin
                && text.as_bytes().get(template.end_byte() - 1) == Some(delimiter),
        );
    let mut spans: Vec<Bytes<usize>> = Vec::new();
    let mut start = begin;
    for hole in template
        .named_children(&mut template.walk())
        .filter(|n| n.kind() == "template_substitution")
    {
        spans.push(start..hole.start_byte());
        start = hole.end_byte();
    }
    spans.push(start..end);
    Some(spans)
}

fn project(text: &str, template: Node<'_>, offset: usize, declarations: bool) -> Option<Block> {
    let spans = literal_ranges(text, template)?;
    let end = spans.last()?.end;
    if !spans.iter().any(|r| r.start <= offset && offset <= r.end) {
        return None;
    }

    let mut ranges = Vec::new();
    let mut output = String::with_capacity(text.len());
    let mut position = Position {
        line: 0,
        character: 0,
    };
    let mut previous = 0;
    for span in spans {
        mask(&mut output, &text[previous..span.start], &mut position);
        let start = position;
        for ch in text[span.clone()].chars() {
            advance(&mut position, ch);
            output.push(ch);
        }
        ranges.push(Range {
            start,
            end: position,
        });
        previous = span.end;
    }
    mask(
        &mut output,
        &text[previous..template.end_byte()],
        &mut position,
    );
    // The artificial selector occupies columns before the opening backtick.
    // Use two consecutive padding columns and preserve every source line break.
    if declarations {
        let prefix_end = output.find("  ")?;
        output.replace_range(prefix_end..prefix_end + 2, "*{");
        if end < template.end_byte() {
            output.pop();
            output.push('}');
        }
    }
    Some(Block {
        language: Language::Css,
        extension: "css",
        start: template.start_position().row,
        end: template.end_position().row + 1,
        text: output,
        editable: Some(ranges),
    })
}

fn mask(output: &mut String, text: &str, position: &mut Position) {
    for ch in text.chars() {
        if matches!(ch, '\n' | '\r') {
            output.push(ch);
        } else {
            output.extend(std::iter::repeat_n(' ', ch.len_utf16()));
        }
        advance(position, ch);
    }
}

fn advance(position: &mut Position, ch: char) {
    if ch == '\n' {
        position.line += 1;
        position.character = 0;
    } else {
        position.character += ch.len_utf16() as u32;
    }
}

#[cfg(test)]
mod tests;
