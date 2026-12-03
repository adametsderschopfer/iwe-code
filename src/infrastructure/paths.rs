//! Select one application profile for settings, packages, secrets and local IPC.

use directories::ProjectDirs;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub(crate) fn override_dir() -> Option<PathBuf> {
    std::env::var_os("QIWE_DATA_DIR")
        .or_else(|| std::env::var_os("IWE_DATA_DIR"))
        .map(PathBuf::from)
}

pub(super) fn project_dirs() -> Option<&'static ProjectDirs> {
    static DIRS: OnceLock<Option<ProjectDirs>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let current = ProjectDirs::from("", "", "qiwe")?;
        let old = ProjectDirs::from("", "", "iwe")?;
        let legacy = select_legacy(
            [current.config_dir(), current.data_local_dir()],
            [old.config_dir(), old.data_local_dir()],
        );
        Some(if legacy { old } else { current })
    })
    .as_ref()
}

pub(super) fn config_dir() -> Option<PathBuf> {
    override_dir().or_else(|| project_dirs().map(|dirs| dirs.config_dir().to_owned()))
}

pub(super) fn data_dir() -> Option<PathBuf> {
    override_dir().or_else(|| project_dirs().map(|dirs| dirs.data_local_dir().to_owned()))
}

#[cfg(target_os = "macos")]
pub(super) fn migrate_macos_profile() {
    if override_dir().is_some() {
        return;
    }
    if let Some(current) = ProjectDirs::from("", "", "qiwe")
        && let Some(old) = ProjectDirs::from("", "", "iwe")
        && current.config_dir() == current.data_local_dir()
        && old.config_dir() == old.data_local_dir()
    {
        migrate_profile(old.config_dir(), current.config_dir());
    }
}

#[cfg(target_os = "macos")]
fn migrate_profile(old: &Path, current: &Path) {
    use std::{fs, io::ErrorKind, os::unix::net::UnixStream};

    if !fs::symlink_metadata(old).is_ok_and(|entry| entry.is_dir())
        || !select_legacy([current, current], [old, old])
    {
        return;
    }
    if let Err(error) = UnixStream::connect(old.join("external.sock"))
        && matches!(
            error.kind(),
            ErrorKind::NotFound | ErrorKind::ConnectionRefused
        )
    {
        // Preserve both profiles if the destination exists or another launch creates it.
        let _ = renamore::rename_exclusive(old, current);
    }
}

#[cfg(test)]
pub(crate) fn render_dir() -> Option<std::ffi::OsString> {
    std::env::var_os("QIWE_RENDER_DIR").or_else(|| std::env::var_os("IWE_RENDER_DIR"))
}

fn select_legacy(current: [&Path; 2], old: [&Path; 2]) -> bool {
    fn populated(directory: &Path) -> bool {
        match std::fs::read_dir(directory) {
            Ok(entries) => entries.filter_map(Result::ok).any(|entry| {
                let name = entry.file_name();
                name != ".DS_Store" && name != "external.sock"
            }),
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        }
    }
    !current.into_iter().any(populated) && old.into_iter().any(populated)
}

#[cfg(test)]
mod tests;
