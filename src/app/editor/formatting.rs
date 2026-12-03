//! Apply formatting and automatic fixes to the exact snapshot that requested them.

use super::{Event, Target};
use crate::{
    app::{App, Message},
    domain::language::{Position, TextEdit, apply_edits},
    i18n::Key,
};
use iced::Task;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) struct Report {
    pub generation: u64,
    pub tab: u64,
    pub snapshot: Arc<String>,
    pub edits: Result<Vec<TextEdit>, Key>,
    pub fixes: bool,
}

impl App {
    pub(super) fn request_document_edits(&mut self, fixes: bool) -> Task<Message> {
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let Target::Local(path) = &buffer.target else {
            return Task::none();
        };
        let Some(root) = self.workspace.directory() else {
            return Task::none();
        };
        let path = path.clone();
        let root = root.clone();
        let snapshot = buffer.document.text.clone();
        let tab = self.preview().id;
        let generation = self.generation;
        let service = Arc::clone(&self.editor.languages);
        let session_revision = self.editor.session_revision;
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        Task::perform(
            async move {
                let formatted = if fixes {
                    Ok(None)
                } else {
                    crate::infrastructure::formatter::format(&root, &path, &snapshot).await
                };
                let result = match formatted {
                    Ok(Some(text)) => Ok(vec![TextEdit {
                        range: crate::domain::language::Range {
                            start: Position {
                                line: 0,
                                character: 0,
                            },
                            end: Position {
                                line: snapshot.bytes().filter(|byte| *byte == b'\n').count() as u32,
                                character: snapshot
                                    .rsplit('\n')
                                    .next()
                                    .unwrap_or_default()
                                    .trim_end_matches('\r')
                                    .encode_utf16()
                                    .count() as u32,
                            },
                        },
                        new_text: text,
                    }]),
                    Ok(None) => {
                        let mut service = service.lock().await;
                        service.configure(&configured);
                        service.maintain(&root, buffers).await;
                        service
                            .request(
                                &root,
                                &path,
                                &snapshot,
                                Position {
                                    line: 0,
                                    character: 0,
                                },
                                if fixes {
                                    "textDocument/codeAction"
                                } else {
                                    "textDocument/formatting"
                                },
                            )
                            .await
                            .and_then(|value| {
                                if value.is_null() {
                                    Ok(Vec::new())
                                } else {
                                    serde_json::from_value(value).map_err(std::io::Error::other)
                                }
                            })
                    }
                    Err(error) => Err(error),
                };
                let edits = result.map_err(|error| match error.kind() {
                    _ if fixes => Key::EditorFixFailed,
                    std::io::ErrorKind::Unsupported | std::io::ErrorKind::NotFound => {
                        Key::FormatUnavailable
                    }
                    _ => Key::FormatFailed,
                });
                Report {
                    generation,
                    tab,
                    snapshot,
                    edits,
                    fixes,
                }
            },
            move |report| {
                Message::Editor(Event::SessionResult(
                    session_revision,
                    Box::new(Event::DocumentEdits(report)),
                ))
            },
        )
    }

    pub(super) fn apply_document_edits(&mut self, report: Report) -> Task<Message> {
        if self.generation != report.generation
            || self.preview().id != report.tab
            || self
                .editor_buffer()
                .is_none_or(|buffer| buffer.document.text != report.snapshot)
        {
            return Task::none();
        }
        let text = report.edits.and_then(|edits| {
            apply_edits(&report.snapshot, &edits).ok_or(if report.fixes {
                Key::EditorFixFailed
            } else {
                Key::FormatFailed
            })
        });
        let text = match text {
            Ok(text) => text,
            Err(error) => {
                self.notifications.error(error, None);
                return Task::none();
            }
        };
        if text == *report.snapshot {
            if report.fixes {
                self.notifications.success(Key::EditorNoFixes, None);
            }
            return Task::none();
        }
        self.editor.invalidate_completion();
        self.editor.suggestions = None;
        self.editor.diagnostics = None;
        self.update_editor(Event::Replace(report.tab, text))
    }
}
