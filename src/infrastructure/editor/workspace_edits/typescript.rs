//! Translate the TypeScript server's one-based locations into a transactional workspace edit.
use super::{Buffers, Error, FILE_LIMIT, Plan, edit_path, prepare_action, read};
use crate::domain::language::Position;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::Path, time::SystemTime};

#[derive(Copy, Clone, Deserialize)]
struct Location {
    line: u32,
    offset: u32,
}

impl Location {
    fn origin(self) -> bool {
        self.line == 0 && self.offset == 0
    }

    fn position(self, lines: &[&str], created: bool) -> Result<Position, Error> {
        if created && self.origin() {
            return Ok(Position {
                line: 0,
                character: 0,
            });
        }
        let line = self.line.checked_sub(1).ok_or(Error::Changed)?;
        let character = self.offset.checked_sub(1).ok_or(Error::Changed)?;
        let text = lines.get(line as usize).ok_or(Error::Changed)?;
        // A TypeScript span can end immediately after this line's CRLF or LF.
        if text.ends_with('\n') && text.encode_utf16().count() == character as usize {
            return Ok(Position {
                line: self.line,
                character: 0,
            });
        }
        Ok(Position { line, character })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    start: Location,
    end: Location,
    new_text: String,
}

pub(crate) fn prepare(
    root: &Path,
    buffers: &Buffers,
    changes: &Value,
    started: SystemTime,
) -> Result<Plan, Error> {
    let files = changes.as_array().ok_or(Error::Access)?;
    if files.len() > FILE_LIMIT {
        return Err(Error::TooLarge);
    }
    let mut documents = Vec::new();
    for file in files {
        let name = file["fileName"].as_str().ok_or(Error::Access)?;
        let uri = url::Url::from_file_path(name).map_err(|()| Error::Access)?;
        let path = edit_path(root, uri.as_str())?;
        let changes: Vec<Change> =
            serde_json::from_value(file["textChanges"].clone()).map_err(|_| Error::Access)?;
        let created = file["isNewFile"] == true
            || changes
                .first()
                .is_some_and(|c| c.start.origin() && c.end.origin());
        let disk;
        let source = if created {
            documents.push(json!({"kind":"create","uri":uri.as_str()}));
            ""
        } else if let Some((draft, _)) = buffers.get(&path) {
            draft.as_str()
        } else {
            disk = read(root, &path)?;
            &disk
        };
        let mut lines: Vec<_> = source.split_inclusive('\n').collect();
        if source.is_empty() || source.ends_with('\n') {
            lines.push("");
        }
        let mut edits = Vec::new();
        for change in changes {
            let start = change.start.position(&lines, created)?;
            let end = change.end.position(&lines, created)?;
            edits.push(json!({"range":{"start":start,"end":end},"newText":change.new_text}));
        }
        documents.push(json!({"textDocument":{"uri":uri.as_str(),"version":null},"edits":edits}));
    }
    prepare_action(
        root,
        buffers,
        &json!({"documentChanges":documents}),
        started,
    )
}
