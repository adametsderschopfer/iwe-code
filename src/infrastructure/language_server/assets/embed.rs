//! Ask the project's Go toolchain which files belong to one embed directive.

use crate::infrastructure::process;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) async fn files(root: &Path, directory: &Path, pattern: &str) -> Option<Vec<PathBuf>> {
    // The overlay exists only for this command. Go applies its own glob and module rules.
    let temp = tempfile::tempdir().ok()?;
    let staged = temp.path().join("source.go");
    let overlay = temp.path().join("overlay.json");
    let logical = directory.join("qiwe_embed_preview.go");
    let map = json!({"Replace":{(logical.to_str()?):staged.to_str()?}});
    let source =
        format!("package preview\nimport \"embed\"\n//go:embed {pattern}\nvar files embed.FS\n");
    tokio::fs::write(&staged, source).await.ok()?;
    tokio::fs::write(&overlay, serde_json::to_vec(&map).ok()?)
        .await
        .ok()?;
    let overlay_arg = format!("-overlay={}", overlay.to_str()?);
    let result = process::run_with_env(
        "go",
        &[
            "list",
            &overlay_arg,
            "-json=EmbedFiles",
            "./qiwe_embed_preview.go",
        ],
        Some(directory),
        Duration::from_secs(4),
        &[("GOPROXY", "off"), ("GOFLAGS", "")],
    )
    .await
    .ok()?;
    #[derive(serde::Deserialize)]
    struct Package {
        #[serde(rename = "EmbedFiles", default)]
        files: Vec<PathBuf>,
    }
    let package: Package = serde_json::from_slice(&result).ok()?;
    Some(
        package
            .files
            .into_iter()
            .filter_map(|file| super::super::asset_paths::project_file(root, &directory.join(file)))
            .collect(),
    )
}
