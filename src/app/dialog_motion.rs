//! Keep dismissing dialogs mounted until their exit transition ends.

use super::{App, Message};
use crate::{
    modules,
    ui::{motion, theme},
};
use iced::Task;
use std::time::Instant;

#[derive(Default)]
pub(super) struct State {
    generation: u64,
    pending: Option<(Instant, Box<Message>)>,
}

impl App {
    pub(super) fn motion_presentation(&self) -> motion::Presentation {
        motion::Presentation {
            animate: self.animations_enabled(),
            dialog_closing: self.dialog_motion.pending.as_ref().map(|(start, _)| *start),
        }
    }

    pub(super) fn defer_dialog_dismissal(
        &mut self,
        message: Message,
    ) -> Result<Message, Task<Message>> {
        if let Message::FinishDialogDismissal(generation) = message {
            if self.dialog_motion.generation == generation
                && let Some((_, message)) = self.dialog_motion.pending.take()
            {
                return Ok(*message);
            }
            return Err(Task::none());
        }
        if self.window_id.is_none()
            || !self.animations_enabled()
            || !self.is_dialog_dismissal(&message)
        {
            return Ok(message);
        }
        if self.dialog_motion.pending.is_some() {
            return Err(Task::none());
        }
        self.dialog_motion.generation += 1;
        let generation = self.dialog_motion.generation;
        self.dialog_motion.pending = Some((Instant::now(), Box::new(message)));
        Err(Task::perform(
            async { tokio::time::sleep(theme::DIALOG_TRANSITION).await },
            move |_| Message::FinishDialogDismissal(generation),
        ))
    }

    fn is_dialog_dismissal(&self, message: &Message) -> bool {
        use super::modules::Event;
        use super::{
            auth, editor, explain, git_actions, line_navigation, project_add, search_everywhere,
            shortcuts, spaces, text_search, updates,
        };
        use modules::{deployment, docker, git};

        match message {
            Message::DismissDialog => {
                self.files.operations.draft.is_some()
                    || self.editor.pending.is_some()
                    || self.text_search.project.is_some()
                    || self.line_navigation.is_some()
                    || self.search_everywhere.dialog.is_some()
                    || self.project_add.is_some()
                    || self.space_draft.is_some()
                    || self.modules.git.git_actions.has_dialog()
            }
            Message::Space(spaces::Message::Cancel) => self.space_draft.is_some(),
            Message::Space(spaces::Message::Create) => {
                self.loaded
                    && !self.picking
                    && self
                        .space_draft
                        .as_ref()
                        .is_some_and(|draft| !draft.name.trim().is_empty())
            }
            Message::ProjectAdd(
                project_add::Message::Cancel | project_add::Message::Directories,
            ) => self
                .project_add
                .as_ref()
                .is_some_and(|draft| !draft.pending),
            Message::ProjectAdd(project_add::Message::Finished(request, Ok(_))) => {
                *request == self.space_request
                    && self.project_add.as_ref().is_some_and(|draft| draft.pending)
            }
            Message::Auth(auth::Message::Cancel) => self.auth_dialog.is_some(),
            Message::Explain(explain::Event::Cancel) => true,
            Message::GoToLine(line_navigation::Event::Cancel) => self.line_navigation.is_some(),
            Message::SearchEverywhere(
                search_everywhere::Event::Cancel | search_everywhere::Event::Selected,
            ) => self.search_everywhere.dialog.is_some(),
            Message::SearchEverywhere(search_everywhere::Event::Activate(index)) => self
                .search_everywhere
                .dialog
                .as_ref()
                .is_some_and(|dialog| *index < dialog.rows.len()),
            Message::TextSearch(text_search::Event::Close(true)) => {
                self.text_search.project.is_some()
            }
            Message::Shortcut(shortcuts::Event::Cancel) => self.shortcuts.recording.is_some(),
            Message::Update(updates::Event::DismissDialog | updates::Event::DismissNotes) => true,
            Message::Editor(editor::Event::Cancel) => self.editor.pending.is_some(),
            Message::Editor(editor::Event::Menu(editor::menu::Event::RenameCancel)) => {
                self.editor.rename.is_some() || self.editor.renames.preview.is_some()
            }
            Message::Git(git_actions::Message::Close)
            | Message::Module(Event::Git(git::Event::Git(git_actions::Message::Close))) => {
                self.modules.git.git_actions.has_dialog()
            }
            Message::Module(Event::Docker(
                docker::Event::Dismiss | docker::Event::Registry(docker::registry::Event::Cancel),
            )) => self.modules.docker.has_dialog(),
            Message::Module(Event::Deployment(deployment::Event::CloseDialog)) => {
                self.modules.deployment.has_dialog()
            }
            Message::WindowShortcut(id, command) if self.windows.is_deployment(*id) => {
                matches!(**command, Message::DismissDialog) && self.modules.deployment.has_dialog()
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
