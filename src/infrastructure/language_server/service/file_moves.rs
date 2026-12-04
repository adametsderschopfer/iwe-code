//! Ask the language server for references affected by a source file move.
use super::Client;
use serde_json::{Value, json};
use std::{io, path::Path};
use tokio_util::sync::CancellationToken;

fn matches_file(filters: &Value, path: &Path) -> bool {
    filters.as_array().is_some_and(|items| {
        items.iter().any(|filter| {
            let pattern = &filter["pattern"];
            if filter["scheme"].as_str().is_some_and(|s| s != "file")
                || pattern["matches"] == "folder"
            {
                return false;
            }
            pattern["glob"].as_str().is_some_and(|glob| {
                globset::GlobBuilder::new(glob)
                    .literal_separator(true)
                    .case_insensitive(pattern["options"]["ignoreCase"] == true)
                    .build()
                    .is_ok_and(|g| g.compile_matcher().is_match(path))
            })
        })
    })
}

pub(super) async fn request(
    client: &mut Client,
    from: &str,
    to: &str,
    cancel: Option<&CancellationToken>,
) -> io::Result<Value> {
    let path = |uri: &str| {
        url::Url::parse(uri)
            .ok()
            .and_then(|u| u.to_file_path().ok())
    };
    let filters = &client.capabilities["workspace"]["fileOperations"]["willRename"]["filters"];
    if ![from, to]
        .into_iter()
        .filter_map(path)
        .any(|p| matches_file(filters, &p))
    {
        return Ok(Value::Null);
    }
    let result = client
        .call_cancellable(
            "workspace/willRenameFiles",
            json!({"files":[{"oldUri":from,"newUri":to}]}),
            cancel,
        )
        .await?;
    if !client.matches_document_versions(&result) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(result)
}
