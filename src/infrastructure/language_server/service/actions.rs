//! Request actions for an exact source range and resolve them in the originating session.
pub(crate) mod command;
use super::{Client, Service, routing};
use crate::domain::language::Range;
use serde_json::{Value, json};
use std::{
    io,
    sync::{Arc, Weak},
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub title: String,
    pub source: String,
    preferred: bool,
    raw: Value,
    provider: routing::Key,
    identity: Weak<()>,
    uri: String,
    version: i32,
}

impl Choice {
    pub(crate) fn display_title(&self, language: crate::i18n::Language) -> &str {
        self.raw["data"]["qiweTitles"][language.code()]
            .as_str()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&self.title)
    }
}

pub(crate) struct Request<'a> {
    pub range: Range,
    pub problem: Option<&'a crate::domain::language::Diagnostic>,
    pub choices: &'a mut Vec<Choice>,
}

impl Request<'_> {
    pub(super) async fn collect(
        &mut self,
        client: &mut Client,
        key: &routing::Key,
        name: &str,
        uri: &str,
        cancel: Option<&CancellationToken>,
    ) -> io::Result<()> {
        let version = client
            .document_version(uri)
            .ok_or(io::ErrorKind::NotConnected)?;
        let reports = client.document_diagnostics(uri).await?;
        let items = reports.as_array().map(Vec::as_slice).unwrap_or_default();
        let mut ranges = vec![self.range];
        if let Some(selected) = self.problem {
            for related in items
                .iter()
                .filter(|raw| {
                    serde_json::from_value::<crate::domain::language::Diagnostic>((*raw).clone())
                        .is_ok_and(|d| &d == selected)
                })
                .filter_map(|raw| raw["relatedInformation"].as_array())
                .flatten()
            {
                let location = &related["location"];
                if location["uri"]
                    .as_str()
                    .is_some_and(|u| super::super::same_document(uri, u))
                    && let Ok(range) = serde_json::from_value::<Range>(location["range"].clone())
                    && !ranges.contains(&range)
                {
                    ranges.push(range);
                }
            }
        }
        let kinds = if self.problem.is_some() {
            &["quickfix"][..]
        } else {
            &["quickfix", "refactor"]
        };
        let first = self.choices.len();
        for range in ranges {
            let at = |p: crate::domain::language::Position| (p.line, p.character);
            let diagnostics: Vec<_> = items
                .iter()
                .filter(|d| {
                    serde_json::from_value::<Range>(d["range"].clone()).is_ok_and(|r| {
                        if range.start == range.end {
                            at(r.start) <= at(range.start) && at(range.start) <= at(r.end)
                        } else {
                            at(r.start) < at(range.end) && at(range.start) < at(r.end) || r == range
                        }
                    })
                })
                .collect();
            let response = client
                .call_cancellable(
                    "textDocument/codeAction",
                    json!({
                        "textDocument":{"uri":uri}, "range":range,
                        "context":{"diagnostics":diagnostics, "only":kinds, "triggerKind":1}
                    }),
                    cancel,
                )
                .await?;
            for raw in response.as_array().into_iter().flatten() {
                let Some(title) = raw["title"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                if raw["kind"].as_str().is_some_and(|kind| {
                    !kinds.iter().any(|k| {
                        kind == *k || kind.strip_prefix(k).is_some_and(|s| s.starts_with('.'))
                    })
                }) || !raw["disabled"].is_null()
                    || (!raw["command"].is_null() && !advertised(client, action_command(raw)))
                    || (raw["command"].is_null()
                        && raw["edit"].is_null()
                        && (raw["data"].is_null()
                            || client.capabilities["codeActionProvider"]["resolveProvider"]
                                != true))
                    || self.choices[first..].iter().any(|a| {
                        a.title == title
                            && a.raw["edit"] == raw["edit"]
                            && a.raw["data"] == raw["data"]
                            && a.raw["command"] == raw["command"]
                    })
                {
                    continue;
                }
                self.choices.push(Choice {
                    title: title.to_owned(),
                    source: name.to_owned(),
                    preferred: raw["isPreferred"] == true,
                    raw: raw.clone(),
                    provider: key.clone(),
                    identity: Arc::downgrade(&client.identity),
                    uri: uri.to_owned(),
                    version,
                });
            }
        }
        self.choices.sort_by_key(|a| !a.preferred);
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Followup {
    provider: routing::Key,
    identity: Weak<()>,
    command: Value,
}

/// A server can return a standalone Command or a CodeAction containing that command.
fn action_command(action: &Value) -> &Value {
    if action["command"].is_string() {
        action
    } else {
        &action["command"]
    }
}

fn advertised(client: &Client, command: &Value) -> bool {
    command["command"].is_string()
        && client.capabilities["executeCommandProvider"]["commands"]
            .as_array()
            .is_some_and(|allowed| allowed.contains(&command["command"]))
}

pub(crate) enum Edit {
    Workspace(Value),
    TypeScriptFiles(Value),
}

impl Service {
    pub(crate) async fn resolve_action(
        &mut self,
        choice: &Choice,
        cancel: &CancellationToken,
    ) -> io::Result<(Option<Edit>, Option<Followup>)> {
        let client = self
            .clients
            .get_mut(&choice.provider)
            .filter(|c| {
                choice.identity.ptr_eq(&Arc::downgrade(&c.identity))
                    && c.document_version(&choice.uri) == Some(choice.version)
            })
            .ok_or(io::ErrorKind::Interrupted)?;
        let resolved = if choice.raw["edit"].is_null() && choice.raw["command"].is_null() {
            tokio::select! {
                () = self.cancellation.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
                result = client.call_cancellable("codeAction/resolve", choice.raw.clone(), Some(cancel)) => result?,
            }
        } else {
            choice.raw.clone()
        };
        let edit = &resolved["edit"];
        if !resolved["disabled"].is_null()
            || (edit.is_null() && resolved["command"].is_null())
            || (!resolved["command"].is_null() && !advertised(client, action_command(&resolved)))
        {
            return Err(io::ErrorKind::Unsupported.into());
        }
        if !client.matches_document_versions(edit) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let command = action_command(&resolved);
        if resolved["kind"]
            .as_str()
            .is_some_and(|kind| kind.starts_with("refactor.move"))
            && command["command"] == "_typescript.applyRefactoring"
        {
            // The upstream apply command creates files before asking the editor for confirmation.
            let request = json!({
                "command":"typescript.tsserverRequest",
                "arguments":["getEditsForRefactor", command["arguments"][0], {"expectsResult":true}]
            });
            if !advertised(client, &request) {
                return Err(io::ErrorKind::Unsupported.into());
            }
            let mut response = client
                .call_cancellable("workspace/executeCommand", request, Some(cancel))
                .await?;
            if response["success"] != true || !response["body"]["edits"].is_array() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return Ok((
                Some(Edit::TypeScriptFiles(response["body"]["edits"].take())),
                None,
            ));
        }
        let followup = (!resolved["command"].is_null()).then(|| Followup {
            provider: choice.provider.clone(),
            identity: choice.identity.clone(),
            command: action_command(&resolved).clone(),
        });
        Ok((
            (!edit.is_null()).then(|| Edit::Workspace(edit.clone())),
            followup,
        ))
    }
}
