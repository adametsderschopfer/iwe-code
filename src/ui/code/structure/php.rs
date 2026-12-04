//! Keep parameter references local to the PHP function that declares them.

use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

#[derive(Default)]
pub(super) struct Parameters<'a>(HashMap<usize, HashSet<&'a str>>);

impl<'a> Parameters<'a> {
    pub(super) fn contains(&mut self, variable: Node<'_>, source: &'a str) -> bool {
        let mut scope = variable;
        while !matches!(
            scope.kind(),
            "function_definition" | "method_declaration" | "arrow_function" | "anonymous_function"
        ) {
            let Some(parent) = scope.parent() else {
                return false;
            };
            scope = parent;
        }
        let names = self.0.entry(scope.id()).or_insert_with(|| {
            let mut names = HashSet::new();
            if let Some(parameters) = scope.child_by_field_name("parameters") {
                for argument in parameters.named_children(&mut parameters.walk()) {
                    if let Some(mut name) = argument.child_by_field_name("name") {
                        if name.kind() == "by_ref" {
                            let Some(inner) = name.named_child(0) else {
                                continue;
                            };
                            name = inner;
                        }
                        if name.kind() == "variable_name" {
                            names.insert(&source[name.byte_range()]);
                        }
                    }
                }
            }
            names
        });
        names.contains(&source[variable.byte_range()])
    }
}
