//! Serialize package registry changes across processes and release each transaction explicitly.

use std::{fs, io, path::Path};

pub(super) struct RegistryLock(fs::File);

impl RegistryLock {
    pub(super) fn acquire(root: &Path, name: &str) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let file = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(name))?;
        loop {
            match file.lock() {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            }
            return Ok(Self(file));
        }
    }
}

impl Drop for RegistryLock {
    fn drop(&mut self) {
        // A child created during the transaction may temporarily inherit a duplicate descriptor.
        let _ = self.0.unlock();
    }
}

#[cfg(test)]
mod tests;
