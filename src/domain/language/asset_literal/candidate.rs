use super::local_file;
use std::ops::Range;

/// Suggest an underline while the modifier key is down. The syntax tree confirms its owner.
pub(crate) fn candidate(line: &str, byte: usize) -> Option<Range<usize>> {
    if byte >= line.len() || !line.is_char_boundary(byte) || !line.contains(['.', '/']) {
        return None;
    }
    let before = &line[..byte];
    let after = &line[byte..];
    for quote in ['\'', '"', '`'] {
        let Some(start) = before.rfind(quote) else {
            continue;
        };
        let tag = line[..start].trim_end_matches(|ch: char| ch.is_whitespace() || ch == '{');
        let name = tag.strip_suffix('=').and_then(attribute_name);
        let end = after.find(quote);
        let range = start + 1..byte + end.unwrap_or(after.len());
        if !range.contains(&byte) {
            continue;
        }
        let text = &line[range.clone()];
        if name.is_some_and(is_srcset) {
            return srcset(text, byte - range.start)
                .map(|item| range.start + item.start..range.start + item.end);
        }
        if end.is_none() {
            continue;
        }
        let resource = name.is_some_and(super::url_attribute)
            || tag.strip_suffix('(').is_some_and(|function| {
                function.trim_end().ends_with("URL") || function.trim_end().ends_with("url")
            });
        if quote == '`' && text.contains("${") {
            let suffix = range.start + text.rfind('}')? + 1..range.end;
            return (suffix.contains(&byte) && local_file(&line[suffix.clone()], resource))
                .then_some(suffix);
        }
        if local_file(text, resource) {
            return Some(range);
        }
    }
    let boundary = |ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '\'' | '"' | '`' | '(' | ')' | '{' | '}' | '<' | '>' | ','
            )
    };
    let start = before
        .char_indices()
        .rev()
        .find(|(_, ch)| boundary(*ch))
        .map_or(0, |(i, ch)| i + ch.len_utf8());
    let end = byte + after.find(boundary).unwrap_or(after.len());
    let segment = &line[start..end];
    let path = segment.split(['?', '#']).next()?;
    let start = path.find('=').map_or(start, |i| start + i + 1);
    let range = start..end;
    (range.contains(&byte)
        && unquoted_context(&line[..start], &line[end..])
        && local_file(&line[range.clone()], true))
    .then_some(range)
}

fn unquoted_context(prefix: &str, suffix: &str) -> bool {
    let prefix = prefix.trim_end();
    if let Some(function) = prefix.strip_suffix('(') {
        return function
            .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '_')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("url"));
    }
    if let Some(before_equals) = prefix.strip_suffix('=') {
        return attribute_name(before_equals)
            .is_some_and(|name| super::url_attribute(name) || is_srcset(name))
            && !before_equals
                .rsplit('<')
                .next()
                .is_some_and(|tag| tag.contains('>'));
    }
    // A srcset can span several lines. A width or density descriptor identifies its URL.
    let descriptor = suffix
        .trim_start()
        .split([',', '\'', '"', '`'])
        .next()
        .unwrap_or_default()
        .trim();
    (prefix.is_empty() || prefix.ends_with(','))
        && descriptor
            .strip_suffix(['x', 'w', 'h'])
            .is_some_and(|number| number.parse::<f64>().is_ok())
}

fn attribute_name(prefix: &str) -> Option<&str> {
    prefix
        .trim_end()
        .rsplit(|ch: char| ch.is_whitespace() || ch == '<')
        .next()
}

pub(super) fn is_srcset(name: &str) -> bool {
    name.eq_ignore_ascii_case("srcset") || name.eq_ignore_ascii_case("imagesrcset")
}

/// A candidate URL may contain commas. Whitespace separates the URL from its descriptors.
pub(super) fn srcset(text: &str, byte: usize) -> Option<Range<usize>> {
    let mut start = 0;
    while start < text.len() {
        start += text[start..].find(|ch: char| ch != ',' && !ch.is_ascii_whitespace())?;
        let end = start
            + text[start..]
                .find(|ch: char| ch.is_ascii_whitespace())
                .unwrap_or(text.len() - start);
        let url = text[start..end].trim_end_matches(',');
        let range = start..start + url.len();
        if range.contains(&byte) {
            return local_file(url, true).then_some(range);
        }
        start = if range.end < end {
            end
        } else {
            end + text[end..].find(',')? + 1
        };
    }
    None
}
