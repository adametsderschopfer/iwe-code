//! Select direct automatic fixes scoped to the requested document.

use super::client::Client;
use crate::domain::language::Position;
use serde_json::{Value, json};
use std::io;
use tokio_util::sync::CancellationToken;

pub(super) async fn document_edits(
    client: &mut Client,
    uri: &str,
    position: Position,
    cancel: Option<&CancellationToken>,
) -> io::Result<Value> {
    let params = json!({
        "textDocument": { "uri": uri },
        "range": { "start": position, "end": position },
        "context": { "diagnostics": [], "only": ["source.fixAll"], "triggerKind": 1 }
    });
    let actions = client
        .call_cancellable("textDocument/codeAction", params, cancel)
        .await?;
    for action in actions.as_array().into_iter().flatten() {
        let Some(kind) = action["kind"].as_str() else {
            continue;
        };
        if !(kind == "source.fixAll" || kind.starts_with("source.fixAll."))
            || !action["disabled"].is_null()
        {
            continue;
        }
        let resolved;
        let action = if action["edit"].is_null()
            && !action["data"].is_null()
            && client.capabilities["codeActionProvider"]["resolveProvider"] == true
        {
            resolved = client
                .call_cancellable("codeAction/resolve", action.clone(), cancel)
                .await?;
            &resolved
        } else {
            action
        };
        let edit = &action["edit"];
        if edit.is_null() || !action["disabled"].is_null() || !action["command"].is_null() {
            continue;
        }
        if !client.matches_document_versions(edit) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let edits = local_edits(edit, uri).ok_or(io::ErrorKind::InvalidData)?;
        return Ok(Value::Array(edits));
    }
    Ok(Value::Array(Vec::new()))
}

fn local_edits(edit: &Value, uri: &str) -> Option<Vec<Value>> {
    let same = |other: &str| {
        url::Url::parse(other)
            .ok()
            .zip(url::Url::parse(uri).ok())
            .is_some_and(|(a, b)| a == b)
    };
    if let Some(changes) = edit["documentChanges"].as_array() {
        if !edit["changes"].is_null() {
            return None;
        }
        let [change] = changes.as_slice() else {
            return None;
        };
        if change.get("kind").is_some() || !same(change["textDocument"]["uri"].as_str()?) {
            return None;
        }
        return change["edits"].as_array().cloned();
    }
    let files = edit["changes"].as_object()?;
    let (path, edits) = files.iter().next()?;
    (files.len() == 1 && same(path))
        .then(|| edits.as_array().cloned())
        .flatten()
}

#[cfg(test)]
mod tests;
