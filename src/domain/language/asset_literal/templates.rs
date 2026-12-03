//! Expand literal file names with immutable string bindings from this document.

use tree_sitter::Node;

pub(super) fn expand(source: &str, template: Node<'_>, offset: usize) -> Option<String> {
    if template.has_error() || template.kind() != "template_string" {
        return None;
    }
    let scopes: Vec<_> = std::iter::successors(Some(template), |n| n.parent()).collect();
    if scopes.iter().any(|n| n.kind() == "with_statement") {
        return None;
    }
    let mut path = String::new();
    let mut selected = false;
    let mut substitutions = 0;
    for part in template.named_children(&mut template.walk()) {
        let text = match part.kind() {
            "string_fragment" => {
                selected |= part.byte_range().contains(&offset);
                source.get(part.byte_range())?
            }
            "template_substitution" if part.named_child_count() == 1 => {
                substitutions += 1;
                if substitutions > 8 || part.byte_range().contains(&offset) {
                    return None;
                }
                let identifier = part.named_child(0)?;
                if identifier.kind() != "identifier" {
                    return None;
                }
                constant(source, source.get(identifier.byte_range())?, &scopes)?
            }
            _ => return None,
        };
        if path.len() + text.len() > 16 * 1024 {
            return None;
        }
        path.push_str(text);
    }
    selected.then_some(path)
}

fn constant<'a>(source: &'a str, name: &str, scopes: &[Node<'_>]) -> Option<&'a str> {
    let root = scopes.last()?;
    let mut nearest = None;
    for (count, (start, _)) in source.match_indices(name).enumerate() {
        if count >= 512 {
            return None;
        }
        let end = start + name.len();
        let Some(leaf) = root.named_descendant_for_byte_range(start, end) else {
            continue;
        };
        if !matches!(
            leaf.kind(),
            "identifier" | "shorthand_property_identifier_pattern" | "type_identifier"
        ) || leaf.byte_range() != (start..end)
        {
            continue;
        }
        let Some((scope, literal)) = binding(leaf) else {
            continue;
        };
        let Some(rank) = scopes.iter().position(|s| *s == scope) else {
            continue;
        };
        match nearest {
            Some((previous, _)) if previous < rank => continue,
            Some((previous, _)) if previous == rank => nearest = Some((rank, None)),
            _ => nearest = Some((rank, literal)),
        }
    }
    let literal = nearest?.1?;
    if literal.kind() != "string"
        || literal.end_byte() > scopes.first()?.start_byte()
        || literal.has_error()
    {
        return None;
    }
    let text = source.get(literal.start_byte() + 1..literal.end_byte().checked_sub(1)?)?;
    (!text.contains(['\\', '\n', '\r'])).then_some(text)
}

/// Return the binding scope and the initializer of a simple const, when available.
fn binding(mut node: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let leaf = node;
    while let Some(parent) = node.parent() {
        let field = |key| parent.child_by_field_name(key) == Some(node);
        match parent.kind() {
            "variable_declarator" if field("name") => {
                let declaration = parent.parent()?;
                let value = (node == leaf
                    && declaration
                        .child_by_field_name("kind")
                        .is_some_and(|kind| kind.kind() == "const"))
                .then(|| parent.child_by_field_name("value"))
                .flatten();
                return Some((
                    scope(declaration, declaration.kind() == "variable_declaration")?,
                    value,
                ));
            }
            "for_in_statement" if field("left") => {
                let kind = parent.child_by_field_name("kind")?;
                let owner = if kind.kind() == "var" {
                    scope(parent, true)?
                } else {
                    parent
                };
                return Some((owner, None));
            }
            "catch_clause" | "arrow_function" if field("parameter") => return Some((parent, None)),
            "formal_parameters" => return Some((parent.parent()?, None)),
            "import_specifier"
                if parent.child_by_field_name("alias").is_some() && !field("alias") =>
            {
                return None;
            }
            "import_clause" | "namespace_import" | "import_specifier" | "import_require_clause" => {
                return Some((scope(parent, false)?, None));
            }
            "function_expression" | "generator_function" | "class" if field("name") => {
                return Some((parent, None));
            }
            "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "enum_declaration"
            | "internal_module"
                if field("name") =>
            {
                return Some((scope(parent, false)?, None));
            }
            "pair_pattern" if field("value") => {}
            "object_assignment_pattern" | "assignment_pattern" if field("left") => {}
            "optional_parameter" | "required_parameter" if field("name") || field("pattern") => {}
            "object_pattern" | "array_pattern" | "rest_pattern" => {}
            _ => return None,
        }
        node = parent;
    }
    None
}

fn scope(node: Node<'_>, function_only: bool) -> Option<Node<'_>> {
    std::iter::successors(node.parent(), |n| n.parent()).find(|n| {
        matches!(
            n.kind(),
            "program"
                | "arrow_function"
                | "function_declaration"
                | "generator_function_declaration"
                | "function_expression"
                | "generator_function"
                | "method_definition"
                | "class_static_block"
        ) || !function_only
            && matches!(
                n.kind(),
                "statement_block" | "for_statement" | "for_in_statement" | "switch_body"
            )
    })
}

#[cfg(test)]
mod tests;
