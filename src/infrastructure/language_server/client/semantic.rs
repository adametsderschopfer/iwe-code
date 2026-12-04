//! Cache semantic tokens per open document and invalidate them when the workspace changes.
use super::Client;
use crate::domain::language::semantic::Tokens;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, io, sync::Arc};

#[derive(Default)]
pub(super) struct Cache {
    pub(super) generation: u64,
    documents: HashMap<String, Snapshot>,
}

struct Snapshot {
    generation: u64,
    result_id: Option<String>,
    data: Vec<u32>,
    decoded: Arc<Tokens>,
}

impl Cache {
    pub(super) fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    pub(super) fn close(&mut self, uri: &str) {
        self.documents.remove(uri);
        self.invalidate();
    }
}

pub(super) fn capabilities() -> Value {
    json!({
        "requests":{"range":true,"full":{"delta":true}},
        "formats":["relative"],
        "tokenTypes":["namespace","type","class","enum","interface","struct","typeParameter","parameter","variable","property","enumMember","function","method","member","macro","decorator","lifetime","const","static","trait","typeAlias","builtinType","attribute","module","selfKeyword","union","procMacro","deriveMacro"],
        "tokenModifiers":["declaration","definition","readonly","static","deprecated","abstract","async","defaultLibrary","modification","mutable"],
        "multilineTokenSupport":false,"overlappingTokenSupport":false,"augmentsSyntaxTokens":true
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    start: usize,
    delete_count: usize,
    #[serde(default)]
    data: Vec<u32>,
}

pub(super) fn delta(previous: &[u32], edits: Value) -> Option<Vec<u32>> {
    let mut edits: Vec<Edit> = serde_json::from_value(edits).ok()?;
    edits.sort_by_key(|edit| edit.start);
    let mut updated = Vec::with_capacity(previous.len());
    let mut cursor = 0;
    for edit in edits {
        updated.extend_from_slice(previous.get(cursor..edit.start)?);
        updated.extend(edit.data);
        cursor = edit.start.checked_add(edit.delete_count)?;
    }
    updated.extend_from_slice(previous.get(cursor..)?);
    Some(updated)
}

impl Client {
    pub(in crate::infrastructure::language_server) async fn semantic_tokens(
        &mut self,
        uri: &str,
        text: &str,
    ) -> io::Result<Option<Arc<Tokens>>> {
        if self
            .documents
            .get(uri)
            .is_none_or(|(_, current)| current != text)
        {
            return Ok(None);
        }
        let provider = &self.capabilities["semanticTokensProvider"];
        let full = provider["full"].is_object() || provider["full"] == true;
        let range = provider["range"].is_object() || provider["range"] == true;
        let previous = self.semantic.documents.get(uri);
        if let Some(previous) = previous.filter(|v| v.generation == self.semantic.generation) {
            return Ok(Some(Arc::clone(&previous.decoded)));
        }
        let mut params = json!({"textDocument":{"uri":uri}});
        if !full && !range {
            let symbols = &self.capabilities["documentSymbolProvider"];
            if !(symbols == true || symbols.is_object()) {
                return Ok(None);
            }
            let generation = self.semantic.generation;
            let response = self.call("textDocument/documentSymbol", params).await?;
            let decoded = Arc::new(Tokens::declarations(text, &response));
            self.semantic.documents.insert(
                uri.to_owned(),
                Snapshot {
                    generation,
                    result_id: None,
                    data: Vec::new(),
                    decoded: Arc::clone(&decoded),
                },
            );
            return Ok(Some(decoded));
        }
        let method = if full {
            if provider["full"]["delta"] == true
                && let Some(id) = previous.and_then(|previous| previous.result_id.as_ref())
            {
                params["previousResultId"] = json!(id);
                "textDocument/semanticTokens/full/delta"
            } else {
                "textDocument/semanticTokens/full"
            }
        } else {
            let row = text.bytes().filter(|&b| b == b'\n').count();
            let column = text
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .trim_end_matches('\r')
                .encode_utf16()
                .count();
            params["range"] =
                json!({"start":{"line":0,"character":0},"end":{"line":row,"character":column}});
            "textDocument/semanticTokens/range"
        };
        let generation = self.semantic.generation;
        let mut result = self.call(method, params).await?;
        let previous = self.semantic.documents.remove(uri);
        let data = if result.is_null() {
            Vec::new()
        } else if let Some(data) = result.get_mut("data") {
            serde_json::from_value(data.take()).map_err(io::Error::other)?
        } else {
            previous
                .as_ref()
                .and_then(|old| delta(&old.data, result["edits"].take()))
                .ok_or(io::ErrorKind::InvalidData)?
        };
        let types: Vec<String> = serde_json::from_value(
            self.capabilities["semanticTokensProvider"]["legend"]["tokenTypes"].clone(),
        )
        .map_err(io::Error::other)?;
        let modifiers: Vec<String> = serde_json::from_value(
            self.capabilities["semanticTokensProvider"]["legend"]["tokenModifiers"].clone(),
        )
        .map_err(io::Error::other)?;
        let decoded = Arc::new(
            Tokens::decode(text, &types, &modifiers, &data).ok_or(io::ErrorKind::InvalidData)?,
        );
        self.semantic.documents.insert(
            uri.to_owned(),
            Snapshot {
                generation,
                result_id: result["resultId"].as_str().map(str::to_owned),
                data,
                decoded: Arc::clone(&decoded),
            },
        );
        Ok(Some(decoded))
    }
}
