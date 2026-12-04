//! Resolve editor commands against the clicked buffer, selection and language.

pub(crate) mod workspace;

use super::{App, Message, Target};
use crate::infrastructure::editor::workspace_edits::{self, Direction, Plan};
use crate::{
    domain::{
        language::{self, Language},
        shortcuts::Command,
    },
    i18n::Key,
};
use iced::{
    Point, Task,
    widget::text_editor::{self, Position},
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    All,
    Duplicate,
    Find,
    FindProject,
    Line,
    Definition,
    TypeDefinition,
    Implementation,
    CallHierarchy,
    ParameterInfo,
    ExpandMacro,
    FileStructure,
    Problems,
    CodeActions,
    ProjectSymbols,
    SymbolPackage,
    DebugAtCaret,
    RunProject,
    BuildProject,
    RunTest,
    Usages,
    Rename,
    Format,
    FixFile,
    EditColor,
    ReplaceColorVariable,
}

impl Action {
    pub(crate) fn key(self) -> Key {
        match self {
            Self::Undo => Key::EditorUndo,
            Self::Redo => Key::EditorRedo,
            Self::Cut => Key::FileCut,
            Self::Copy => Key::FileCopy,
            Self::Paste => Key::FilePaste,
            Self::All => Key::SelectAllCode,
            Self::Duplicate => Key::DuplicateLine,
            Self::Find => Key::FindFile,
            Self::FindProject => Key::FindFiles,
            Self::Line => Key::GoToLine,
            Self::TypeDefinition => Key::GoToTypeDefinition,
            Self::Implementation => Key::GoToImplementation,
            Self::CallHierarchy => Key::CallHierarchy,
            Self::ParameterInfo => Key::ParameterInfo,
            Self::ExpandMacro => Key::ExpandMacro,
            Self::CodeActions => Key::CodeActions,
            Self::Problems => Key::Problems,
            Self::FileStructure => Key::FileStructure,
            Self::ProjectSymbols => Key::ProjectSymbols,
            Self::SymbolPackage => Key::SymbolPackage,
            Self::DebugAtCaret => Key::DebugAtCaret,
            Self::RunProject => Key::RunProject,
            Self::BuildProject => Key::BuildProject,
            Self::RunTest => Key::RunTest,
            Self::Definition => Key::GoToDefinition,
            Self::Usages => Key::EditorUsages,
            Self::Rename => Key::EditorRenameLocal,
            Self::Format => Key::FormatCode,
            Self::FixFile => Key::EditorFixFile,
            Self::ReplaceColorVariable => Key::EditorReplaceColorVariable,
            Self::EditColor => Key::EditorColorTitle,
        }
    }
    pub(crate) fn shortcut(self, app: &App) -> String {
        let cmd = match self {
            Self::Duplicate => Command::DuplicateLine,
            Self::All => Command::SelectAll,
            Self::Copy => Command::Copy,
            Self::Find => Command::Search,
            Self::FindProject => Command::FindInFiles,
            Self::Line => Command::GoToLine,
            Self::TypeDefinition => Command::GoToTypeDefinition,
            Self::Implementation => Command::GoToImplementation,
            Self::CallHierarchy => Command::CallHierarchy,
            Self::ParameterInfo => Command::ParameterInfo,
            Self::CodeActions => Command::CodeActions,
            Self::Problems => Command::Problems,
            Self::FileStructure => Command::FileStructure,
            Self::ProjectSymbols => Command::ProjectSymbols,
            Self::SymbolPackage => Command::SymbolPackage,
            Self::DebugAtCaret => Command::DebugAtCaret,
            Self::RunTest => Command::RunTest,
            Self::Definition => Command::GoToDefinition,
            Self::Format => Command::FormatCode,
            Self::Undo | Self::Redo | Self::Cut | Self::Paste => {
                let prefix = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl+"
                };
                let key = match self {
                    Self::Undo => "Z",
                    Self::Redo => "Shift+Z",
                    Self::Cut => "X",
                    _ => "V",
                };
                return format!("{prefix}{key}");
            }
            _ => return String::new(),
        };
        let bindings = &app.workspace.preferences.shortcuts;
        if bindings.conflict(cmd) {
            String::new()
        } else {
            bindings.binding(cmd).label()
        }
    }
}

pub(crate) const SCROLL_ID: &str = "editor-context-actions";

pub(crate) struct Menu {
    pub tab: u64,
    pub point: Point,
    pub selected: usize,
    symbol: Option<String>,
}

pub(crate) struct Rename {
    pub tab: u64,
    pub value: String,
    pub symbol: String,
    snapshot: Arc<String>,
    position: Position,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Open(u64, Point, Option<Position>),
    OpenViewer(u64, Point),
    Close,
    Step(bool),
    Choose(Action),
    Paste(u64, Arc<String>, text_editor::Cursor, Option<String>),
    RenameInput(String),
    RenameCancel,
    RenameSubmit,
    Renamed(u64, u64, u64, Arc<String>, Result<Arc<Plan>, Key>),
    ApplyRename,
    Review(Arc<Plan>, usize, usize, usize),
    Committed(u64, Arc<Plan>, Direction, Result<(), Key>),
}

fn symbol_at(line: &str, column: usize, stylesheet: bool) -> Option<&str> {
    let identifier = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '-');
    let start = line.get(..column)?.trim_end_matches(identifier).len();
    let end = line.len() - line.get(column..)?.trim_start_matches(identifier).len();
    let bracket = ["\"", "'"].iter().any(|quote| {
        line[..start]
            .strip_suffix(quote)
            .is_some_and(|s| s.trim_end().ends_with('['))
            && line[end..]
                .strip_prefix(quote)
                .is_some_and(|s| s.trim_start().starts_with(']'))
    });
    let word = |c: char| identifier(c) && (c != '-' || bracket || stylesheet);
    let left = line.get(..column)?;
    let right = line.get(column..)?;
    let start = left.trim_end_matches(word).len();
    let end = line.len() - right.trim_start_matches(word).len();
    (end > start).then(|| &line[start..end])
}

impl App {
    pub(crate) fn editor_menu_items(&self, menu: &Menu) -> Vec<Action> {
        use Action::*;
        let Some(buffer) = self.editor_buffer() else {
            let Some(document) = &self.preview().document else {
                return vec![];
            };
            let mut items = vec![];
            if self.preview().selection.has_text(document) {
                items.push(Copy);
            }
            items.push(All);
            if self.workspace.directory().is_some() {
                items.extend([Find, FindProject]);
            }
            items.push(Line);
            return items;
        };
        let language = match &buffer.target {
            Target::Local(path) => Language::for_path(path),
            Target::Remote { .. } => None,
        };
        let has_project = self.workspace.directory().is_some();
        let supported = has_project
            && matches!(&buffer.target,Target::Local(path) if self.handles_language_file(path));
        let symbol = supported && menu.symbol.is_some();
        let format = supported && language != Some(Language::Env);
        let rename = symbol && !matches!(language, Some(Language::Env | Language::Markdown));
        let mut items = Vec::new();
        let grouped = |redo| matches!(&buffer.target, Target::Local(path) if self.rename_history_group(path, &buffer.document.text, redo).is_some());
        if buffer.document.can_undo(false) || grouped(false) {
            items.push(Undo);
        }
        if buffer.document.can_undo(true) || grouped(true) {
            items.push(Redo);
        }
        if buffer.content.cursor().selection.is_some() {
            items.extend([Cut, Copy]);
        }
        items.extend([Paste, All, Duplicate]);
        if has_project {
            items.extend([Find, FindProject]);
        }
        if super::color::literal_at_cursor(buffer).is_some() {
            items.push(EditColor);
        } else if self.color_variable_at_cursor().is_some() {
            items.push(ReplaceColorVariable);
        }
        items.push(Line);
        let navigation = self
            .editor
            .diagnostics
            .as_ref()
            .filter(|report| report.matches(self))
            .map(|report| report.navigation)
            .unwrap_or_else(|| {
                use crate::infrastructure::language_server::service::NavigationSupport;
                let known = matches!(
                    language,
                    Some(
                        Language::JavaScript
                            | Language::TypeScript
                            | Language::JavaScriptReact
                            | Language::TypeScriptReact
                            | Language::Rust
                            | Language::Go
                            | Language::Php
                    )
                );
                NavigationSupport {
                    actions: known,
                    hierarchy: known,
                    type_definition: known,
                    implementation: known,
                    signature: known,
                    outline: known,
                    symbols: known,
                }
            });
        if symbol {
            items.push(Definition);
            if let Target::Local(path) = &buffer.target
                && path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| {
                        self.editor
                            .packs
                            .iter()
                            .filter(|p| p.enabled)
                            .flat_map(|p| &p.profile.routes)
                            .any(|r| r.languages.contains_key(ext) && r.project_model().is_some())
                    })
            {
                items.push(SymbolPackage);
            }
            if navigation.type_definition {
                items.push(TypeDefinition);
            }
            if navigation.implementation {
                items.push(Implementation);
            }
            if navigation.hierarchy {
                items.push(CallHierarchy);
            }
            if language != Some(Language::Env) {
                items.push(Usages);
            }
        }
        if supported && navigation.signature {
            items.push(ParameterInfo);
        }
        if self.can_expand_macro() {
            items.push(ExpandMacro);
        }
        if self.can_debug() {
            items.extend([RunProject, BuildProject, DebugAtCaret]);
        }
        if self.can_run_test_at_caret() {
            items.push(RunTest);
        }
        if self.can_view_file_problems() {
            items.push(Problems);
            if self.can_request_code_actions() {
                items.push(CodeActions);
            }
        }
        if supported && navigation.outline {
            items.push(FileStructure);
        }
        if supported && navigation.symbols {
            items.push(ProjectSymbols);
        }
        if rename {
            items.push(Rename);
        }
        if supported
            && let Target::Local(path) = &buffer.target
            && self.editor.packs.iter().any(|pack| {
                pack.enabled
                    && pack.profile.routes.iter().any(|route| {
                        route.language(path).is_some()
                            && route
                                .methods
                                .iter()
                                .any(|method| method == "textDocument/codeAction")
                    })
            })
        {
            items.push(FixFile);
        }
        if format {
            items.push(Format);
        }
        items
    }

    pub(super) fn update_editor_menu(&mut self, event: Event) -> Task<Message> {
        use Action::*;
        let id = self.preview().id;
        match event {
            Event::OpenViewer(tab, point)
                if tab == id
                    && self.preview().document.is_some()
                    && self.editor.pending.is_none() =>
            {
                self.editor.menu = Some(Menu {
                    tab,
                    point,
                    selected: 0,
                    symbol: None,
                });
            }
            Event::Open(tab, point, hit) if tab == id && self.editor.pending.is_none() => {
                let Some(buffer) = self
                    .preview_for_request(tab)
                    .and_then(|tab| tab.editor.as_mut())
                else {
                    return Task::none();
                };
                let cursor = buffer.content.cursor();
                if let Some(hit) = hit {
                    let pair = |p: Position| (p.line, p.column);
                    let inside = cursor.selection.is_some_and(|anchor| {
                        let (a, b) = (pair(anchor), pair(cursor.position));
                        (a.min(b)..a.max(b)).contains(&pair(hit))
                    });
                    if !inside {
                        buffer.content.move_to(text_editor::Cursor {
                            position: hit,
                            selection: None,
                        });
                    }
                }
                let pos = buffer.content.cursor().position;
                let stylesheet = buffer.target.path().extension().is_some_and(|ext| {
                    [
                        "css", "scss", "less", "sass", "styl", "stylus", "pcss", "postcss",
                    ]
                    .iter()
                    .any(|name| ext.eq_ignore_ascii_case(name))
                });
                let symbol = buffer.content.line(pos.line).and_then(|line| {
                    symbol_at(&line.text, pos.column, stylesheet).map(str::to_owned)
                });
                buffer.marks.open = None;
                self.editor.suggestions = None;
                self.editor.definitions.clear();
                self.editor.menu = Some(Menu {
                    tab,
                    point,
                    selected: 0,
                    symbol,
                });
                return iced::widget::operation::focus(format!("text-editor-{id}"));
            }
            Event::Close => self.editor.menu = None,
            Event::Step(next) => {
                if let Some(menu) = &self.editor.menu {
                    let len = self.editor_menu_items(menu).len();
                    if len > 0 {
                        let selected = if next {
                            (menu.selected + 1) % len
                        } else {
                            (menu.selected + len - 1) % len
                        };
                        if let Some(menu) = &mut self.editor.menu {
                            menu.selected = selected;
                            return iced::widget::operation::snap_to(
                                SCROLL_ID,
                                iced::widget::operation::RelativeOffset {
                                    x: None,
                                    y: Some(selected as f32 / len.saturating_sub(1).max(1) as f32),
                                },
                            );
                        }
                    }
                }
            }
            Event::Choose(action) => {
                let Some(menu) = self.editor.menu.take().filter(|menu| menu.tab == id) else {
                    return Task::none();
                };
                if !self.editor_menu_items(&menu).contains(&action) {
                    return Task::none();
                }
                let Some(buffer) = self.editor_buffer() else {
                    use crate::ui::code::selection::{Action as Select, Lane};
                    let Some(document) = &self.preview().document else {
                        return Task::none();
                    };
                    return match action {
                        Copy => self
                            .preview()
                            .selection
                            .copy(document)
                            .map(iced::clipboard::write)
                            .unwrap_or_else(Task::none),
                        All => {
                            let lane = self.preview().selection.lane().unwrap_or(
                                if document.comparison.is_some()
                                    && self.workspace.preferences.diff_view
                                        == crate::domain::workspace::DiffView::SideBySide
                                {
                                    Lane::After
                                } else {
                                    Lane::Unified
                                },
                            );
                            self.update(Message::CodeSelection(id, Select::All(lane)))
                        }
                        Find | FindProject => self.update_text_search(
                            crate::app::text_search::Event::Open(action == FindProject),
                        ),
                        Line => {
                            self.update_line_navigation(crate::app::line_navigation::Event::Open)
                        }
                        _ => Task::none(),
                    };
                };
                let dispatch = |action| super::Event::Action(id, action);
                match action {
                    Undo | Redo => {
                        return self.update_editor(super::Event::Undo(id, action == Redo));
                    }
                    Cut | Copy => {
                        if let Some(value) = buffer.content.selection() {
                            let copy = iced::clipboard::write(value);
                            if action == Cut {
                                return Task::batch([
                                    copy,
                                    self.update_editor(dispatch(text_editor::Action::Edit(
                                        text_editor::Edit::Delete,
                                    ))),
                                ]);
                            }
                            return copy;
                        }
                    }
                    Paste => {
                        let snapshot = buffer.document.text.clone();
                        let cursor = buffer.content.cursor();
                        return iced::clipboard::read().map(move |value| {
                            message(Event::Paste(id, snapshot.clone(), cursor, value))
                        });
                    }
                    All => return self.update_editor(dispatch(text_editor::Action::SelectAll)),
                    Duplicate => return self.update_editor(super::Event::DuplicateLine),
                    Find | FindProject => {
                        return self.update_text_search(crate::app::text_search::Event::Open(
                            action == FindProject,
                        ));
                    }
                    Line => {
                        return self
                            .update_line_navigation(crate::app::line_navigation::Event::Open);
                    }
                    Definition | TypeDefinition | Implementation | Usages => {
                        use super::definition::Location;
                        return self.request_locations(match action {
                            TypeDefinition => Location::Type,
                            Implementation => Location::Implementation,
                            Usages => Location::References,
                            _ => Location::Definition,
                        });
                    }
                    ParameterInfo => {
                        return self.update_documentation(super::documentation::Event::Signature);
                    }
                    CallHierarchy => return self.update_hierarchy(super::hierarchy::Event::Start),
                    ExpandMacro => {
                        return self.update_documentation(super::documentation::Event::ExpandMacro);
                    }
                    Format => return self.request_document_edits(false),
                    FixFile => return self.request_document_edits(true),
                    ReplaceColorVariable => return self.replace_color_variable(id),
                    EditColor => {
                        if let Some(at) = super::color::literal_at_cursor(buffer) {
                            return self.update_editor(super::Event::Color(
                                super::color::Event::Open(id, menu.point, at),
                            ));
                        }
                    }
                    FileStructure | ProjectSymbols => {
                        let command = if action == FileStructure {
                            Command::FileStructure
                        } else {
                            Command::ProjectSymbols
                        };
                        if let Some(message) = crate::app::shortcuts::command_message(command) {
                            return self.update(message);
                        }
                    }
                    CodeActions => return self.update_code_actions(super::actions::Event::AtCaret),
                    Problems => {
                        return self.update(Message::SelectFilePanel(
                            crate::domain::workspace::FilePanel::Problems,
                        ));
                    }
                    SymbolPackage => {
                        return self.update(Message::Dependencies(
                            crate::app::dependencies::Event::AtCaret,
                        ));
                    }
                    RunProject | BuildProject => {
                        use crate::domain::debugger::ProjectAction;
                        let task = if action == RunProject {
                            ProjectAction::Run
                        } else {
                            ProjectAction::Build
                        };
                        return self.update_debugger(super::debugger::Event::Project(task));
                    }
                    DebugAtCaret => return self.update_debugger(super::debugger::Event::Start),
                    RunTest => return self.update_project_tests(super::run_tests::Event::AtCaret),
                    Rename => {
                        let Some(symbol) = menu.symbol else {
                            return Task::none();
                        };
                        self.editor.rename = Some(self::Rename {
                            tab: id,
                            value: symbol.clone(),
                            symbol,
                            snapshot: buffer.document.text.clone(),
                            position: buffer.content.cursor().position,
                        });
                        return iced::widget::operation::focus("editor-rename");
                    }
                }
            }
            Event::Paste(tab, snapshot, cursor, Some(value))
                if tab == id
                    && self.editor_buffer().is_some_and(|buffer| {
                        buffer.document.text == snapshot && buffer.content.cursor() == cursor
                    }) =>
            {
                return self.update_editor(super::Event::Action(
                    id,
                    text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(value))),
                ));
            }
            Event::RenameInput(value) => {
                if let Some(rename) = &mut self.editor.rename {
                    rename.value = value;
                }
            }
            Event::RenameCancel => {
                self.editor.rename = None;
                self.editor.renames.preview = None;
                self.editor.renames.request += 1;
            }
            Event::Review(plan, file, change, page) => {
                let active = self.editor.renames.preview.as_ref().or_else(|| {
                    self.editor
                        .actions
                        .as_ref()
                        .and_then(|action| action.preview.as_ref())
                });
                if active.is_some_and(|active| Arc::ptr_eq(active, &plan))
                    && plan
                        .files
                        .get(file)
                        .is_some_and(|f| change < f.changes.len().max(1))
                {
                    self.editor.renames.review = workspace::Review {
                        file,
                        change,
                        page,
                        ..Default::default()
                    };
                }
            }
            Event::ApplyRename => {
                if let Some(plan) = self.editor.renames.preview.take() {
                    self.editor.next_token += 1;
                    return self.commit_rename(self.editor.next_token, plan, Direction::Apply);
                }
            }
            Event::RenameSubmit => return self.request_rename(),
            Event::Renamed(generation, request, tab, snapshot, result)
                if generation == self.generation
                    && request == self.editor.renames.request
                    && self
                        .editor_buffer()
                        .is_some_and(|buffer| tab == id && buffer.document.text == snapshot) =>
            {
                match result {
                    Ok(plan)
                        if plan.files.len() == 1
                            && matches!(self.editor_buffer().map(|b| &b.target), Some(Target::Local(path)) if *path == plan.files[0].path) =>
                    {
                        return self.update_editor(super::Event::Replace(
                            tab,
                            plan.files[0].after.as_ref().clone(),
                        ));
                    }
                    Ok(plan) => {
                        self.editor.renames.review = Default::default();
                        self.editor.renames.preview = Some(plan);
                    }
                    Err(key) => self.notifications.error(key, None),
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(in crate::app::editor) fn workspace_edit_buffers(&self) -> workspace_edits::Buffers {
        self.tabs
            .files
            .iter()
            .filter_map(|tab| {
                let buffer = tab.editor.as_ref()?;
                let Target::Local(path) = &buffer.target else {
                    return None;
                };
                Some((
                    path.clone(),
                    (buffer.document.text.clone(), buffer.document.saved.clone()),
                ))
            })
            .collect()
    }

    fn request_rename(&mut self) -> Task<Message> {
        let Some(form) = self.editor.rename.take() else {
            return Task::none();
        };
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let Target::Local(path) = &buffer.target else {
            return Task::none();
        };
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        if self.preview().id != form.tab
            || buffer.document.text != form.snapshot
            || form.value.trim().is_empty()
            || form.value == form.symbol
        {
            return Task::none();
        }
        let path = path.clone();
        self.editor.renames.request += 1;
        let request = self.editor.renames.request;
        let service = self.editor.languages.clone();
        let session_revision = self.editor.session_revision;
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        let snapshots = self.workspace_edit_buffers();
        let generation = self.generation;
        let tab = form.tab;
        let snapshot = form.snapshot;
        let position = language::Position {
            line: form.position.line as u32,
            character: snapshot
                .split('\n')
                .nth(form.position.line)
                .and_then(|line| line.get(..form.position.column))
                .unwrap_or_default()
                .encode_utf16()
                .count() as u32,
        };
        Task::perform(
            async move {
                let mut service = service.lock().await;
                service.configure(&configured);
                service.maintain(&root, buffers).await;
                let result = service
                    .request(
                        &root,
                        &path,
                        &snapshot,
                        position,
                        crate::infrastructure::language_server::service::Query::Rename(
                            form.value.trim(),
                        ),
                    )
                    .await;
                drop(service);
                let result = match result {
                    Ok(edit) if edit.is_null() => Err(Key::EditorRenameFailed),
                    Ok(edit) => tokio::task::spawn_blocking(move || {
                        workspace_edits::prepare(&root, &snapshots, &edit, &form.symbol)
                            .map(Arc::new)
                            .map_err(workspace::error)
                    })
                    .await
                    .unwrap_or(Err(Key::EditorRenameFailed)),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        Err(Key::EditorRenamePending)
                    }
                    Err(_) => Err(Key::EditorLanguageUnavailable),
                };
                Event::Renamed(generation, request, tab, snapshot, result)
            },
            move |event| {
                Message::Editor(super::Event::SessionResult(
                    session_revision,
                    Box::new(super::Event::Menu(event)),
                ))
            },
        )
    }
}

pub(crate) fn message(event: Event) -> Message {
    Message::Editor(super::Event::Menu(event))
}

#[cfg(test)]
mod tests;
