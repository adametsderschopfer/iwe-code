//! Run a signed package's project reader from the nearest matching local manifest.

pub(crate) mod management;

use super::routing::Installed;
use crate::{
    domain::{Failure, language::dependencies::Graph},
    infrastructure::process,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reader {
    directory: PathBuf,
    executable: PathBuf,
    adapter: String,
    features: String,
    server_package: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub(crate) struct Model {
    pub reader: Reader,
    pub graph: Arc<Graph>,
}

pub(crate) async fn read(
    root: &Path,
    file: &Path,
    packs: &[Installed],
    cached: Option<Model>,
    configured: &std::collections::BTreeMap<String, String>,
    features: &[String],
) -> Result<Option<Model>, Failure> {
    let start = if file == root {
        root
    } else {
        file.parent()
            .filter(|p| p.starts_with(root))
            .unwrap_or(root)
    };
    let routes: Vec<_> = packs
        .iter()
        .filter(|pack| pack.enabled)
        .flat_map(|pack| {
            pack.profile.routes.iter().filter_map(move |route| {
                let (names, adapter) = route.project_model()?;
                let preferred = file
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| route.languages.contains_key(ext))
                    || file
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| names.contains(&n));
                Some((preferred, names, adapter, pack, &route.server))
            })
        })
        .collect();
    let mut selected = None;
    'search: for preferred in [true, false] {
        for directory in start.ancestors().take_while(|p| p.starts_with(root)) {
            for (_, names, adapter, pack, server) in routes.iter().filter(|r| r.0 == preferred) {
                for name in names {
                    if tokio::fs::metadata(directory.join(name))
                        .await
                        .is_ok_and(|m| m.is_file())
                    {
                        let server_package = if let (Some(name), Some(package)) =
                            (server.program.clone(), server.npm_package.clone())
                        {
                            let custom = configured
                                .get(&pack.profile.id)
                                .or_else(|| configured.get(&name))
                                .cloned();
                            tokio::task::spawn_blocking(move || {
                                let dirs =
                                    super::discovery::managed_directories().unwrap_or_default();
                                let binary = super::discovery::discover(
                                    &name,
                                    &[],
                                    Some(&package),
                                    &dirs,
                                    custom.as_deref(),
                                )?;
                                binary.npm_metadata(&package).map(|(path, _)| path)
                            })
                            .await
                            .ok()
                            .flatten()
                        } else {
                            None
                        };
                        selected = Some(Reader {
                            directory: directory.to_owned(),
                            executable: pack.executable.clone(),
                            adapter: (*adapter).to_owned(),
                            features: if *adapter == "cargo" {
                                features.join(",")
                            } else {
                                String::new()
                            },
                            server_package,
                        });
                        break 'search;
                    }
                }
            }
        }
    }
    let Some(reader) = selected else {
        return Ok(None);
    };
    if let Some(cached) = cached
        && cached.reader == reader
    {
        return Ok(Some(cached));
    }
    if !reader.executable.is_absolute() {
        return Err(Failure::MissingTool);
    }
    let tool = reader
        .server_package
        .as_deref()
        .and_then(Path::to_str)
        .unwrap_or("");
    let cache = source_cache();
    let mut args = vec!["--project-model", reader.adapter.as_str()];
    if !reader.features.is_empty() {
        args.push(&reader.features);
    }
    let bytes = process::run_with_output_limit(
        reader.executable.to_str().ok_or(Failure::Read)?,
        &args,
        Some(&reader.directory),
        Duration::from_secs(30),
        &[
            ("QIWE_LANGUAGE_SERVER_PACKAGE", tool),
            (
                "QIWE_LANGUAGE_SOURCE_CACHE",
                cache.as_deref().and_then(Path::to_str).unwrap_or(""),
            ),
            ("QIWE_LANGUAGE_PROJECT_ROOT", root.to_str().unwrap_or("")),
        ],
        64 * 1024 * 1024,
    )
    .await?;
    Graph::read(&bytes)
        .map(|graph| Model {
            reader,
            graph: Arc::new(graph),
        })
        .map(Some)
        .ok_or(Failure::Read)
}

fn source_cache() -> Option<PathBuf> {
    crate::infrastructure::paths::data_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("cache/package-sources"))
}
pub(crate) async fn archive_source(
    reader: Reader,
    archive: crate::domain::language::dependencies::Archive,
) -> Result<PathBuf, Failure> {
    let cache = source_cache().ok_or(Failure::Storage)?;
    let payload = serde_json::to_string(&archive).map_err(|_| Failure::Read)?;
    let bytes = process::run_with_output_limit(
        reader.executable.to_str().ok_or(Failure::MissingTool)?,
        &["--dependency-source", &payload],
        Some(&reader.directory),
        Duration::from_secs(60),
        &[(
            "QIWE_LANGUAGE_SOURCE_CACHE",
            cache.to_str().ok_or(Failure::Storage)?,
        )],
        64 * 1024,
    )
    .await?;
    let source: PathBuf = serde_json::from_slice(&bytes).map_err(|_| Failure::Read)?;
    let path = tokio::fs::canonicalize(source)
        .await
        .map_err(|_| Failure::Read)?;
    let directory = tokio::fs::canonicalize(cache.join(&archive.checksum))
        .await
        .map_err(|_| Failure::Read)?;
    if !path.starts_with(directory)
        || !tokio::fs::metadata(&path)
            .await
            .is_ok_and(|m| m.is_file() && m.permissions().readonly())
    {
        return Err(Failure::Read);
    }
    Ok(dunce::simplified(&path).to_owned())
}
