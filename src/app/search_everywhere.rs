//! Search project files and switch projects from one keyboard-driven popup.

use super::{App, Message, Navigation};
use crate::{
    domain::{search, search::FileCandidate, workspace::Workspace},
    ui::theme,
};
use iced::{Task, widget::operation};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

pub(crate) const INPUT_ID: &str = "search-everywhere-input";
pub(crate) const RESULTS_ID: &str = "search-everywhere-results";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Scope {
    #[default]
    All,
    Files,
    Projects,
    FileSymbols,
    ProjectSymbols,
}

impl Scope {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Files,
            Self::Files => Self::Projects,
            Self::Projects => Self::FileSymbols,
            Self::FileSymbols => Self::ProjectSymbols,
            Self::ProjectSymbols => Self::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    CodeActions,
    Problems,
    CallHierarchy,
    ExpandMacro,
    DebugAtCaret,
    RunTest,
    ProjectCommand(crate::domain::debugger::ProjectAction),
    Symbol(crate::domain::language::symbols::Symbol),
    File {
        name: String,
        directory: String,
        path: PathBuf,
    },
    Project {
        space: usize,
        project: usize,
    },
}

pub(crate) struct Dialog {
    pub scope: Scope,
    pub query: String,
    pub rows: Vec<Row>,
    pub selection: usize,
    pub symbols: Option<super::editor::symbols::Lookup>,
}

#[derive(Default)]
pub(crate) struct State {
    pub dialog: Option<Dialog>,
    files: Option<Vec<FileCandidate>>,
    pub(super) request: u64,
}

impl State {
    /// Rebuild the cached file candidates on the next query change.
    pub(crate) fn tree_changed(&mut self) {
        self.files = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    Open(Scope),
    ChangeScope(Scope),
    Changed(String),
    Moved(bool),
    CycleScope,
    Activate(usize),
    Selected,
    Cancel,
    Located(u64, crate::domain::language::symbols::Symbol),
    Symbols(
        u64,
        Result<Vec<crate::domain::language::symbols::Symbol>, crate::i18n::Key>,
    ),
}

impl App {
    pub(super) fn update_search_everywhere(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Open(_) if self.search_everywhere.dialog.is_some() => {
                return operation::focus(INPUT_ID);
            }
            Event::Open(scope)
                if self.navigation != Navigation::Settings
                    && self.workspace.directory().is_some()
                    && self.space_draft.is_none()
                    && self.project_add.is_none()
                    && self.auth_dialog.is_none()
                    && self.line_navigation.is_none()
                    && self.editor.pending.is_none()
                    && !self.modules.git.git_actions.has_dialog() =>
            {
                self.files.menu = None;
                self.project_menu = None;
                self.repository_menu = None;
                self.space_menu = None;
                self.modules.git.git_actions.close_menu();
                self.modules.git.git_actions.bulk.menu = None;
                self.search_everywhere.dialog = Some(Dialog {
                    scope,
                    query: String::new(),
                    rows: Vec::new(),
                    selection: 0,
                    symbols: None,
                });
                return Task::batch([operation::focus(INPUT_ID), self.refresh_search_rows()]);
            }
            Event::ChangeScope(scope) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && dialog.scope != scope
                {
                    dialog.scope = scope;
                    dialog.symbols = None;
                    return self.refresh_search_rows();
                }
            }
            Event::CycleScope => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                    dialog.scope = dialog.scope.next();
                    dialog.symbols = None;
                    return self.refresh_search_rows();
                }
            }
            Event::Changed(query) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                    dialog.query = query.chars().take(200).collect();
                }
                return self.refresh_search_rows();
            }
            Event::Moved(forward) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && !dialog.rows.is_empty()
                {
                    let length = dialog.rows.len();
                    if let Some(lookup) = &mut dialog.symbols {
                        lookup.cancel_selection();
                    }
                    dialog.selection = if forward {
                        (dialog.selection + 1) % length
                    } else {
                        (dialog.selection + length - 1) % length
                    };
                }
            }
            Event::Activate(index) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && index < dialog.rows.len()
                {
                    dialog.selection = index;
                    return self.activate_search_row();
                }
            }
            Event::Selected => return self.activate_search_row(),
            Event::Located(id, symbol) => return self.open_located_symbol(id, symbol),
            Event::Symbols(id, found) => return self.receive_search_symbols(id, found),
            Event::Cancel => self.search_everywhere.dialog = None,
            _ => {}
        }
        Task::none()
    }

    fn activate_search_row(&mut self) -> Task<Message> {
        if let Some(dialog) = self.search_everywhere.dialog.as_ref()
            && dialog.scope == Scope::ProjectSymbols
            && let Some(Row::Symbol(symbol)) = dialog.rows.get(dialog.selection)
        {
            return self.locate_project_symbol(symbol.clone());
        }
        let Some(dialog) = self.search_everywhere.dialog.take() else {
            return Task::none();
        };
        match dialog.rows.into_iter().nth(dialog.selection) {
            Some(Row::CodeActions) => self.update(super::editor::actions::message(
                super::editor::actions::Event::AtCaret,
            )),
            Some(Row::Problems) => self.update(Message::SelectFilePanel(
                crate::domain::workspace::FilePanel::Problems,
            )),
            Some(Row::CallHierarchy) => self.update(super::editor::hierarchy::message(
                super::editor::hierarchy::Event::Start,
            )),
            Some(Row::ExpandMacro) => {
                self.update(super::editor::documentation::Event::ExpandMacro.message())
            }
            Some(Row::ProjectCommand(action)) => self.update(super::editor::debugger::message(
                super::editor::debugger::Event::Project(action),
            )),
            Some(Row::DebugAtCaret) => self.update(super::editor::debugger::message(
                super::editor::debugger::Event::Start,
            )),
            Some(Row::RunTest) => self.update(super::editor::run_tests::message(
                super::editor::run_tests::Event::AtCaret,
            )),
            Some(Row::Symbol(symbol))
                if dialog.symbols.is_some_and(|lookup| lookup.matches(self)) =>
            {
                self.jump_to_symbol(symbol.path, symbol.range.start)
            }
            Some(Row::File { path, .. }) => self.open_file(path),
            Some(Row::Project { space, project }) => {
                self.update(Message::SelectProject(space, project))
            }
            Some(Row::Symbol(_)) | None => Task::none(),
        }
    }

    fn refresh_search_rows(&mut self) -> Task<Message> {
        if self
            .search_everywhere
            .dialog
            .as_ref()
            .is_some_and(|dialog| {
                matches!(dialog.scope, Scope::FileSymbols | Scope::ProjectSymbols)
            })
        {
            return self.refresh_symbol_rows();
        }
        if self.search_everywhere.files.is_none()
            && self
                .search_everywhere
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.scope != Scope::Projects && !dialog.query.is_empty())
        {
            self.search_everywhere.files = Some(self.collect_file_candidates());
        }
        let commands = [
            (
                self.can_request_code_actions(),
                crate::i18n::Key::CodeActions,
                Row::CodeActions,
            ),
            (
                self.can_view_file_problems(),
                crate::i18n::Key::Problems,
                Row::Problems,
            ),
            (
                self.can_explore_calls(),
                crate::i18n::Key::CallHierarchy,
                Row::CallHierarchy,
            ),
            (
                self.can_expand_macro(),
                crate::i18n::Key::ExpandMacro,
                Row::ExpandMacro,
            ),
            (
                self.can_debug(),
                crate::i18n::Key::RunProject,
                Row::ProjectCommand(crate::domain::debugger::ProjectAction::Run),
            ),
            (
                self.can_debug(),
                crate::i18n::Key::BuildProject,
                Row::ProjectCommand(crate::domain::debugger::ProjectAction::Build),
            ),
            (
                self.can_debug(),
                crate::i18n::Key::DebugAtCaret,
                Row::DebugAtCaret,
            ),
            (
                self.can_run_test_at_caret(),
                crate::i18n::Key::RunTest,
                Row::RunTest,
            ),
        ];
        let state = &mut self.search_everywhere;
        let Some(dialog) = state.dialog.as_mut() else {
            return Task::none();
        };
        dialog.rows = collect_rows(
            dialog.scope,
            &dialog.query,
            state.files.as_deref().unwrap_or_default(),
            &self.workspace,
        );
        if dialog.scope == Scope::All && !dialog.query.trim().is_empty() {
            for (available, label, row) in commands {
                if available && search::score(&dialog.query, &self.i18n.text(label)).is_some() {
                    dialog.rows.insert(0, row);
                }
            }
        }
        dialog.selection = 0;
        Task::none()
    }

    fn collect_file_candidates(&self) -> Vec<FileCandidate> {
        let Some(root) = self.workspace.directory() else {
            return Vec::new();
        };
        self.tree
            .values()
            .flatten()
            .filter(|entry| !entry.directory)
            .map(|entry| FileCandidate {
                directory: entry
                    .path
                    .strip_prefix(root)
                    .ok()
                    .and_then(|relative| relative.parent())
                    .map(|parent| {
                        parent
                            .iter()
                            .map(|component| component.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                    .unwrap_or_default(),
                name: entry.name.clone(),
                path: entry.path.clone(),
            })
            .collect()
    }
}

/// Range of result rows rendered around the selected row.
///
/// The selected row stays near the vertical center of the results area.
pub(crate) fn visible_window(length: usize, selection: usize) -> std::ops::Range<usize> {
    let start = selection.saturating_sub(theme::SEARCH_WINDOW_CENTER);
    let end = (start + theme::SEARCH_WINDOW_ROWS).min(length);
    let start = end.saturating_sub(theme::SEARCH_WINDOW_ROWS);
    start..end
}

fn collect_rows(
    scope: Scope,
    query: &str,
    files: &[FileCandidate],
    workspace: &Workspace,
) -> Vec<Row> {
    let mut rows = Vec::new();
    if query.is_empty() {
        return rows;
    }
    if scope != Scope::Projects {
        rows.extend(search::rank(query, files).into_iter().map(|index| {
            let file = &files[index];
            Row::File {
                name: file.name.clone(),
                directory: file.directory.clone(),
                path: file.path.clone(),
            }
        }));
    }
    if scope != Scope::Files {
        let mut projects = Vec::new();
        for (space, space_value) in workspace.spaces.iter().enumerate() {
            for (project, project_value) in space_value.projects.iter().enumerate() {
                if let Some(score) = search::score(query, &project_value.name) {
                    projects.push((score, space, project));
                }
            }
        }
        projects.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
                .then_with(|| left.2.cmp(&right.2))
        });
        rows.extend(
            projects
                .into_iter()
                .map(|(_, space, project)| Row::Project { space, project }),
        );
    }
    rows
}
