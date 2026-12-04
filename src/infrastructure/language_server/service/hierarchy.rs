//! Keep each call hierarchy attached to the server session that prepared its items.
use super::{Query, Service, routing};
use crate::domain::language::{Position, Range};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};
use tokio_util::sync::CancellationToken;

pub(super) const PREPARE: &str = "textDocument/prepareCallHierarchy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Debug)]
pub(crate) struct Owner {
    provider: routing::Key,
    identity: Weak<()>,
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub name: String,
    pub path: PathBuf,
    pub selection: Range,
    pub sites: Vec<Range>,
    raw: Value,
}

fn item(raw: Value, sites: Vec<Range>, origins: &HashMap<String, PathBuf>) -> Option<Item> {
    let name = raw.get("name")?.as_str()?.to_owned();
    let uri = raw.get("uri")?.as_str()?;
    let path = origins
        .get(uri)
        .cloned()
        .or_else(|| url::Url::parse(uri).ok()?.to_file_path().ok())?;
    let selection: Range = serde_json::from_value(raw.get("selectionRange")?.clone()).ok()?;
    let at = |p: Position| (p.line, p.character);
    if name.is_empty() || at(selection.start) > at(selection.end) {
        return None;
    }
    Some(Item {
        name,
        path,
        selection,
        sites,
        raw,
    })
}

impl Service {
    pub(crate) async fn prepare_calls(
        &mut self,
        root: &Path,
        path: &Path,
        text: &str,
        position: Position,
        token: CancellationToken,
    ) -> io::Result<Option<(Owner, Vec<Item>)>> {
        self.hierarchy_provider = None;
        let result = self
            .request(
                root,
                path,
                text,
                position,
                Query::Cancellable(PREPARE, token),
            )
            .await?;
        let Some(provider) = self.hierarchy_provider.take() else {
            return Ok(None);
        };
        let client = self
            .clients
            .get(&provider)
            .ok_or(io::ErrorKind::NotConnected)?;
        let owner = Owner {
            provider,
            identity: Arc::downgrade(&client.identity),
        };
        let roots = result
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| item(node.clone(), Vec::new(), &self.origins))
            .collect::<Vec<_>>();
        Ok((!roots.is_empty()).then_some((owner, roots)))
    }

    pub(crate) async fn related_calls(
        &mut self,
        owner: &Owner,
        parent: &Item,
        direction: Direction,
        token: &CancellationToken,
    ) -> io::Result<Vec<Item>> {
        let client = self
            .clients
            .get_mut(&owner.provider)
            .filter(|client| owner.identity.ptr_eq(&Arc::downgrade(&client.identity)))
            .ok_or(io::ErrorKind::NotConnected)?;
        let (method, field) = match direction {
            Direction::Incoming => ("callHierarchy/incomingCalls", "from"),
            Direction::Outgoing => ("callHierarchy/outgoingCalls", "to"),
        };
        let response = tokio::select! {
            () = self.cancellation.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
            value = client.call_cancellable(method,json!({"item":parent.raw}),Some(token)) => value?,
        };
        let mut calls = Vec::new();
        for entry in response.as_array().into_iter().flatten() {
            let mut sites: Vec<Range> = entry["fromRanges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect();
            sites.retain(|r| (r.start.line, r.start.character) <= (r.end.line, r.end.character));
            sites.sort_by_key(|r| (r.start.line, r.start.character, r.end.line, r.end.character));
            sites.dedup();
            if let Some(call) = item(entry[field].clone(), sites, &self.origins) {
                calls.push(call);
            }
        }
        calls.sort_by(|a, b| {
            a.name.cmp(&b.name).then(a.path.cmp(&b.path)).then_with(|| {
                (a.selection.start.line, a.selection.start.character)
                    .cmp(&(b.selection.start.line, b.selection.start.character))
            })
        });
        Ok(calls)
    }
}

#[cfg(test)]
mod tests;
