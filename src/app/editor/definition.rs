//! Navigate to language-server definitions using existing file tabs.

use super::{Event, Target};
use crate::{
    app::{App, Message},
    domain::language::Position,
};
use iced::{Task, widget::text_editor};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, Clone)]
pub(crate) struct Definition {
    pub path: PathBuf,
    pub position: Position,
}

/// Byte range in one shaped editor line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Symbol {
    pub line: usize,
    pub bytes: std::ops::Range<usize>,
}

#[derive(Debug, Clone)]
pub(crate) enum Origin {
    Caret(text_editor::Position),
    Hover(u64),
    Click(u64),
}

pub(super) struct Hover {
    tab: u64,
    generation: u64,
    session: u64,
    snapshot: Arc<String>,
    symbol: Symbol,
    revision: u64,
    cancel: tokio_util::sync::CancellationToken,
    targets: Option<Vec<Definition>>,
}

impl Drop for Hover {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl App {
    pub(crate) fn definition_link(&self) -> Option<&Symbol> {
        let hover = self.editor.definition_hover.as_ref()?;
        hover.targets.as_ref().filter(|list| !list.is_empty())?;
        Some(&hover.symbol)
    }

    pub(in crate::app) fn clear_definition_hover(&mut self) {
        self.editor.definition_hover = None;
    }

    pub(in crate::app) fn dismiss_stale_definition_hover(&mut self) {
        if self
            .editor
            .definition_click
            .is_some_and(|(tab, _)| self.preview().id != tab)
        {
            self.editor.definition_click = None;
        }
        if let Some(hover) = &self.editor.definition_hover
            && (hover.generation != self.generation
                || hover.session != self.editor.session_revision
                || hover.tab != self.preview().id
                || self.navigation == crate::app::Navigation::Settings
                || self
                    .editor_buffer()
                    .is_none_or(|buffer| !Arc::ptr_eq(&buffer.document.text, &hover.snapshot)))
        {
            self.editor.definition_hover = None;
        }
    }

    pub(super) fn point_at_definition(
        &mut self,
        tab: u64,
        symbol: Option<Symbol>,
        click: bool,
    ) -> Task<Message> {
        if tab != self.preview().id {
            return Task::none();
        }
        let Some(symbol) = symbol else {
            self.editor.definition_hover = None;
            return Task::none();
        };
        self.dismiss_stale_definition_hover();
        if let Some(hover) = &self.editor.definition_hover
            && hover.symbol == symbol
        {
            if !click {
                return Task::none();
            }
            if let Some(targets) = &hover.targets {
                return self.follow_definitions(targets.clone());
            }
        }
        self.editor.definition_hover = None;
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        if !matches!(buffer.target, Target::Local(_)) {
            return Task::none();
        }
        let Some(line) = buffer.content.line(symbol.line) else {
            return Task::none();
        };
        let Some(name) = line.text.get(symbol.bytes.clone()) else {
            return Task::none();
        };
        // Ask inside the name, past identifier prefixes such as the dollar sign in $PORT.
        let column = symbol.bytes.start + name.char_indices().nth(1).map_or(0, |(index, _)| index);
        let cursor = text_editor::Position {
            line: symbol.line,
            column,
        };
        let snapshot = buffer.document.text.clone();
        self.editor.definition_revision += 1;
        let revision = self.editor.definition_revision;
        if click {
            self.editor.definition_click = Some((tab, revision));
            return self.request_locations_at(cursor, false, Origin::Click(revision), None);
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        self.editor.definition_hover = Some(Hover {
            tab,
            generation: self.generation,
            session: self.editor.session_revision,
            snapshot,
            symbol,
            revision,
            cancel: cancel.clone(),
            targets: None,
        });
        self.request_locations_at(cursor, false, Origin::Hover(revision), Some(cancel))
    }

    pub(super) fn request_locations(&mut self, references: bool) -> Task<Message> {
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let cursor = buffer.content.cursor().position;
        self.request_locations_at(cursor, references, Origin::Caret(cursor), None)
    }

    fn request_locations_at(
        &self,
        cursor: text_editor::Position,
        references: bool,
        origin: Origin,
        cancel: Option<tokio_util::sync::CancellationToken>,
    ) -> Task<Message> {
        use crate::infrastructure::language_server::service::Query;
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let Target::Local(path) = &buffer.target else {
            return Task::none();
        };
        let Some(root) = self.workspace.directory() else {
            return Task::none();
        };
        let tab = self.preview().id;
        let text = buffer.document.text.clone();
        let Some(line) = buffer.content.line(cursor.line) else {
            return Task::none();
        };
        let Some(prefix) = line.text.get(..cursor.column) else {
            return Task::none();
        };
        let position = Position {
            line: cursor.line as u32,
            character: prefix.encode_utf16().count() as u32,
        };
        let path = path.clone();
        let root = root.to_owned();
        let generation = self.generation;
        let service = Arc::clone(&self.editor.languages);
        let session_revision = self.editor.session_revision;
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        Task::future(async move {
            let method = if references {
                "textDocument/references"
            } else {
                "textDocument/definition"
            };
            let query = if let Some(token) = cancel {
                tokio::select! {
                    () = token.cancelled() => return None,
                    () = tokio::time::sleep(std::time::Duration::from_millis(100)) => {}
                }
                Query::Cancellable(method, token)
            } else {
                Query::Method(method)
            };
            let mut service = service.lock().await;
            if matches!(&query, Query::Cancellable(_, token) if token.is_cancelled()) {
                return None;
            }
            service.configure(&configured);
            service.maintain(&root, buffers).await;
            let result = service.request(&root, &path, &text, position, query).await;
            drop(service);
            let mut definitions = result
                .map(|value| parse(value, &root))
                .map_err(|_| crate::i18n::Key::EditorLanguageUnavailable);
            if !matches!(origin, Origin::Caret(_))
                && let Ok(targets) = &mut definitions
            {
                let mut existing = Vec::new();
                for target in targets.drain(..) {
                    if tokio::fs::metadata(&target.path)
                        .await
                        .is_ok_and(|file| file.is_file())
                    {
                        existing.push(target);
                    }
                }
                *targets = existing;
            }
            Some(Event::Definitions(
                generation,
                tab,
                text,
                origin,
                definitions,
            ))
        })
        .and_then(move |event| {
            Task::done(Message::Editor(Event::SessionResult(
                session_revision,
                Box::new(event),
            )))
        })
    }

    pub(super) fn receive_definitions(
        &mut self,
        generation: u64,
        tab: u64,
        text: Arc<String>,
        origin: Origin,
        definitions: Result<Vec<Definition>, crate::i18n::Key>,
    ) -> Task<Message> {
        if generation != self.generation
            || self.preview().id != tab
            || self
                .editor_buffer()
                .is_none_or(|buffer| !Arc::ptr_eq(&buffer.document.text, &text))
        {
            return Task::none();
        }
        match origin {
            Origin::Hover(revision) => {
                if let Some(hover) = &mut self.editor.definition_hover
                    && hover.revision == revision
                {
                    hover.targets = Some(definitions.unwrap_or_default());
                }
            }
            Origin::Click(revision) if self.editor.definition_click == Some((tab, revision)) => {
                self.editor.definition_click = None;
                return self.follow_definitions(definitions.unwrap_or_default());
            }
            Origin::Caret(cursor)
                if self
                    .editor_buffer()
                    .is_some_and(|b| b.content.cursor().position == cursor) =>
            {
                match definitions {
                    Err(key) => self.notifications.error(key, None),
                    Ok(found) if found.is_empty() => self
                        .notifications
                        .success(crate::i18n::Key::EditorNoLocations, None),
                    Ok(found) => return self.follow_definitions(found),
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn follow_definitions(&mut self, targets: Vec<Definition>) -> Task<Message> {
        if targets.is_empty() {
            return Task::none();
        }
        self.editor.definition_hover = None;
        self.editor.definition_click = None;
        self.editor.definitions = targets;
        if self.editor.definitions.len() == 1 {
            return self.open_definition(0);
        }
        Task::none()
    }

    pub(super) fn open_definition(&mut self, index: usize) -> Task<Message> {
        let Some(target) = self.editor.definitions.get(index).cloned() else {
            return Task::none();
        };
        self.editor.definitions.clear();
        let task = self.open_file(target.path.clone());
        self.editor.definition_target = Some((self.generation, self.preview().id, target));
        Task::batch([task, self.reveal_definition()])
    }

    pub(crate) fn reveal_definition(&mut self) -> Task<Message> {
        let Some((generation, tab, target)) = self.editor.definition_target.clone() else {
            return Task::none();
        };
        if generation != self.generation || tab != self.preview().id {
            self.editor.definition_target = None;
            return Task::none();
        }
        let Some(buffer) = self
            .preview_for_request(tab)
            .and_then(|preview| preview.editor.as_mut())
        else {
            return Task::none();
        };
        if !matches!(&buffer.target, Target::Local(path) if *path == target.path) {
            return Task::none();
        }
        let Some(offset) =
            crate::domain::language::byte_offset(&buffer.document.text, target.position)
        else {
            self.editor.definition_target = None;
            return Task::none();
        };
        let column = buffer.document.text[..offset]
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .len();
        buffer.content.move_to(text_editor::Cursor {
            position: text_editor::Position {
                line: target.position.line as usize,
                column,
            },
            selection: None,
        });
        self.editor.definition_target = None;
        iced::widget::operation::focus(format!("text-editor-{tab}"))
    }
}

fn parse(value: Value, root: &std::path::Path) -> Vec<Definition> {
    // File URLs omit the Windows verbatim prefix used by canonical project paths.
    let server_root = url::Url::from_directory_path(root)
        .ok()
        .and_then(|uri| uri.to_file_path().ok());
    let values = match value {
        Value::Array(values) => values,
        Value::Null => return Vec::new(),
        value => vec![value],
    };
    values
        .into_iter()
        .filter_map(|value| {
            let uri = value["uri"]
                .as_str()
                .or_else(|| value["targetUri"].as_str())?;
            let uri = url::Url::parse(uri).ok()?;
            if uri.scheme() != "file" {
                return None;
            }
            let path = uri.to_file_path().ok()?;
            let path = server_root
                .as_ref()
                .and_then(|base| path.strip_prefix(base).ok())
                .map(|relative| root.join(relative))
                .unwrap_or(path);
            let position = serde_json::from_value(
                value
                    .get("targetSelectionRange")
                    .or_else(|| value.get("range"))?["start"]
                    .clone(),
            )
            .ok()?;
            Some(Definition { path, position })
        })
        .collect()
}
