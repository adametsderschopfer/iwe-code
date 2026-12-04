//! Identify static local file references at a source position.

use super::{Language, Position, byte_offset, tagged_styles};
use std::{borrow::Cow, ops::Range, path::Path};

mod candidate;
mod markup;
pub(crate) mod native;
mod templates;
pub(crate) use candidate::candidate;

#[derive(Clone, Copy, PartialEq)]
enum Host {
    Script(Language),
    Html,
    Component,
    Astro,
}

fn host(path: &Path) -> Option<Host> {
    let extension = path.extension()?.to_str()?;
    if ["vue", "svelte"]
        .iter()
        .any(|ext| extension.eq_ignore_ascii_case(ext))
    {
        return Some(Host::Component);
    }
    if extension.eq_ignore_ascii_case("astro") {
        return Some(Host::Astro);
    }
    match Language::for_path(path)? {
        Language::Html => Some(Host::Html),
        lang @ (Language::TypeScript
        | Language::JavaScript
        | Language::TypeScriptReact
        | Language::JavaScriptReact) => Some(Host::Script(lang)),
        _ => None,
    }
}

pub(crate) fn supports(path: &Path) -> bool {
    host(path).is_some()
}

pub(crate) fn at<'a>(path: &Path, source: &'a str, position: Position) -> Option<Cow<'a, str>> {
    let host = host(path)?;
    let offset = byte_offset(source, position)?;
    let before = source[..offset].rsplit('\n').next()?;
    let after = source[offset..].split('\n').next()?;
    let line = &source[offset - before.len()..offset + after.len()];
    candidate(line, before.len())?;
    match host {
        Host::Script(language) => script(source, offset, language),
        _ => markup::at(source, offset, host),
    }
}

fn script(source: &str, offset: usize, language: Language) -> Option<Cow<'_, str>> {
    let tree = tagged_styles::parse(source, language)?;
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(offset, offset + 1)?;
    while !matches!(node.kind(), "string" | "template_string") {
        node = node.parent()?;
    }
    let content = unquote(source, node.byte_range())?;
    let literal = node;
    let mut parent = node.parent()?;
    while parent.kind() == "parenthesized_expression" {
        node = parent;
        parent = node.parent()?;
    }
    let attr = match parent.kind() {
        "binary_expression" | "literal_type" | "call_expression" => return None,
        "jsx_expression" => parent.parent().filter(|n| n.kind() == "jsx_attribute"),
        "jsx_attribute" => Some(parent),
        _ => None,
    };
    let name = attr
        .and_then(|attr| attr.named_child(0))
        .map(|name| &source[name.byte_range()]);
    if literal.kind() == "template_string"
        && literal
            .named_children(&mut literal.walk())
            .any(|n| n.kind() == "template_substitution")
    {
        if name.is_some_and(|name| !url_attribute(name)) {
            return None;
        }
        let expanded = templates::expand(source, literal, offset)?;
        return local_file(&expanded, name.is_some()).then_some(Cow::Owned(expanded));
    }
    if let Some(name) = name {
        return attribute(source, name, content, offset).map(Cow::Borrowed);
    }
    let value = &source[content.clone()];
    let module = matches!(parent.kind(), "import_statement" | "export_statement");
    let arguments = (parent.kind() == "arguments" && parent.named_child(0) == Some(node))
        .then(|| parent.parent())
        .flatten();
    let callee = arguments
        .and_then(|call| {
            call.child_by_field_name("function")
                .or_else(|| call.child_by_field_name("constructor"))
        })
        .map(|name| &source[name.byte_range()]);
    if (module || matches!(callee, Some("require" | "import")))
        && (!value.contains('/') || source_module(value))
    {
        return None;
    }
    if !(module || callee.is_some_and(|name| matches!(name, "require" | "import" | "URL")))
        && value.split('/').next()?.contains(char::is_whitespace)
    {
        return None;
    }
    (content.contains(&offset) && local_file(value, callee == Some("URL")))
        .then_some(Cow::Borrowed(value))
}

fn source_module(value: &str) -> bool {
    let Some(ext) = Path::new(value).extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "js" | "cjs"
            | "mjs"
            | "jsx"
            | "ts"
            | "mts"
            | "cts"
            | "tsx"
            | "vue"
            | "svelte"
            | "astro"
            | "css"
            | "scss"
            | "sass"
            | "less"
            | "styl"
    )
}

fn unquote(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let text = source.get(range.clone())?;
    let quote = *text.as_bytes().first()?;
    (text.len() >= 2
        && matches!(quote, b'\'' | b'"' | b'`')
        && text.as_bytes().last() == Some(&quote))
    .then(|| range.start + 1..range.end - 1)
}

fn attribute<'a>(
    source: &'a str,
    name: &str,
    range: Range<usize>,
    offset: usize,
) -> Option<&'a str> {
    if !range.contains(&offset) {
        return None;
    }
    let value = &source[range.clone()];
    if candidate::is_srcset(name) {
        let item = candidate::srcset(value, offset - range.start)?;
        return Some(&value[item]);
    }
    (url_attribute(name) && local_file(value, true)).then_some(value)
}

fn url_attribute(name: &str) -> bool {
    ["src", "href", "poster", "xlink:href", "xlinkHref", "data"]
        .iter()
        .any(|attr| name.eq_ignore_ascii_case(attr))
}

fn local_file(value: &str, allow_extensionless: bool) -> bool {
    let file = value.split(['#', '?']).next().unwrap_or_default();
    let path = Path::new(file);
    let has_name = match path.extension().and_then(|ext| ext.to_str()) {
        Some(extension) => !extension.is_empty() && extension.chars().all(char::is_alphanumeric),
        None => {
            allow_extensionless
                && (file.starts_with('/') || file.starts_with("./") || file.starts_with("../"))
                && !file.ends_with('/')
                && path.file_name().is_some()
        }
    };
    has_name
        && !file.starts_with("//")
        && !file.contains(':')
        && value.trim() == value
        && !value
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\\' | '{' | '}' | '<' | '>'))
}

#[cfg(test)]
mod tests;
