//! Save local snapshots without truncating the destination on write failure.

pub(crate) mod workspace_edits;

use crate::domain::editor::LIMIT;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Access,
    Changed,
    TooLarge,
    Symlink,
}

/// Resolve matching EditorConfig sections on the file loading worker.
pub(crate) fn indentation(path: &Path) -> crate::domain::editor::indentation::Indentation {
    use crate::domain::editor::indentation::Indentation;
    use ec4rs::property::{IndentSize, IndentStyle, TabWidth};
    let mut result = Indentation::for_path(path);
    let Ok(properties) = ec4rs::properties_of(path) else {
        return result;
    };
    if let Ok(style) = properties.get::<IndentStyle>() {
        result.tabs = style == IndentStyle::Tabs;
    }
    let width = match properties.get::<IndentSize>() {
        Ok(IndentSize::Value(width @ 1..=256)) => Some(width),
        _ => None,
    };
    let tab_width = match properties.get::<TabWidth>() {
        Ok(TabWidth::Value(width @ 1..=256)) => Some(width),
        _ => None,
    };
    result.tab_width = tab_width.or(width).unwrap_or(result.tab_width);
    result.width = width.or(tab_width).unwrap_or(result.width);
    result
}

pub(crate) fn save(path: &Path, expected: &str, text: &str) -> Result<(), Error> {
    if text.len() > LIMIT {
        return Err(Error::TooLarge);
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| Error::Access)?;
    if metadata.file_type().is_symlink() {
        return Err(Error::Symlink);
    }
    if !metadata.is_file() || metadata.permissions().readonly() {
        return Err(Error::Access);
    }
    let parent = path.parent().ok_or(Error::Access)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| Error::Access)?;
    temporary
        .write_all(text.as_bytes())
        .map_err(|_| Error::Access)?;
    temporary
        .as_file()
        .set_permissions(metadata.permissions())
        .map_err(|_| Error::Access)?;
    temporary.as_file().sync_all().map_err(|_| Error::Access)?;
    // Recheck after preparing the replacement. Keep the draft if another writer changed the file.
    let metadata = fs::symlink_metadata(path).map_err(|_| Error::Access)?;
    if metadata.file_type().is_symlink() {
        return Err(Error::Symlink);
    }
    let mut actual = Vec::new();
    fs::File::open(path)
        .map_err(|_| Error::Access)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut actual)
        .map_err(|_| Error::Access)?;
    if actual != expected.as_bytes() {
        return Err(Error::Changed);
    }
    temporary.persist(path).map_err(|_| Error::Access)?;
    Ok(())
}

#[cfg(test)]
mod tests;
