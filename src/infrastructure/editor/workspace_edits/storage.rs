//! Stage replacements, serialize QIWE writers, and recover interrupted multi-file renames.

use super::{
    BATCH_LIMIT, Direction, Error, FILE_LIMIT, Plan, Relocation, check_vacant, checked, read,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::{NamedTempFile, TempPath};

#[derive(Serialize, Deserialize)]
struct Journal {
    version: u8,
    id: String,
    root: PathBuf,
    files: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relocation: Option<Relocation>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    original: Option<String>,
    replacement: Option<String>,
}

#[cfg(test)]
use super::tests::directory;

#[cfg(not(test))]
fn directory() -> Result<PathBuf, Error> {
    crate::infrastructure::paths::data_dir()
        .map(|p| p.join("workspace-edits"))
        .ok_or(Error::Access)
}

fn lock(directory: &Path) -> Result<fs::File, Error> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .recursive(true)
        .create(directory)
        .map_err(|_| Error::Access)?;
    if !fs::symlink_metadata(directory).is_ok_and(|m| m.is_dir()) {
        return Err(Error::Access);
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .read(true)
        .create(true)
        .truncate(false)
        .open(directory.join("writer.lock"))
        .map_err(|_| Error::Access)?;
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => return Err(Error::Access),
        }
    }
}

fn sync_directory(path: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    fs::File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| Error::Access)?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn staging_path(path: &Path, id: &str, index: usize, role: &str) -> Result<PathBuf, Error> {
    if id.len() != 32 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Access);
    }
    Ok(path
        .parent()
        .ok_or(Error::Access)?
        .join(format!(".qiwe-rename-{id}-{index}-{role}")))
}

fn contents(root: &Path, path: &Path) -> Result<Option<String>, Error> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            check_vacant(root, path)?;
            Ok(None)
        }
        Ok(_) => read(root, path).map(Some),
        Err(_) => Err(Error::Access),
    }
}

fn stage(
    root: &Path,
    path: &Path,
    temporary: PathBuf,
    text: Option<&str>,
) -> Result<Option<NamedTempFile>, Error> {
    let Some(text) = text else {
        return Ok(None);
    };
    let permissions = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            check_vacant(root, path)?;
            None
        }
        Ok(_) => Some(checked(root, path)?.permissions()),
        Err(_) => return Err(Error::Access),
    };
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let handle = options.open(&temporary).map_err(|_| Error::Access)?;
    let mut file = NamedTempFile::from_parts(
        handle,
        TempPath::try_from_path(temporary).map_err(|_| Error::Access)?,
    );
    file.write_all(text.as_bytes()).map_err(|_| Error::Access)?;
    if let Some(permissions) = permissions {
        file.as_file()
            .set_permissions(permissions)
            .map_err(|_| Error::Access)?;
    }
    file.as_file().sync_all().map_err(|_| Error::Access)?;
    Ok(Some(file))
}

fn install(path: &Path, staged: Option<NamedTempFile>, vacant: bool) -> Result<(), Error> {
    match staged {
        Some(file) if vacant => {
            file.persist_noclobber(path).map_err(|_| Error::Changed)?;
        }
        Some(file) => {
            file.persist(path).map_err(|_| Error::Access)?;
        }
        None => fs::remove_file(path).map_err(|_| Error::Access)?,
    }
    Ok(())
}

fn clear(directory: &Path, name: &str) -> Result<(), Error> {
    fs::remove_file(directory.join(name)).map_err(|_| Error::Access)?;
    sync_directory(directory)
}

fn discard_staging(journal: &Journal) -> Result<(), Error> {
    for (index, entry) in journal.files.iter().enumerate() {
        for (role, expected) in [
            ("draft", &entry.replacement),
            ("backup", &entry.original),
            ("restore", &entry.original),
        ] {
            let Some(expected) = expected else {
                continue;
            };
            let temporary = staging_path(&entry.path, &journal.id, index, role)?;
            match fs::symlink_metadata(&temporary) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Ok(metadata) if metadata.is_file() && metadata.len() <= expected.len() as u64 => {}
                _ => return Err(Error::Changed),
            }
            let parent = entry.path.parent().ok_or(Error::Access)?;
            crate::infrastructure::file_operations::checked_entry(&journal.root, parent)
                .map_err(|_| Error::Access)?;
            // A truncated prefix can remain after an interruption during staging.
            if !expected
                .as_bytes()
                .starts_with(&fs::read(&temporary).map_err(|_| Error::Access)?)
            {
                return Err(Error::Changed);
            }
            fs::remove_file(temporary).map_err(|_| Error::Access)?;
        }
    }
    Ok(())
}

fn load(directory: &Path, name: &str) -> Result<Option<Journal>, Error> {
    let path = directory.join(name);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Error::Access),
    };
    if !metadata.is_file() || metadata.len() > (BATCH_LIMIT * 8) as u64 {
        return Err(Error::TooLarge);
    }
    let file = fs::File::open(path).map_err(|_| Error::Access)?;
    let journal: Journal = serde_json::from_reader(file).map_err(|_| Error::Access)?;
    if !matches!(journal.version, 1 | 2)
        || journal.files.is_empty()
        || journal.files.len() > FILE_LIMIT
        || journal
            .files
            .iter()
            .any(|entry| entry.original.is_none() && entry.replacement.is_none())
    {
        return Err(Error::Access);
    }
    Ok(Some(journal))
}

fn move_file(root: &Path, from: &Path, to: &Path) -> Result<(), Error> {
    use crate::infrastructure::file_operations::{self, Operation, Request};
    checked(root, from)?;
    let request = Request {
        operation: Operation::Move,
        source: Some(from.to_owned()),
        destination: Some(to.to_owned()),
    };
    file_operations::run(root, &[], &request).map_err(|error| match error {
        file_operations::Error::Conflict | file_operations::Error::Missing => Error::Changed,
        _ => Error::Access,
    })
}

fn sync_move(from: &Path, to: &Path) -> Result<(), Error> {
    let old_parent = from.parent().ok_or(Error::Access)?;
    let new_parent = to.parent().ok_or(Error::Access)?;
    sync_directory(old_parent)?;
    if old_parent != new_parent {
        sync_directory(new_parent)?;
    }
    Ok(())
}

pub(super) fn recover_locked(directory: &Path) -> Result<(), Error> {
    if let Some(journal) = load(directory, "committed.json")? {
        discard_staging(&journal)?;
        clear(directory, "committed.json")?;
    }
    let Some(journal) = load(directory, "pending.json")? else {
        return Ok(());
    };
    let mut paths = std::collections::BTreeSet::new();
    let mut changed = Vec::new();
    let mut moved = None;
    for (index, entry) in journal.files.iter().enumerate() {
        let mut path = &entry.path;
        if let Some(relocation) = &journal.relocation
            && entry.path == relocation.from
        {
            match (
                fs::symlink_metadata(&relocation.from),
                fs::symlink_metadata(&relocation.to),
            ) {
                (Ok(_), Err(e)) if e.kind() == io::ErrorKind::NotFound => {}
                (Err(e), Ok(_)) if e.kind() == io::ErrorKind::NotFound => {
                    path = &relocation.to;
                    moved = Some(relocation);
                }
                _ => return Err(Error::Changed),
            }
        }
        let actual = contents(&journal.root, path)?;
        if path != &entry.path && actual != entry.replacement {
            return Err(Error::Changed);
        }
        if !paths.insert(&entry.path) {
            return Err(Error::Access);
        }
        if actual == entry.original {
            continue;
        }
        if actual != entry.replacement {
            return Err(Error::Changed);
        }
        changed.push((index, entry));
    }
    if let Some(relocation) = moved {
        move_file(&journal.root, &relocation.to, &relocation.from)?;
        sync_move(&relocation.to, &relocation.from)?;
    }
    discard_staging(&journal)?;
    let mut restore = Vec::new();
    for (index, entry) in changed {
        let backup = stage(
            &journal.root,
            &entry.path,
            staging_path(&entry.path, &journal.id, index, "restore")?,
            entry.original.as_deref(),
        )?;
        restore.push((entry, backup));
    }
    for (entry, backup) in restore {
        if contents(&journal.root, &entry.path)? != entry.replacement {
            return Err(Error::Changed);
        }
        install(&entry.path, backup, entry.replacement.is_none())?;
        sync_directory(entry.path.parent().ok_or(Error::Access)?)?;
    }
    clear(directory, "pending.json")
}

pub(crate) fn recover() -> Result<(), Error> {
    let directory = directory()?;
    if !directory
        .join("pending.json")
        .try_exists()
        .map_err(|_| Error::Access)?
        && !directory
            .join("committed.json")
            .try_exists()
            .map_err(|_| Error::Access)?
    {
        return Ok(());
    }
    let _lock = lock(&directory)?;
    recover_locked(&directory)
}

pub(crate) fn save_coordinated(path: &Path, expected: &str, text: &str) -> Result<(), Error> {
    let directory = directory()?;
    let _lock = lock(&directory)?;
    recover_locked(&directory)?;
    super::super::save(path, expected, text)
}

pub(crate) fn commit(plan: &Plan, direction: Direction) -> Result<(), Error> {
    commit_at(&directory()?, plan, direction, |_| Ok(()))
}

pub(super) fn commit_at(
    directory: &Path,
    plan: &Plan,
    direction: Direction,
    before_write: impl Fn(usize) -> Result<(), Error>,
) -> Result<(), Error> {
    let _lock = lock(directory)?;
    recover_locked(directory)?;
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| Error::Access)?;
    let relocation = plan.relocation.as_ref().map(|r| {
        let (from, to) = r.paths(direction);
        Relocation {
            from: from.to_owned(),
            to: to.to_owned(),
        }
    });
    if let Some(r) = &relocation {
        match fs::symlink_metadata(&r.to) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(Error::Changed),
        }
        if !plan
            .files
            .iter()
            .any(|file| plan.current_path(file, direction) == r.from)
        {
            return Err(Error::Changed);
        }
    }
    let mut entries = Vec::new();
    for file in &plan.files {
        let path = plan.current_path(file, direction);
        let original = (!file.created || direction == Direction::Undo)
            .then(|| file.disk(direction).as_ref().clone());
        let replacement = (!file.created || direction != Direction::Undo)
            .then(|| file.target(direction).as_ref().clone());
        if contents(&plan.root, path)? != original {
            return Err(Error::Changed);
        }
        entries.push(Entry {
            path: path.to_owned(),
            original,
            replacement,
        });
    }
    let journal = Journal {
        version: if plan.files.iter().any(|file| file.created) {
            2
        } else {
            1
        },
        id: format!("{:032x}", u128::from_be_bytes(nonce)),
        root: plan.root.clone(),
        files: entries,
        relocation,
    };
    let persist = || -> Result<(), Error> {
        let mut temp = NamedTempFile::new_in(directory).map_err(|_| Error::Access)?;
        serde_json::to_writer(&mut temp, &journal).map_err(|_| Error::Access)?;
        temp.as_file().sync_all().map_err(|_| Error::Access)?;
        temp.persist_noclobber(directory.join("pending.json"))
            .map_err(|_| Error::Access)?;
        sync_directory(directory)
    };
    persist()?;
    let mut applied = Vec::new();
    let mut moved = false;
    let result = (|| {
        let mut files = Vec::new();
        for (index, file) in journal.files.iter().enumerate() {
            files.push((
                file,
                stage(
                    &plan.root,
                    &file.path,
                    staging_path(&file.path, &journal.id, index, "draft")?,
                    file.replacement.as_deref(),
                )?,
                stage(
                    &plan.root,
                    &file.path,
                    staging_path(&file.path, &journal.id, index, "backup")?,
                    file.original.as_deref(),
                )?,
            ));
        }
        for (index, (file, staged, backup)) in files.into_iter().enumerate() {
            before_write(index)?;
            if contents(&plan.root, &file.path)? != file.original {
                return Err(Error::Changed);
            }
            install(&file.path, staged, file.original.is_none())?;
            applied.push((file, backup));
            sync_directory(file.path.parent().ok_or(Error::Access)?)?;
        }
        if let Some(r) = &journal.relocation {
            move_file(&plan.root, &r.from, &r.to)?;
            moved = true;
            sync_move(&r.from, &r.to)?;
        }
        fs::rename(
            directory.join("pending.json"),
            directory.join("committed.json"),
        )
        .map_err(|_| Error::Access)?;
        if let Err(error) = sync_directory(directory) {
            fs::rename(
                directory.join("committed.json"),
                directory.join("pending.json"),
            )
            .map_err(|_| Error::Access)?;
            return Err(error);
        }
        Ok(())
    })();
    if let Err(failure) = result {
        if moved && let Some(r) = &journal.relocation {
            let entry = journal
                .files
                .iter()
                .find(|e| e.path == r.from)
                .ok_or(Error::Changed)?;
            if contents(&journal.root, &r.to)? != entry.replacement {
                return Err(Error::Changed);
            }
            move_file(&plan.root, &r.to, &r.from)?;
            sync_move(&r.to, &r.from)?;
        }
        for (file, _) in &applied {
            if contents(&plan.root, &file.path)? != file.replacement {
                return Err(Error::Changed);
            }
        }
        for (file, backup) in applied.into_iter().rev() {
            if contents(&plan.root, &file.path)? != file.replacement {
                return Err(Error::Changed);
            }
            install(&file.path, backup, file.replacement.is_none())?;
            sync_directory(file.path.parent().ok_or(Error::Access)?)?;
        }
        clear(directory, "pending.json")?;
        return Err(failure);
    }
    drop(applied);
    // The committed marker survives a crash between publication and temporary-file cleanup.
    if discard_staging(&journal).is_ok() {
        let _ = clear(directory, "committed.json");
    }
    Ok(())
}
