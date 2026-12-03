//! Open an explicit local asset through the same locations used by symbol navigation.

use crate::domain::language::{Position, asset_literal, byte_offset, css::Sheet, hover};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn supports(path: &Path) -> bool {
    asset_literal::supports(path) || hover::is_stylesheet(path)
}

pub(super) fn locations(root: &Path, source: &Path, reference: &str) -> Value {
    let uri = super::asset_paths::resolve(root, source, reference)
        .and_then(|target| url::Url::from_file_path(target).ok());
    let Some(uri) = uri else {
        return json!([]);
    };
    let start = Position {
        line: 0,
        character: 0,
    };
    json!([{"uri": uri.as_str(), "range": {"start": start, "end": start}}])
}

pub(super) fn definition(
    root: &Path,
    source: &Path,
    syntax: &Path,
    text: &str,
    position: Position,
    has_providers: bool,
) -> Option<Value> {
    if hover::is_stylesheet(syntax) {
        let offset = byte_offset(text, position)?;
        let line = text[..offset].rsplit('\n').next()?;
        let rest = text[offset..].split('\n').next()?;
        let current_line = &text[offset - line.len()..offset + rest.len()];
        asset_literal::candidate(current_line, line.len())?;
        let css = syntax
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("css"));
        let sheet = Sheet::parse(text);
        let link = sheet
            .links
            .iter()
            .find(|link| (css || !link.import) && link.bytes.contains(&offset))?;
        return Some(locations(root, source, &link.path));
    }
    let reference = asset_literal::at(syntax, text, position)?;
    let found = locations(root, source, &reference);
    // A framework can own an extensionless route or a bare package specifier.
    let path = reference.split(['?', '#']).next()?;
    if has_providers
        && found.as_array()?.is_empty()
        && (Path::new(path).extension().is_none() || !path.starts_with(['.', '/']))
    {
        return None;
    }
    Some(found)
}
