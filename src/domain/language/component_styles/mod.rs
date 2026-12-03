//! Preserve host coordinates for a preprocessor inside a component style element.

use super::{Language, Position, Range, byte_offset, embedded::Block};

pub(crate) fn at(text: &str, cursor: Position) -> Option<Block> {
    let offset = byte_offset(text, cursor)?;
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_html::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(text, None)?;
    let raw = tree
        .root_node()
        .named_descendant_for_byte_range(offset, offset)?;
    if raw.kind() != "raw_text" || raw.parent()?.kind() != "style_element" {
        return None;
    }
    let tag = raw.parent()?.named_child(0)?;
    let attribute = tag.named_children(&mut tag.walk()).find(|node| {
        node.kind() == "attribute"
            && node
                .named_child(0)
                .is_some_and(|n| &text[n.byte_range()] == "lang")
    })?;
    let lang = attribute.named_child(1)?;
    let lang = lang.named_child(0).unwrap_or(lang);
    let extension = match &text[lang.byte_range()] {
        "scss" => "scss",
        "sass" => "sass",
        "less" => "less",
        "styl" | "stylus" => "styl",
        _ => return None,
    };
    let prefix = &text[..raw.start_byte()];
    let start = Position {
        line: raw.start_position().row as u32,
        character: prefix.rsplit('\n').next()?.encode_utf16().count() as u32,
    };
    let end = Position {
        line: raw.end_position().row as u32,
        character: text[..raw.end_byte()]
            .rsplit('\n')
            .next()?
            .encode_utf16()
            .count() as u32,
    };
    let mut projected = String::with_capacity(raw.end_byte());
    for ch in prefix.chars() {
        if matches!(ch, '\r' | '\n') {
            projected.push(ch);
        } else {
            projected.extend(std::iter::repeat_n(' ', ch.len_utf16()));
        }
    }
    projected.push_str(&text[raw.byte_range()]);
    Some(Block {
        language: Language::Css,
        extension,
        start: raw.start_position().row,
        end: raw.end_position().row + 1,
        editable: Some(vec![Range { start, end }]),
        text: projected,
    })
}

#[cfg(test)]
mod tests;
