//! Fetch versioned package metadata and preserve the last validated catalog.

mod installed;
use crate::{
    domain::{
        modules::Manifest,
        store::{Catalog, Kind, Package},
    },
    infrastructure::{modules::package, workspace},
};
#[cfg(test)]
pub(super) use installed::import_theme_at;
pub(crate) use installed::{
    Change, Registry, enabled_themes, import_theme, install_data, language_packs, modify, plan,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const CATALOG_URL: &str = "https://qiwe-code.github.io/qiwe-code-store/catalog.json";
const CATALOG_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Network,
    Invalid,
    Incompatible,
    Integrity,
    Storage,
    Dependency,
    Conflict,
    Theme(super::themes::Error),
}

#[derive(Debug, Clone)]
pub(crate) struct Snapshot {
    pub catalog: Option<Catalog>,
    pub registry: Registry,
    pub refresh_error: Option<Error>,
}

#[derive(Debug, Clone)]
pub(crate) struct Download {
    pub path: Arc<tempfile::TempPath>,
    pub manifest: Option<Manifest>,
}

fn root() -> io::Result<PathBuf> {
    workspace::config_path()
        .map_err(|_| io::Error::other("missing configuration directory"))?
        .parent()
        .map(|p| p.join("store"))
        .ok_or(io::ErrorKind::NotFound.into())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let dir = path.parent().ok_or(Error::Storage)?;
    fs::create_dir_all(dir).map_err(|_| Error::Storage)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::Storage)?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| Error::Storage)?;
    temp.persist(path).map_err(|_| Error::Storage)?;
    Ok(())
}

fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn client() -> Result<reqwest::Client, Error> {
    reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("QIWE-Code/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| Error::Network)
}

async fn response(
    client: &reqwest::Client,
    url: &str,
    limit: u64,
) -> Result<reqwest::Response, Error> {
    let response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| Error::Network)?;
    if response.content_length().is_some_and(|l| l > limit) {
        return Err(Error::Invalid);
    }
    Ok(response)
}

pub(crate) async fn snapshot(refresh: bool) -> Result<Snapshot, Error> {
    let dir = root().map_err(|_| Error::Storage)?;
    snapshot_at(
        dir,
        if refresh {
            Some((client()?, CATALOG_URL))
        } else {
            None
        },
    )
    .await
}

async fn snapshot_at(
    dir: PathBuf,
    remote: Option<(reqwest::Client, &str)>,
) -> Result<Snapshot, Error> {
    let path = dir.join("catalog.json");
    let cache_path = path.clone();
    let (registry, cached) = tokio::task::spawn_blocking(move || {
        let registry = Registry::load(&dir).map_err(|_| Error::Storage)?;
        let cached = read(&cache_path, CATALOG_LIMIT)
            .ok()
            .and_then(|bytes| Catalog::parse(&bytes));
        Ok((registry, cached))
    })
    .await
    .map_err(|_| Error::Storage)??;
    let mut state = Snapshot {
        catalog: cached,
        registry,
        refresh_error: None,
    };
    if let Some((client, url)) = remote {
        match refresh_catalog(path, &client, url).await {
            Ok(catalog) => state.catalog = Some(catalog),
            Err(e) => state.refresh_error = Some(e),
        }
    }
    Ok(state)
}

async fn refresh_catalog(
    path: PathBuf,
    client: &reqwest::Client,
    url: &str,
) -> Result<Catalog, Error> {
    let mut response = response(client, url, CATALOG_LIMIT as u64).await?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Network)? {
        if bytes.len() + chunk.len() > CATALOG_LIMIT {
            return Err(Error::Invalid);
        }
        bytes.extend_from_slice(&chunk);
    }
    let catalog = Catalog::parse(&bytes).ok_or(Error::Invalid)?;
    tokio::task::spawn_blocking(move || atomic_write(&path, &bytes))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(catalog)
}

pub(crate) async fn download(item: Package) -> Result<Download, Error> {
    if !item.valid() || !item.compatible() {
        return Err(Error::Incompatible);
    }
    let limit = match item.kind {
        Kind::Theme => 256 * 1024,
        _ => package::MAX_PACKAGE,
    };
    let response = response(&client()?, &item.url, limit).await?;
    downloaded(item, response, limit).await
}

async fn downloaded(
    item: Package,
    mut response: reqwest::Response,
    limit: u64,
) -> Result<Download, Error> {
    let temp = tempfile::NamedTempFile::new().map_err(|_| Error::Storage)?;
    let (handle, path) = temp.into_parts();
    let mut file = tokio::fs::File::from_std(handle);
    let mut hash = Sha256::new();
    let mut length = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Network)? {
        length = length
            .checked_add(chunk.len() as u64)
            .filter(|l| *l <= limit)
            .ok_or(Error::Invalid)?;
        hash.update(&chunk);
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|_| Error::Storage)?;
    }
    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|_| Error::Storage)?;
    drop(file);
    if format!("{:x}", hash.finalize()) != item.sha256 {
        return Err(Error::Integrity);
    }
    tokio::task::spawn_blocking(move || {
        let manifest = if item.kind == Kind::Module {
            let m = package::manifest_with(&path, Some(package::PACKAGE_KEYS))
                .map_err(|_| Error::Integrity)?;
            if m.id != item.id || m.version != item.version {
                return Err(Error::Invalid);
            }
            Some(m)
        } else {
            None
        };
        Ok(Download {
            path: Arc::new(path),
            manifest,
        })
    })
    .await
    .map_err(|_| Error::Storage)?
}

#[cfg(test)]
mod tests;
