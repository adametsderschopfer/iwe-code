//! Inspect local file permissions, package paths and explicit generated-file headers.

use crate::domain::changes::FileFacts;
use std::{
    fs::OpenOptions,
    io::{ErrorKind, Read},
    path::Path,
};

pub(crate) fn inspect(root: &Path, path: &Path) -> Option<FileFacts> {
    let (file, metadata) = super::open_text_file(root, path).ok()?;
    let dependency = path
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("node_modules"));
    let mut header = Vec::new();
    file.take(4096).read_to_end(&mut header).ok()?;
    let generated = String::from_utf8_lossy(&header)
        .lines()
        .take(12)
        .map(str::trim_start)
        .take_while(|line| {
            line.is_empty()
                || ["//", "/*", "*", "#", "<!--", "--"]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
        })
        .any(|line| {
            let line = line
                .trim_start_matches(['/', '*', '#', '!', ' ', '<', '-'])
                .trim_start()
                .to_ascii_lowercase();
            line.starts_with("@generated")
                || line.starts_with("this file is generated")
                || line.starts_with("this file was generated")
                || line.starts_with("this file is auto-generated")
                || (line.starts_with("code generated") && line.contains("do not edit"))
        })
        || path.ancestors().any(|parent| {
            (parent.ends_with(".next/static")
                || parent.ends_with(".next/server")
                || parent.ends_with(".next/types")
                || parent.ends_with("_next/static"))
                && parent != path
        });
    let read_only = metadata.permissions().readonly()
        || OpenOptions::new()
            .write(true)
            .open(path)
            .is_err_and(|error| {
                matches!(
                    error.kind(),
                    ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
                )
            });
    Some(FileFacts {
        dependency,
        generated,
        read_only,
    })
}

#[cfg(test)]
mod tests;
