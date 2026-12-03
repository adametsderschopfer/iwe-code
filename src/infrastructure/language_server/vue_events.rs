//! Follow Vue event bindings when the Vue server returns the binding itself.

use super::client::Client;
use crate::domain::language::vue_events::{declarations, position};
use crate::domain::language::{Position, Range, byte_offset};
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio_util::sync::CancellationToken;

fn binding<'a>(
    text: &'a str,
    point: Position,
    uri: &str,
    result: &Value,
) -> Option<(&'a str, Position)> {
    let entries = result.as_array()?;
    if entries.len() != 1 {
        return None;
    }
    let hit = entries.first()?;
    if !hit["targetUri"]
        .as_str()
        .is_some_and(|target| super::same_document(uri, target))
        || hit["originSelectionRange"] != hit["targetSelectionRange"]
    {
        return None;
    }
    let range: Range = serde_json::from_value(hit["originSelectionRange"].clone()).ok()?;
    let begin = byte_offset(text, range.start)?;
    let end = byte_offset(text, range.end)?;
    let offset = byte_offset(text, point)?;
    if !(begin..=end).contains(&offset) {
        return None;
    }
    let event = text.get(begin..end)?;
    let before = text[..begin]
        .strip_suffix('@')
        .or_else(|| text[..begin].strip_suffix("v-on:"))?;
    if !before.ends_with(char::is_whitespace)
        || !event
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b':'))
    {
        return None;
    }
    let open = before.rfind('<')? + 1;
    let element = before[open..].split_whitespace().next()?;
    if element.is_empty()
        || !element
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_'))
    {
        return None;
    }
    Some((event, position(text, open + 1)))
}

/// Only open source files returned by the same project language service.
pub(super) async fn follow(
    client: &mut Client,
    context: (&Path, &[(PathBuf, Arc<String>)]),
    uri: &str,
    text: &str,
    point: Position,
    value: Value,
    cancel: Option<&CancellationToken>,
) -> io::Result<Value> {
    let Some((event, tag)) = binding(text, point, uri, &value) else {
        return Ok(value);
    };
    let component = client
        .call_cancellable(
            "textDocument/definition",
            json!({"textDocument":{"uri":uri},"position":tag}),
            cancel,
        )
        .await?;
    let Some(entries) = component.as_array().filter(|e| e.len() == 1) else {
        return Ok(value);
    };
    let Some(target) = entries[0]["targetUri"]
        .as_str()
        .or_else(|| entries[0]["uri"].as_str())
        .and_then(|s| url::Url::parse(s).ok())
    else {
        return Ok(value);
    };
    let Ok(file) = target.to_file_path() else {
        return Ok(value);
    };
    let Some(root) = url::Url::from_directory_path(context.0)
        .ok()
        .and_then(|u| u.to_file_path().ok())
    else {
        return Ok(value);
    };
    let Ok(relative) = file.strip_prefix(&root) else {
        return Ok(value);
    };
    let file = context.0.join(relative);
    if file.extension().is_none_or(|ext| ext != "vue") {
        return Ok(value);
    }
    let source = if let Some((_, snapshot)) = context.1.iter().find(|(p, _)| p == &file) {
        Arc::clone(snapshot)
    } else {
        if !tokio::fs::metadata(&file)
            .await
            .is_ok_and(|m| m.len() <= 2 * 1024 * 1024)
        {
            return Ok(value);
        }
        let Ok(source) = tokio::fs::read_to_string(&file).await else {
            return Ok(value);
        };
        Arc::new(source)
    };
    let event = event.to_owned();
    let found = tokio::task::spawn_blocking(move || declarations(&source, &event))
        .await
        .map_err(io::Error::other)?;
    if found.is_empty() {
        return Ok(value);
    }
    Ok(json!(
        found
            .into_iter()
            .map(|range| json!({"uri":target.as_str(),"range":range}))
            .collect::<Vec<_>>()
    ))
}
