//! Identify static component styles declared through Angular's Component decorator.

use super::{Block, Position, byte_offset, project, source};
use tree_sitter::{Node, Tree};

pub(crate) fn at(tree: &Tree, text: &str, position: Position) -> Option<Block> {
    let offset = byte_offset(text, position)?;
    let mut literal = tree.root_node().descendant_for_byte_range(offset, offset)?;
    while !matches!(literal.kind(), "string" | "template_string") {
        if literal.kind() == "template_substitution" {
            return None;
        }
        literal = literal.parent()?;
    }
    // Escaped bytes change the interpretation of CSS. Preserve ordinary strings for TypeScript.
    if literal
        .named_children(&mut literal.walk())
        .any(|n| matches!(n.kind(), "escape_sequence" | "template_substitution"))
    {
        return None;
    }
    let value = literal
        .parent()
        .filter(|n| n.kind() == "array")
        .unwrap_or(literal);
    let pair = value.parent()?;
    if pair.kind() != "pair"
        || pair.child_by_field_name("value")? != value
        || source(text, pair.child_by_field_name("key")?)?.trim_matches(['\'', '"']) != "styles"
    {
        return None;
    }
    let object = pair.parent()?;
    let args = object.parent()?;
    let call = args.parent()?;
    if object.kind() != "object"
        || args.kind() != "arguments"
        || call.kind() != "call_expression"
        || call.parent()?.kind() != "decorator"
    {
        return None;
    }
    let binding = call.child_by_field_name("function")?;
    if binding.kind() != "identifier"
        || !is_component(tree.root_node(), text, source(text, binding)?)
    {
        return None;
    }
    project(text, literal, offset, false)
}

fn is_component(root: Node<'_>, text: &str, name: &str) -> bool {
    root.named_children(&mut root.walk())
        .filter(|n| n.kind() == "import_statement")
        .any(|import| {
            if import
                .child_by_field_name("source")
                .and_then(|n| source(text, n))
                .map(|s| s.trim_matches(['\'', '"']))
                != Some("@angular/core")
            {
                return false;
            }
            import
                .named_children(&mut import.walk())
                .filter(|n| n.kind() == "import_clause")
                .any(|clause| {
                    clause
                        .named_children(&mut clause.walk())
                        .filter(|n| n.kind() == "named_imports")
                        .any(|named| {
                            named.named_children(&mut named.walk()).any(|spec| {
                                spec.child_by_field_name("name").is_some_and(|original| {
                                    source(text, original) == Some("Component")
                                        && source(
                                            text,
                                            spec.child_by_field_name("alias").unwrap_or(original),
                                        ) == Some(name)
                                })
                            })
                        })
                })
        })
}
