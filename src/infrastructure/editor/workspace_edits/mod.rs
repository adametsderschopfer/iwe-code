//! Validate a language server rename against snapshots before presenting its scope.

mod storage;

use super::Error;
use crate::domain::{
    editor::LIMIT,
    language::{self, TextEdit},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) use storage::{commit, recover, save_coordinated};

const FILE_LIMIT: usize = 256;
const BATCH_LIMIT: usize = 16 * 1024 * 1024;

pub(crate) type Buffers = BTreeMap<PathBuf, (Arc<String>, Arc<String>)>;

#[derive(Debug, Clone)]
pub(crate) struct FileEdit {
    pub path: PathBuf,
    pub before: Arc<String>,
    pub saved: Arc<String>,
    pub after: Arc<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Apply,
    Undo,
    Redo,
}

impl FileEdit {
    pub(crate) fn source(&self, direction: Direction) -> &Arc<String> {
        if direction == Direction::Undo {
            &self.after
        } else {
            &self.before
        }
    }
    pub(crate) fn target(&self, direction: Direction) -> &Arc<String> {
        if direction == Direction::Undo {
            &self.before
        } else {
            &self.after
        }
    }
    pub(crate) fn disk(&self, direction: Direction) -> &Arc<String> {
        if direction == Direction::Apply {
            &self.saved
        } else {
            self.source(direction)
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub root: PathBuf,
    pub files: Vec<FileEdit>,
}

fn checked(root: &Path, path: &Path) -> Result<fs::Metadata, Error> {
    let metadata = crate::infrastructure::file_operations::checked_entry(root, path)
        .map_err(|_| Error::Access)?;
    if !metadata.is_file() || metadata.permissions().readonly() {
        return Err(Error::Access);
    }
    if metadata.len() > LIMIT as u64 {
        return Err(Error::TooLarge);
    }
    Ok(metadata)
}

fn read(root: &Path, path: &Path) -> Result<String, Error> {
    checked(root, path)?;
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|_| Error::Access)?
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|_| Error::Access)?;
    if text.len() > LIMIT {
        return Err(Error::TooLarge);
    }
    if text.contains('\0') {
        return Err(Error::Access);
    }
    Ok(text)
}

pub(crate) fn prepare(
    root: &Path,
    buffers: &Buffers,
    edit: &Value,
    symbol: &str,
) -> Result<Plan, Error> {
    let mut files = Vec::new();
    let mut paths = HashSet::new();
    let mut bytes = 0;
    let mut collect = |uri: &str, raw: &Value| -> Result<(), Error> {
        if files.len() >= FILE_LIMIT {
            return Err(Error::TooLarge);
        }
        let url = url::Url::parse(uri).map_err(|_| Error::Access)?;
        if url.query().is_some() || url.fragment().is_some() {
            return Err(Error::Access);
        }
        let path = url.to_file_path().map_err(|()| Error::Access)?;
        let path = if path.starts_with(root) {
            path
        } else {
            // Some servers resolve the system temporary-directory alias on macOS.
            let absolute_root = dunce::canonicalize(root).map_err(|_| Error::Access)?;
            let absolute_file = dunce::canonicalize(path).map_err(|_| Error::Access)?;
            root.join(
                absolute_file
                    .strip_prefix(absolute_root)
                    .map_err(|_| Error::Access)?,
            )
        };
        checked(root, &path)?;
        let identity = same_file::Handle::from_path(&path).map_err(|_| Error::Access)?;
        if !paths.insert(identity) {
            return Err(Error::Changed);
        }
        let disk = Arc::new(read(root, &path)?);
        let draft = buffers.get(&path);
        let before = match draft {
            Some((before, saved)) if saved == &disk || before == &disk => before.clone(),
            Some(_) => return Err(Error::Changed),
            None => disk.clone(),
        };
        let edits: Vec<TextEdit> =
            serde_json::from_value(raw.clone()).map_err(|_| Error::Access)?;
        if edits.is_empty() {
            return Err(Error::Changed);
        }
        // Closed documents have no LSP version. Confirm the original spelling before using ranges.
        if draft.is_none()
            && edits.iter().any(|edit| {
                let start = language::byte_offset(&before, edit.range.start);
                let end = language::byte_offset(&before, edit.range.end);
                start.zip(end).and_then(|(a, b)| before.get(a..b)) != Some(symbol)
            })
        {
            return Err(Error::Changed);
        }
        let after = language::apply_edits(&before, &edits).ok_or(Error::Changed)?;
        if after == *before {
            return Err(Error::Changed);
        }
        bytes += disk.len() + before.len() + after.len();
        if bytes > BATCH_LIMIT {
            return Err(Error::TooLarge);
        }
        files.push(FileEdit {
            path,
            saved: disk,
            before,
            after: Arc::new(after),
            count: edits.len(),
        });
        Ok(())
    };
    match (edit.get("changes"), edit.get("documentChanges")) {
        (Some(changes), None) => {
            for (uri, edits) in changes.as_object().ok_or(Error::Access)? {
                collect(uri, edits)?;
            }
        }
        (None, Some(documents)) => {
            for item in documents.as_array().ok_or(Error::Access)? {
                if item.get("kind").is_some() {
                    return Err(Error::Access);
                }
                collect(
                    item["textDocument"]["uri"].as_str().ok_or(Error::Access)?,
                    &item["edits"],
                )?;
            }
        }
        _ => return Err(Error::Access),
    }
    if files.is_empty() {
        return Err(Error::Changed);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Plan {
        root: root.to_owned(),
        files,
    })
}

#[cfg(test)]
mod tests;
