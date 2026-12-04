//! Record settings shortcuts and route unhandled keyboard events by window.

use super::{App, Message, Navigation, SettingsTab, line_navigation, search_everywhere};
use crate::{
    domain::shortcuts::{Command, Rejection},
    i18n::Key,
    ui::shortcuts,
};
use iced::{Task, event::Status, keyboard, window};
use std::time::{Duration, Instant};

/// Maximum delay between two Shift presses that opens search everywhere.
const DOUBLE_PRESS_WINDOW: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(crate) struct State {
    pub recording: Option<Command>,
    pub error: Option<Key>,
    last_shift: Option<Instant>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Record(Command),
    Cancel,
    Key(window::Id, keyboard::Event, Status),
}

pub(crate) fn command_message(command: Command) -> Option<Message> {
    match command {
        Command::DebugAtCaret => Some(super::editor::debugger::message(
            super::editor::debugger::Event::Start,
        )),
        Command::RunTest => Some(super::editor::run_tests::message(
            super::editor::run_tests::Event::AtCaret,
        )),
        Command::SymbolPackage => Some(Message::Dependencies(
            crate::app::dependencies::Event::AtCaret,
        )),
        Command::CodeActions => Some(super::editor::actions::message(
            super::editor::actions::Event::AtCaret,
        )),
        Command::Problems => Some(Message::SelectFilePanel(
            crate::domain::workspace::FilePanel::Problems,
        )),
        Command::Dependencies => Some(Message::SelectFilePanel(
            crate::domain::workspace::FilePanel::Dependencies,
        )),
        Command::FileStructure | Command::ProjectSymbols => Some(Message::SearchEverywhere(
            search_everywhere::Event::Open(if command == Command::FileStructure {
                search_everywhere::Scope::FileSymbols
            } else {
                search_everywhere::Scope::ProjectSymbols
            }),
        )),
        Command::GoToTypeDefinition => Some(Message::Editor(super::editor::Event::NavigateTo(
            super::editor::definition::Location::Type,
        ))),
        Command::GoToImplementation => Some(Message::Editor(super::editor::Event::NavigateTo(
            super::editor::definition::Location::Implementation,
        ))),
        Command::CallHierarchy => Some(super::editor::hierarchy::message(
            super::editor::hierarchy::Event::Start,
        )),
        Command::ParameterInfo => Some(super::editor::documentation::Event::Signature.message()),
        Command::QuickDocumentation => Some(super::editor::documentation::Event::AtCaret.message()),
        Command::GoToDefinition => Some(Message::Editor(super::editor::Event::Definition)),
        Command::FormatCode => Some(Message::Editor(super::editor::Event::Format)),
        Command::DuplicateLine => Some(Message::Editor(super::editor::Event::DuplicateLine)),
        Command::SaveFile => Some(Message::Editor(super::editor::Event::Save)),
        Command::NavigateBack => Some(Message::Editor(super::editor::Event::NavigateHistory(
            false,
        ))),
        Command::NavigateForward => {
            Some(Message::Editor(super::editor::Event::NavigateHistory(true)))
        }
        Command::GoToLine => Some(Message::GoToLine(line_navigation::Event::Open)),
        Command::GoToFile => Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Files,
        ))),
        Command::Search => Some(Message::TextSearch(super::text_search::Event::Open(false))),
        Command::FindInFiles => Some(Message::TextSearch(super::text_search::Event::Open(true))),
        Command::CloseTab => Some(Message::CloseActiveTab),
        Command::ReopenTab => Some(Message::ReopenClosedTab),
        Command::Copy | Command::SelectAll => None,
        Command::DeploymentCompare => Some(super::modules::deployment_message(
            crate::modules::deployment::Event::CurrentFile(true),
        )),
        Command::DeploymentUpload => Some(super::modules::deployment_message(
            crate::modules::deployment::Event::CurrentFile(false),
        )),
    }
}

pub(super) fn key_message(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
    bindings: &crate::domain::shortcuts::Shortcuts,
) -> Option<Message> {
    if *key == keyboard::Key::Named(keyboard::key::Named::Escape) {
        return Some(Message::DismissDialog);
    }
    if modifiers == keyboard::Modifiers::COMMAND
        && (physical_key == keyboard::key::Physical::Code(keyboard::key::Code::Comma)
            || matches!(key, keyboard::Key::Character(value) if value == ","))
    {
        return Some(Message::Navigate(Navigation::Settings));
    }
    Command::ALL
        .into_iter()
        .find(|command| {
            !bindings.conflict(*command)
                && shortcuts::matches(&bindings.binding(*command), key, physical_key, modifiers)
        })
        .and_then(command_message)
}

impl App {
    pub(super) fn panel_search_input(&self) -> Option<&'static str> {
        use crate::modules::ModuleId;
        let super::Panel::Module(id) = self.focused_panel else {
            return None;
        };
        if !self.module_open(id)
            || !self.panel_available(id)
            || self.navigation == Navigation::Settings
            || self.auth_dialog.is_some()
            || self.space_draft.is_some()
            || self.project_add.is_some()
            || self.text_search.project.is_some()
            || self.search_everywhere.dialog.is_some()
            || self.editor.actions.is_some()
            || self.editor.hierarchy.is_some()
            || self.editor.pending.is_some()
            || self.line_navigation.is_some()
            || self.files.operations.draft.is_some()
            || self.modules.git.git_actions.has_dialog()
        {
            return None;
        }
        match id {
            ModuleId::Git => Some("git-search"),
            ModuleId::Pipelines => Some("pipeline-search"),
            _ => None,
        }
    }

    pub(super) fn update_shortcuts(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Record(command) => {
                self.shortcuts.recording = Some(command);
                self.shortcuts.error = None;
            }
            Event::Cancel => self.shortcuts = State::default(),
            Event::Key(
                id,
                keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    repeat: false,
                    ..
                },
                status,
            ) => {
                let shift = matches!(key, keyboard::Key::Named(keyboard::key::Named::Shift));
                if !shift || status == Status::Captured {
                    self.shortcuts.last_shift = None;
                }
                let settings = self.windows.settings == Some(id)
                    || (self.window_id == Some(id) && self.navigation == Navigation::Settings);
                if settings
                    && self.settings_tab == SettingsTab::Shortcuts
                    && let Some(command) = self.shortcuts.recording
                {
                    if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                        self.shortcuts = State::default();
                        return Task::none();
                    }
                    if shortcuts::modifier(&key) {
                        return Task::none();
                    }
                    let result = shortcuts::binding(&key, physical_key, modifiers)
                        .ok_or(Rejection::Invalid)
                        .and_then(|binding| {
                            self.workspace
                                .preferences
                                .shortcuts
                                .assign(command, binding)
                        });
                    match result {
                        Ok(()) => {
                            self.shortcuts = State::default();
                            return self.save();
                        }
                        Err(reason) => {
                            self.shortcuts.error = Some(match reason {
                                Rejection::Invalid => Key::ShortcutInvalid,
                                Rejection::Conflict => Key::ShortcutConflict,
                            })
                        }
                    }
                    return Task::none();
                }
                if let Some(delta) = shortcuts::zoom_delta(&key, physical_key, modifiers) {
                    return self.update(Message::Zoom(delta));
                }
                if self.window_id == Some(id)
                    && (self.modules.docker.has_dialog()
                        || self.update_prompt_visible()
                        || self
                            .editor
                            .rename
                            .as_ref()
                            .is_some_and(|form| form.tab == self.preview().id)
                        || self
                            .editor
                            .menu
                            .as_ref()
                            .is_some_and(|menu| menu.tab == self.preview().id))
                {
                    return Task::none();
                }
                if status == Status::Captured {
                    return Task::none();
                }
                if shift {
                    let now = Instant::now();
                    let pressed_twice = self.shortcuts.last_shift.is_some_and(|previous| {
                        now.duration_since(previous) <= DOUBLE_PRESS_WINDOW
                    });
                    if pressed_twice {
                        self.shortcuts.last_shift = None;
                        if !settings && self.window_id == Some(id) {
                            let message = Message::SearchEverywhere(
                                search_everywhere::Event::Open(search_everywhere::Scope::All),
                            );
                            return self.update(Message::WindowShortcut(id, Box::new(message)));
                        }
                    } else {
                        self.shortcuts.last_shift = Some(now);
                    }
                }
                let message = key_message(
                    &key,
                    physical_key,
                    modifiers,
                    &self.workspace.preferences.shortcuts,
                );
                if let Some(message) = message {
                    return self.update(Message::WindowShortcut(id, Box::new(message)));
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
