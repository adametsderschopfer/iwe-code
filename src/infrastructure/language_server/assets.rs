//! Open an explicit local asset through the same locations used by symbol navigation.

use crate::domain::language::{Language, Position, asset_literal, byte_offset, css::Sheet, hover};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

mod embed;

/// Resolve only syntax owned by a native language profile. Other strings stay with its server.
pub(super) async fn native(
    root: &Path,
    source: &Path,
    language: Language,
    snapshot: std::sync::Arc<String>,
    position: Position,
) -> Option<Value> {
    use asset_literal::native::Resource;
    let resource = tokio::task::spawn_blocking(move || {
        asset_literal::native::at(language, &snapshot, position)
    })
    .await
    .ok()??;
    let root = dunce::canonicalize(root).ok()?;
    let directory = dunce::canonicalize(source.parent()?).ok()?;
    if !directory.starts_with(&root) {
        return None;
    }
    let files = match resource {
        Resource::Include(path) => super::asset_paths::project_file(&root, &directory.join(path))
            .into_iter()
            .collect(),
        Resource::Embed(pattern) => embed::files(&root, &directory, &pattern).await?,
        Resource::Header(path) => vec![super::asset_paths::project_file(
            &root,
            &directory.join(path),
        )?],
    };
    Some(file_locations(files))
}

pub(super) fn supports(path: &Path) -> bool {
    asset_literal::supports(path) || hover::is_stylesheet(path)
}

pub(super) fn locations(root: &Path, source: &Path, reference: &str) -> Value {
    file_locations(
        super::asset_paths::resolve(root, source, reference)
            .into_iter()
            .collect(),
    )
}

fn file_locations(files: Vec<PathBuf>) -> Value {
    let start = Position {
        line: 0,
        character: 0,
    };
    Value::Array(
        files
            .into_iter()
            .filter_map(|file| {
                let uri = url::Url::from_file_path(file).ok()?;
                Some(json!({"uri":uri.as_str(), "range":{"start":start,"end":start}}))
            })
            .collect(),
    )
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
