//! Stage replacements, serialize QIWE writers, and recover interrupted multi-file renames.

use super::{BATCH_LIMIT, Direction, Error, FILE_LIMIT, Plan, checked, read};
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
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    original: String,
    replacement: String,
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

fn stage(root: &Path, path: &Path, temporary: PathBuf, text: &str) -> Result<NamedTempFile, Error> {
    let metadata = checked(root, path)?;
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
    file.as_file()
        .set_permissions(metadata.permissions())
        .map_err(|_| Error::Access)?;
    file.as_file().sync_all().map_err(|_| Error::Access)?;
    Ok(file)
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
    if journal.version != 1 || journal.files.is_empty() || journal.files.len() > FILE_LIMIT {
        return Err(Error::Access);
    }
    Ok(Some(journal))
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
    for (index, entry) in journal.files.iter().enumerate() {
        let actual = read(&journal.root, &entry.path)?;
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
    discard_staging(&journal)?;
    let mut restore = Vec::new();
    for (index, entry) in changed {
        let backup = stage(
            &journal.root,
            &entry.path,
            staging_path(&entry.path, &journal.id, index, "restore")?,
            &entry.original,
        )?;
        restore.push((entry, backup));
    }
    for (entry, backup) in restore {
        if read(&journal.root, &entry.path)? != entry.replacement {
            return Err(Error::Changed);
        }
        backup.persist(&entry.path).map_err(|_| Error::Access)?;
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
    for file in &plan.files {
        if read(&plan.root, &file.path)? != **file.disk(direction) {
            return Err(Error::Changed);
        }
    }
    let journal = Journal {
        version: 1,
        id: format!("{:032x}", u128::from_be_bytes(nonce)),
        root: plan.root.clone(),
        files: plan
            .files
            .iter()
            .map(|file| Entry {
                path: file.path.clone(),
                original: file.disk(direction).as_ref().clone(),
                replacement: file.target(direction).as_ref().clone(),
            })
            .collect(),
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
    let result = (|| {
        let mut files = Vec::new();
        for (index, file) in plan.files.iter().enumerate() {
            files.push((
                file,
                stage(
                    &plan.root,
                    &file.path,
                    staging_path(&file.path, &journal.id, index, "draft")?,
                    file.target(direction),
                )?,
                stage(
                    &plan.root,
                    &file.path,
                    staging_path(&file.path, &journal.id, index, "backup")?,
                    file.disk(direction),
                )?,
            ));
        }
        for (index, (file, staged, backup)) in files.into_iter().enumerate() {
            before_write(index)?;
            if read(&plan.root, &file.path)? != **file.disk(direction) {
                return Err(Error::Changed);
            }
            staged.persist(&file.path).map_err(|_| Error::Access)?;
            applied.push((file, backup));
            sync_directory(file.path.parent().ok_or(Error::Access)?)?;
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
        for (file, _) in &applied {
            if read(&plan.root, &file.path)? != **file.target(direction) {
                return Err(Error::Changed);
            }
        }
        for (file, backup) in applied.into_iter().rev() {
            if read(&plan.root, &file.path)? != **file.target(direction) {
                return Err(Error::Changed);
            }
            backup.persist(&file.path).map_err(|_| Error::Access)?;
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
