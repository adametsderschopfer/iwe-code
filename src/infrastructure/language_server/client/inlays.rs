use super::Client;
use crate::domain::language::{
    Position, Range,
    inlays::{Hints, decode},
};
use serde_json::json;
use std::{io, ops, sync::Arc};
use tokio_util::sync::CancellationToken;

pub(super) struct Snapshot {
    uri: String,
    rows: ops::Range<usize>,
    generation: u64,
    hints: Arc<Hints>,
}

impl Client {
    pub(super) fn invalidate_hints(&mut self) {
        self.hints = None;
        self.hint_generation = self.hint_generation.wrapping_add(1);
    }

    pub(in crate::infrastructure::language_server) async fn inlay_hints(
        &mut self,
        uri: &str,
        text: &str,
        rows: ops::Range<usize>,
        cancel: &CancellationToken,
    ) -> io::Result<Option<Arc<Hints>>> {
        let provider = &self.capabilities["inlayHintProvider"];
        if !(provider.is_object() || provider == true)
            || self.documents.get(uri).is_none_or(|(_, open)| open != text)
        {
            return Ok(None);
        }
        let generation = self.hint_generation;
        if let Some(cache) = &self.hints
            && cache.uri == uri
            && cache.rows == rows
            && cache.generation == generation
        {
            return Ok(Some(cache.hints.clone()));
        }
        let Some((last, line)) = text
            .split('\n')
            .enumerate()
            .skip(rows.start)
            .take(rows.len())
            .last()
        else {
            return Ok(None);
        };
        let range = Range {
            start: Position {
                line: rows.start as u32,
                character: 0,
            },
            end: Position {
                line: last as u32,
                character: line.trim_end_matches('\r').encode_utf16().count() as u32,
            },
        };
        let result = self
            .call_cancellable(
                "textDocument/inlayHint",
                json!({"textDocument":{"uri":uri},"range":range}),
                Some(cancel),
            )
            .await?;
        let hints = Arc::new(decode(text, range, &result));
        if generation != self.hint_generation {
            return Ok(None);
        }
        if self.indexing() {
            return Ok(Some(hints));
        }
        self.hints = Some(Snapshot {
            uri: uri.to_owned(),
            rows,
            generation,
            hints: hints.clone(),
        });
        Ok(Some(hints))
    }
}
