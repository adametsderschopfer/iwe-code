//! Browse callers and callees without moving the source cursor until a result is opened.
use super::{App, Message, semantic_source::Snapshot};
use crate::{
    domain::language::{Language, Position},
    i18n::Key,
    infrastructure::language_server::service::hierarchy::{Direction, Item, Owner},
};
use iced::Task;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Start,
    Direction(Direction),
    Explore(usize),
    Back,
    Select(usize),
    Step(bool),
    Open(usize),
    Site(usize),
    Prepared(u64, Result<Option<(Owner, Vec<Item>)>, Key>),
    Loaded(u64, Result<Vec<Item>, Key>),
    Close,
}

pub(crate) fn message(event: Event) -> Message {
    Message::Editor(super::Event::Hierarchy(event))
}

pub(crate) struct Browser {
    generation: u64,
    session: u64,
    revision: u64,
    tab: u64,
    path: PathBuf,
    snapshot: Snapshot,
    owner: Option<Owner>,
    roots: Vec<Item>,
    pub trail: Vec<Item>,
    pub direction: Direction,
    pub rows: Vec<Item>,
    pub selected: usize,
    pub status: Option<Key>,
    cancel: CancellationToken,
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Browser {
    pub(crate) fn can_go_back(&self) -> bool {
        self.trail.len() > 1 || (!self.trail.is_empty() && self.roots.len() > 1)
    }
}

impl App {
    pub(crate) fn can_explore_calls(&self) -> bool {
        let Some((_, path)) = Snapshot::current(self) else {
            return false;
        };
        if self.workspace.directory().is_none() || !self.handles_language_file(&path) {
            return false;
        }
        self.editor
            .diagnostics
            .as_ref()
            .filter(|r| r.matches(self))
            .map_or_else(
                || {
                    matches!(
                        Language::for_path(&path),
                        Some(
                            Language::JavaScript
                                | Language::JavaScriptReact
                                | Language::TypeScript
                                | Language::TypeScriptReact
                                | Language::Go
                                | Language::Php
                                | Language::Rust
                        )
                    )
                },
                |report| report.navigation.hierarchy,
            )
    }

    pub(in crate::app) fn dismiss_stale_hierarchy(&mut self) {
        if self.editor.hierarchy.as_ref().is_some_and(|b| {
            b.tab != self.preview().id
                || self.generation != b.generation
                || self.editor.session_revision != b.session
                || self.preview().path.as_ref() != Some(&b.path)
                || !b.snapshot.matches(self)
                || self.navigation != crate::app::Navigation::Files
        }) {
            self.editor.hierarchy = None;
        }
    }

    fn start_hierarchy(&mut self) -> Task<Message> {
        let Some((snapshot, path)) = Snapshot::current(self) else {
            return Task::none();
        };
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let Some(cursor) = snapshot.caret(self) else {
            return Task::none();
        };
        let Some(column) = snapshot
            .line(self, cursor.line)
            .and_then(|l| l.get(..cursor.column).map(|p| p.encode_utf16().count()))
        else {
            return Task::none();
        };
        let pos = Position {
            line: cursor.line as u32,
            character: column as u32,
        };
        let token = CancellationToken::new();
        self.editor.hierarchy_revision += 1;
        let revision = self.editor.hierarchy_revision;
        self.editor.hierarchy = Some(Browser {
            generation: self.generation,
            session: self.editor.session_revision,
            revision,
            tab: self.preview().id,
            path: path.clone(),
            snapshot: snapshot.clone(),
            owner: None,
            roots: vec![],
            trail: vec![],
            direction: Direction::Incoming,
            rows: vec![],
            selected: 0,
            status: Some(Key::Loading),
            cancel: token.clone(),
        });
        self.editor.documentation = None;
        self.editor.suggestions = None;
        self.editor.definitions.clear();
        let service = self.editor.languages.clone();
        let config = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        Task::perform(
            async move {
                let text = snapshot.load(&path).await?;
                let position = snapshot
                    .absolute_position(&text, pos)
                    .ok_or(Key::EditorLanguageUnavailable)?;
                let mut service = tokio::select! { ()=token.cancelled()=>return Err(Key::EditorLanguageUnavailable), service=service.lock()=>service };
                service.configure(&config);
                service.maintain(&root, buffers).await;
                service
                    .prepare_calls(&root, &path, &text, position, token)
                    .await
                    .map_err(|error| match error.kind() {
                        std::io::ErrorKind::Unsupported => Key::HierarchyUnsupported,
                        _ => super::language_error(error),
                    })
            },
            move |result| message(Event::Prepared(revision, result)),
        )
    }

    pub(super) fn update_hierarchy(&mut self, event: Event) -> Task<Message> {
        if matches!(event, Event::Start) {
            return self.start_hierarchy();
        }
        self.dismiss_stale_hierarchy();
        let Some(b) = self.editor.hierarchy.as_mut() else {
            return Task::none();
        };
        match event {
            Event::Close => {
                self.editor.hierarchy = None;
                return Task::none();
            }
            Event::Prepared(id, result) if id == b.revision => match result {
                Ok(Some((owner, roots))) => {
                    b.owner = Some(owner);
                    b.roots = roots;
                    if b.roots.len() == 1 {
                        b.trail.push(b.roots[0].clone());
                    }
                }
                other => {
                    b.status = Some(other.err().unwrap_or(Key::HierarchyNoSymbol));
                    return Task::none();
                }
            },
            Event::Direction(direction) if b.direction != direction && !b.trail.is_empty() => {
                b.direction = direction
            }
            Event::Back if b.can_go_back() => {
                b.trail.pop();
            }
            Event::Explore(index) if index < b.rows.len() => b.trail.push(b.rows[index].clone()),
            Event::Select(index) if index < b.rows.len() => {
                b.selected = index;
                return Task::none();
            }
            Event::Step(next) if !b.rows.is_empty() => {
                let last = b.rows.len() - 1;
                b.selected = if next {
                    (b.selected + 1).min(last)
                } else {
                    b.selected.saturating_sub(1)
                };
                return iced::widget::operation::snap_to(
                    "hierarchy-results",
                    iced::widget::operation::RelativeOffset {
                        x: None,
                        y: Some(b.selected as f32 / last.max(1) as f32),
                    },
                );
            }
            Event::Open(index) if index < b.rows.len() => {
                let entry = &b.rows[index];
                let (path, pos) = (entry.path.clone(), entry.selection.start);
                self.editor.hierarchy = None;
                return self.jump_to_symbol(path, pos);
            }
            Event::Site(index) => {
                let Some(entry) = b.rows.get(b.selected) else {
                    return Task::none();
                };
                let Some(site) = entry.sites.get(index) else {
                    return Task::none();
                };
                let path = match b.direction {
                    Direction::Incoming => &entry.path,
                    Direction::Outgoing => {
                        let Some(caller) = b.trail.last() else {
                            return Task::none();
                        };
                        &caller.path
                    }
                }
                .clone();
                let pos = site.start;
                self.editor.hierarchy = None;
                return self.jump_to_symbol(path, pos);
            }
            Event::Loaded(id, result) if id == b.revision => {
                match result {
                    Ok(rows) => {
                        b.status = rows.is_empty().then_some(match b.direction {
                            Direction::Incoming => Key::HierarchyNoCallers,
                            Direction::Outgoing => Key::HierarchyNoCallees,
                        });
                        b.rows = rows;
                    }
                    Err(key) => b.status = Some(key),
                }
                return Task::none();
            }
            _ => return Task::none(),
        }
        b.cancel.cancel();
        b.selected = 0;
        self.editor.hierarchy_revision += 1;
        b.revision = self.editor.hierarchy_revision;
        let Some(parent) = b.trail.last().cloned() else {
            b.rows.clone_from(&b.roots);
            b.status = None;
            return Task::none();
        };
        let Some(owner) = b.owner.clone() else {
            return Task::none();
        };
        b.rows.clear();
        b.status = Some(Key::Loading);
        b.cancel = CancellationToken::new();
        let (revision, direction, token) = (b.revision, b.direction, b.cancel.clone());
        let service = self.editor.languages.clone();
        Task::perform(
            async move {
                let mut service = tokio::select! { ()=token.cancelled()=>return Err(Key::EditorLanguageUnavailable),service=service.lock()=>service };
                service
                    .related_calls(&owner, &parent, direction, &token)
                    .await
                    .map_err(super::language_error)
            },
            move |result| message(Event::Loaded(revision, result)),
        )
    }
}
