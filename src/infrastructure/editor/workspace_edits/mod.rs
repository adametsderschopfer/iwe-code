//! Validate a language server rename against snapshots before presenting its scope.

mod storage;
pub(crate) mod typescript;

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
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) use storage::{commit, recover, save_coordinated};

const FILE_LIMIT: usize = 256;
const BATCH_LIMIT: usize = 16 * 1024 * 1024;

pub(crate) type Buffers = BTreeMap<PathBuf, (Arc<String>, Arc<String>)>;

#[derive(Debug, Clone)]
pub(crate) struct Change {
    pub before: Range<usize>,
    pub after: Range<usize>,
}

fn apply_with_locations(text: &str, edits: &[TextEdit]) -> Result<(String, Vec<Change>), Error> {
    let mut changes = Vec::with_capacity(edits.len());
    let result = language::apply_edits_with(text, edits, |before, after| {
        changes.push(Change { before, after });
    })
    .ok_or(Error::Changed)?;
    Ok((result, changes))
}

#[derive(Debug, Clone)]
pub(crate) struct FileEdit {
    pub path: PathBuf,
    pub before: Arc<String>,
    pub saved: Arc<String>,
    pub after: Arc<String>,
    pub changes: Vec<Change>,
    pub created: bool,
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
    pub relocation: Option<Relocation>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Relocation {
    pub from: PathBuf,
    pub to: PathBuf,
}

impl Relocation {
    pub(crate) fn paths(&self, direction: Direction) -> (&Path, &Path) {
        if direction == Direction::Undo {
            (&self.to, &self.from)
        } else {
            (&self.from, &self.to)
        }
    }
}

impl Plan {
    pub(crate) fn current_path<'a>(&'a self, file: &'a FileEdit, direction: Direction) -> &'a Path {
        if direction == Direction::Undo
            && let Some(relocation) = &self.relocation
            && file.path == relocation.from
        {
            return &relocation.to;
        }
        &file.path
    }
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

pub(crate) fn read(root: &Path, path: &Path) -> Result<String, Error> {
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
    prepare_edit(root, buffers, edit, Expected::Symbol(symbol))
}

pub(crate) fn prepare_action(
    root: &Path,
    buffers: &Buffers,
    edit: &Value,
    requested: std::time::SystemTime,
) -> Result<Plan, Error> {
    prepare_edit(root, buffers, edit, Expected::UnchangedSince(requested))
}

fn check_vacant(root: &Path, path: &Path) -> Result<(), Error> {
    let parent = path.parent().ok_or(Error::Access)?;
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or(Error::Access)?;
    use crate::infrastructure::file_operations;
    file_operations::validate_name(name).map_err(|_| Error::Access)?;
    if !file_operations::checked_entry(root, parent)
        .map_err(|_| Error::Access)?
        .is_dir()
    {
        return Err(Error::Access);
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(Error::Changed),
    }
    Ok(())
}

pub(crate) fn prepare_file_move(
    root: &Path,
    buffers: &Buffers,
    edit: &Value,
    requested: std::time::SystemTime,
    from: &Path,
    to: &Path,
) -> Result<Plan, Error> {
    check_vacant(root, to)?;
    let mut plan = prepare_action(root, buffers, edit, requested)?;
    if !plan.files.iter().any(|file| file.path == from) {
        let metadata = checked(root, from)?;
        let disk = Arc::new(read(root, from)?);
        let before = match buffers.get(from) {
            Some((before, saved)) if saved == &disk || before == &disk => before.clone(),
            Some(_) => return Err(Error::Changed),
            None if metadata.modified().map_err(|_| Error::Access)? > requested => {
                return Err(Error::Changed);
            }
            None => disk.clone(),
        };
        let size: usize = plan
            .files
            .iter()
            .map(|v| v.saved.len() + v.before.len() + v.after.len())
            .sum();
        if plan.files.len() >= FILE_LIMIT || size + disk.len() + 2 * before.len() > BATCH_LIMIT {
            return Err(Error::TooLarge);
        }
        plan.files.push(FileEdit {
            path: from.to_owned(),
            saved: disk,
            after: before.clone(),
            before,
            changes: Vec::new(),
            created: false,
        });
    }
    plan.files.sort_by_key(|file| file.path != from);
    plan.relocation = Some(Relocation {
        from: from.to_owned(),
        to: to.to_owned(),
    });
    Ok(plan)
}

enum Expected<'a> {
    Symbol(&'a str),
    UnchangedSince(std::time::SystemTime),
}

fn edit_path(root: &Path, uri: &str) -> Result<PathBuf, Error> {
    let url = url::Url::parse(uri).map_err(|_| Error::Access)?;
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::Access);
    }
    let path = url.to_file_path().map_err(|()| Error::Access)?;
    Ok(if path.starts_with(root) {
        path
    } else {
        // Some servers resolve the system temporary-directory alias on macOS.
        let absolute_root = dunce::canonicalize(root).map_err(|_| Error::Access)?;
        let parent =
            dunce::canonicalize(path.parent().ok_or(Error::Access)?).map_err(|_| Error::Access)?;
        let absolute_file = parent.join(path.file_name().ok_or(Error::Access)?);
        root.join(
            absolute_file
                .strip_prefix(absolute_root)
                .map_err(|_| Error::Access)?,
        )
    })
}

fn prepare_edit(
    root: &Path,
    buffers: &Buffers,
    edit: &Value,
    expected: Expected<'_>,
) -> Result<Plan, Error> {
    let mut files = Vec::new();
    let mut paths = HashSet::new();
    let mut bytes = 0;
    let mut collect = |path: PathBuf, raw: &Value, created: bool| -> Result<(), Error> {
        if files.len() >= FILE_LIMIT {
            return Err(Error::TooLarge);
        }
        if created {
            check_vacant(root, &path)?;
            if buffers.contains_key(&path) {
                return Err(Error::Changed);
            }
            let edits: Vec<TextEdit> =
                serde_json::from_value(raw.clone()).map_err(|_| Error::Access)?;
            let (after, changes) = apply_with_locations("", &edits)?;
            bytes += after.len();
            if bytes > BATCH_LIMIT {
                return Err(Error::TooLarge);
            }
            files.push(FileEdit {
                path,
                saved: Arc::default(),
                before: Arc::default(),
                after: Arc::new(after),
                changes,
                created: true,
            });
            return Ok(());
        }
        let metadata = checked(root, &path)?;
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
            && let Expected::UnchangedSince(requested) = expected
            && metadata.modified().map_err(|_| Error::Access)? > requested
        {
            return Err(Error::Changed);
        }
        if draft.is_none()
            && let Expected::Symbol(symbol) = expected
            && edits.iter().any(|edit| {
                let start = language::byte_offset(&before, edit.range.start);
                let end = language::byte_offset(&before, edit.range.end);
                start.zip(end).and_then(|(a, b)| before.get(a..b)) != Some(symbol)
            })
        {
            return Err(Error::Changed);
        }
        let (after, changes) = apply_with_locations(&before, &edits)?;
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
            changes,
            created: false,
        });
        Ok(())
    };
    match (edit.get("changes"), edit.get("documentChanges")) {
        (Some(changes), None) => {
            for (uri, edits) in changes.as_object().ok_or(Error::Access)? {
                collect(edit_path(root, uri)?, edits, false)?;
            }
        }
        (None, Some(documents)) => {
            let mut created = BTreeMap::new();
            for item in documents.as_array().ok_or(Error::Access)? {
                if let Some(kind) = item.get("kind") {
                    if kind != "create" || matches!(expected, Expected::Symbol(_)) {
                        return Err(Error::Access);
                    }
                    let path = edit_path(root, item["uri"].as_str().ok_or(Error::Access)?)?;
                    check_vacant(root, &path)?;
                    if created.len() >= FILE_LIMIT || created.insert(path, false).is_some() {
                        return Err(Error::Changed);
                    }
                    continue;
                }
                let path = edit_path(
                    root,
                    item["textDocument"]["uri"].as_str().ok_or(Error::Access)?,
                )?;
                let fresh = created.get_mut(&path);
                let is_new = fresh.is_some();
                if let Some(edited) = fresh
                    && std::mem::replace(edited, true)
                {
                    return Err(Error::Changed);
                }
                collect(path, &item["edits"], is_new)?;
            }
            for (path, edited) in created {
                if !edited {
                    collect(path, &serde_json::json!([]), true)?;
                }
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
        relocation: None,
    })
}

#[cfg(test)]
mod tests;
