use super::{Host, Language, attribute, script, unquote};
use crate::domain::language::css::Sheet;
use std::{borrow::Cow, ops::Range};
use tree_sitter::{Node, Parser};

pub(super) fn at(source: &str, offset: usize, host: Host) -> Option<Cow<'_, str>> {
    if host == Host::Astro
        && let Some(frontmatter) = frontmatter(source)
        && offset < frontmatter.end
    {
        return script(
            source.get(frontmatter.clone())?,
            offset.checked_sub(frontmatter.start)?,
            Language::TypeScript,
        );
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_html::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(source, None)?;
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(offset, offset + 1)?;
    loop {
        match node.kind() {
            "attribute" => return html_attribute(source, node, offset, host).map(Cow::Borrowed),
            "raw_text" => {
                let slice = &source[node.byte_range()];
                let cursor = offset - node.start_byte();
                return match node.parent()?.kind() {
                    "script_element" => script(slice, cursor, Language::JavaScript),
                    "style_element" => style(slice, cursor).map(Cow::Borrowed),
                    _ => None,
                };
            }
            // HTML does not parse braced Svelte and Astro expressions. TSX handles their attributes.
            "start_tag" | "self_closing_tag" if host != Host::Html && node.has_error() => {
                return script(
                    &source[node.byte_range()],
                    offset - node.start_byte(),
                    Language::TypeScriptReact,
                );
            }
            _ => node = node.parent()?,
        }
    }
}

fn style(source: &str, offset: usize) -> Option<&str> {
    let link = Sheet::parse(source)
        .links
        .into_iter()
        .find(|link| link.bytes.contains(&offset) && !link.import)?;
    let start = link.bytes.start + source[link.bytes.clone()].find(&link.path)?;
    let content = start..start + link.path.len();
    (content.contains(&offset) && super::local_file(&link.path, true)).then(|| &source[content])
}

fn html_attribute<'a>(
    source: &'a str,
    attr: Node<'_>,
    offset: usize,
    host: Host,
) -> Option<&'a str> {
    let name = &source[attr.named_child(0)?.byte_range()];
    let value = attr.named_child(1)?;
    let mut range = value.byte_range();
    if value.kind() == "quoted_attribute_value" {
        range = unquote(source, range)?;
    }
    if name.eq_ignore_ascii_case("style") && range.contains(&offset) {
        return style(&source[range.clone()], offset - range.start);
    }
    let angular = name
        .strip_prefix('[')
        .and_then(|name| name.strip_suffix(']'));
    let vue = (host != Host::Html)
        .then(|| {
            name.strip_prefix("v-bind:")
                .or_else(|| name.strip_prefix(':'))
        })
        .flatten();
    if let Some(name) = angular.or(vue) {
        let range = static_expression(source, range)?;
        return attribute(source, name, range, offset);
    }
    attribute(source, name, range, offset)
}

fn static_expression(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let raw = &source[range.clone()];
    let trimmed = raw.trim();
    let start = range.start + raw.len() - raw.trim_start().len();
    let range = unquote(source, start..start + trimmed.len())?;
    (!source[range.clone()].contains(trimmed.chars().next()?)).then_some(range)
}

fn frontmatter(source: &str) -> Option<Range<usize>> {
    let mut lines = source.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut end = first.len();
    for line in lines {
        if line.trim_end() == "---" {
            break;
        }
        end += line.len();
    }
    Some(first.len()..end)
}
