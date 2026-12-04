//! Choose a language server edit for a diagnostic or selection.
use super::{App, Message, Target};
use crate::{
    domain::language::{Diagnostic, Position, Range},
    i18n::Key,
    infrastructure::{
        editor::workspace_edits::{self, Buffers, Direction, Plan},
        language_server::service::{
            Query,
            actions::{
                Choice, Edit, Followup, Request,
                command::{Proposal, Reply},
            },
        },
    },
};
use iced::{Task, futures::SinkExt, widget::text_editor};
use std::{path::PathBuf, sync::Arc, time::SystemTime};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub(crate) enum After {
    Command { tab: u64, command: Followup },
    Reply(Reply),
}

#[derive(Debug, Clone)]
pub(crate) enum Resolution {
    Edit(Arc<Plan>, Option<Followup>),
    Command(Followup),
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    AtCaret,
    ForProblem(u64, Arc<String>, Diagnostic),
    Listed(u64, Result<Vec<Choice>, Key>),
    Step(bool),
    Choose(u64, usize),
    Prepared(u64, Result<Resolution, Key>),
    ServerEdit(u64, Arc<String>, text_editor::Cursor, Arc<Plan>, Reply),
    Finished(bool),
    Apply(u64),
    Close,
}
pub(crate) fn message(event: Event) -> Message {
    Message::Editor(super::Event::Actions(event))
}

pub(crate) struct Browser {
    pub id: u64,
    session: u64,
    tab: u64,
    path: PathBuf,
    snapshot: Arc<String>,
    cursor: text_editor::Cursor,
    started: SystemTime,
    buffers: Buffers,
    token: CancellationToken,
    pub choices: Vec<Choice>,
    pub selected: usize,
    pub status: Option<Key>,
    pub preview: Option<Arc<Plan>>,
    followup: Option<After>,
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

impl App {
    pub(crate) fn can_request_code_actions(&self) -> bool {
        self.can_view_file_problems()
            && self
                .workspace
                .directory()
                .zip(self.preview().path.as_ref())
                .is_some_and(|(root, path)| path.starts_with(root))
            && self
                .current_diagnostic_report()
                .is_none_or(|r| r.navigation.actions)
    }

    pub(crate) fn problem_fixes_message(&self, diagnostic: &Diagnostic) -> Option<Message> {
        let report = self.current_diagnostic_report()?;
        (report.navigation.actions
            && self
                .workspace
                .directory()
                .zip(self.preview().path.as_ref())
                .is_some_and(|(root, path)| path.starts_with(root)))
        .then(|| {
            message(Event::ForProblem(
                report.tab,
                report.text.clone(),
                diagnostic.clone(),
            ))
        })
    }

    pub(in crate::app) fn dismiss_stale_code_actions(&mut self) {
        if self.editor.actions.as_ref().is_some_and(|a| {
            self.navigation != crate::app::Navigation::Files
                || a.session != self.editor.session_revision
                || a.tab != self.preview().id
                || self.preview().path.as_ref() != Some(&a.path)
                || self.editor_buffer().is_none_or(|b| {
                    !Arc::ptr_eq(&a.snapshot, &b.document.text) || a.cursor != b.content.cursor()
                })
        }) {
            self.editor.actions = None;
        }
    }

    fn start_code_actions(&mut self, problem: Option<Diagnostic>) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let Target::Local(path) = &buffer.target else {
            return Task::none();
        };
        if !path.starts_with(&root) || !self.handles_language_file(path) {
            return Task::none();
        }
        let cursor = buffer.content.cursor();
        let point = |p: text_editor::Position| {
            let line = buffer.content.line(p.line)?;
            Some(Position {
                line: p.line.try_into().ok()?,
                character: line
                    .text
                    .get(..p.column)?
                    .encode_utf16()
                    .count()
                    .try_into()
                    .ok()?,
            })
        };
        let range = match &problem {
            Some(problem) => problem.range,
            None => {
                let (Some(a), Some(b)) = (
                    point(cursor.position),
                    point(cursor.selection.unwrap_or(cursor.position)),
                ) else {
                    return Task::none();
                };
                if (a.line, a.character) <= (b.line, b.character) {
                    Range { start: a, end: b }
                } else {
                    Range { start: b, end: a }
                }
            }
        };
        let path = path.clone();
        let snapshot = buffer.document.text.clone();
        let token = CancellationToken::new();
        self.editor.next_token += 1;
        let id = self.editor.next_token;
        self.editor.actions = Some(Browser {
            id,
            session: self.editor.session_revision,
            tab: self.preview().id,
            path: path.clone(),
            snapshot: snapshot.clone(),
            cursor,
            started: SystemTime::now(),
            buffers: self.workspace_edit_buffers(),
            token: token.clone(),
            choices: vec![],
            selected: 0,
            status: Some(Key::Loading),
            preview: None,
            followup: None,
        });
        self.editor.menu = None;
        self.editor.documentation = None;
        self.editor.suggestions = None;
        self.editor.hierarchy = None;
        self.editor.definitions.clear();
        let service = self.editor.languages.clone();
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        Task::perform(
            async move {
                let mut service = tokio::select! { ()=token.cancelled()=> return Err(Key::EditorFixFailed), service=service.lock()=>service };
                service.configure(&configured);
                service.maintain(&root, buffers).await;
                let mut choices = Vec::new();
                let request = Request {
                    range,
                    problem: problem.as_ref(),
                    choices: &mut choices,
                };
                service
                    .request(
                        &root,
                        &path,
                        &snapshot,
                        range.start,
                        Query::Actions(request, token),
                    )
                    .await
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::Unsupported {
                            Key::CodeActionsEmpty
                        } else {
                            super::language_error(e)
                        }
                    })?;
                Ok(choices)
            },
            move |result| message(Event::Listed(id, result)),
        )
    }

    pub(super) fn finish_action_command(&self, after: Option<After>) -> Task<Message> {
        let Some(after) = after else {
            return Task::none();
        };
        let buffers = self.workspace_edit_buffers();
        let command = match after {
            After::Reply(reply) => {
                reply.finish(Some(buffers));
                return Task::none();
            }
            After::Command { tab, command } if tab == self.preview().id => command,
            After::Command { .. } => return Task::none(),
        };
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let Some(path) = self.preview().path.clone() else {
            return Task::none();
        };
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let cursor = buffer.content.cursor();
        let tab = self.preview().id;
        let revision = self.editor.session_revision;
        let service = self.editor.languages.clone();
        Task::run(
            iced::stream::channel(4, async move |mut output| {
                let scoped = |event| {
                    Message::Editor(super::Event::SessionResult(
                        revision,
                        Box::new(super::Event::Actions(event)),
                    ))
                };
                let Ok(mut lease) = service.lock().await.take_command(command, &root) else {
                    let _ = output.send(scoped(Event::Finished(false))).await;
                    return;
                };
                let (sender, mut proposals) = tokio::sync::mpsc::channel::<Proposal>(1);
                let receive = async {
                    while let Some(proposal) = proposals.recv().await {
                        let Proposal {
                            edit,
                            buffers,
                            started,
                            reply,
                        } = proposal;
                        let Some((snapshot, _)) = buffers.get(&path) else {
                            reply.finish(None);
                            continue;
                        };
                        let snapshot = snapshot.clone();
                        let directory = root.clone();
                        let plan = tokio::task::spawn_blocking(move || {
                            workspace_edits::prepare_action(&directory, &buffers, &edit, started)
                        })
                        .await;
                        let Ok(Ok(plan)) = plan else {
                            reply.finish(None);
                            continue;
                        };
                        if output
                            .send(scoped(Event::ServerEdit(
                                tab,
                                snapshot,
                                cursor,
                                Arc::new(plan),
                                reply,
                            )))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                };
                let (result, ()) = tokio::join!(lease.execute(buffers, sender), receive);
                service.lock().await.return_command(lease, result.is_ok());
                let _ = output.send(scoped(Event::Finished(result.is_ok()))).await;
            }),
            |message| message,
        )
    }

    fn install_action_edit(
        &mut self,
        tab: u64,
        plan: &Plan,
        after: Option<After>,
    ) -> Task<Message> {
        let file = &plan.files[0];
        let edit = self.update_editor(super::Event::Replace(tab, file.after.as_ref().clone()));
        if self
            .editor_buffer()
            .is_some_and(|b| b.document.text == file.after)
        {
            Task::batch([
                edit,
                self.finish_action_command(after),
                iced::widget::operation::focus(format!("text-editor-{tab}")),
            ])
        } else {
            if let Some(After::Reply(reply)) = after {
                reply.finish(None);
            }
            self.notifications.error(Key::EditorConflict, None);
            edit
        }
    }

    pub(super) fn update_code_actions(&mut self, event: Event) -> Task<Message> {
        self.dismiss_stale_code_actions();
        match event {
            Event::Finished(done) => {
                if !done {
                    self.notifications
                        .error(Key::CodeActionFollowupFailed, None);
                }
            }
            Event::AtCaret => return self.start_code_actions(None),
            Event::ForProblem(tab, snapshot, diagnostic) => {
                if self.current_diagnostic_report().is_some_and(|r| {
                    r.tab == tab
                        && Arc::ptr_eq(&r.text, &snapshot)
                        && r.diagnostics.contains(&diagnostic)
                }) {
                    return self.start_code_actions(Some(diagnostic));
                }
            }
            Event::Close => {
                if let Some(browser) = self.editor.actions.take()
                    && browser.tab == self.preview().id
                {
                    return iced::widget::operation::focus(format!("text-editor-{}", browser.tab));
                }
            }
            Event::Listed(id, result) => {
                if let Some(browser) = self.editor.actions.as_mut().filter(|a| a.id == id) {
                    match result {
                        Ok(choices) => {
                            browser.status = choices.is_empty().then_some(Key::CodeActionsEmpty);
                            browser.choices = choices;
                        }
                        Err(key) => browser.status = Some(key),
                    }
                }
            }
            Event::Step(forward) => {
                if let Some(b) =
                    self.editor.actions.as_mut().filter(|b| {
                        !b.choices.is_empty() && b.status.is_none() && b.preview.is_none()
                    })
                {
                    b.selected = if forward {
                        (b.selected + 1) % b.choices.len()
                    } else {
                        (b.selected + b.choices.len() - 1) % b.choices.len()
                    };
                    return iced::widget::operation::snap_to(
                        "code-action-choices",
                        iced::widget::operation::RelativeOffset {
                            x: None,
                            y: Some(
                                b.selected as f32 / b.choices.len().saturating_sub(1).max(1) as f32,
                            ),
                        },
                    );
                }
            }
            Event::Choose(id, i) => {
                let Some(b) = self
                    .editor
                    .actions
                    .as_mut()
                    .filter(|a| a.id == id && a.status.is_none() && a.preview.is_none())
                else {
                    return Task::none();
                };
                let Some(choice) = b.choices.get(i).cloned() else {
                    return Task::none();
                };
                let Some(root) = self.workspace.directory().cloned() else {
                    return Task::none();
                };
                b.selected = i;
                b.status = Some(Key::Loading);
                let token = b.token.clone();
                let started = b.started;
                let snapshots = b.buffers.clone();
                let service = self.editor.languages.clone();
                return Task::perform(
                    async move {
                        let (edit, followup) = service
                            .lock()
                            .await
                            .resolve_action(&choice, &token)
                            .await
                            .map_err(|error| match error.kind() {
                                std::io::ErrorKind::InvalidData
                                | std::io::ErrorKind::Interrupted => Key::EditorConflict,
                                _ => Key::EditorFixFailed,
                            })?;
                        let Some(edit) = edit else {
                            return followup
                                .map(Resolution::Command)
                                .ok_or(Key::EditorFixFailed);
                        };
                        tokio::task::spawn_blocking(move || {
                            match edit {
                                Edit::Workspace(raw) => workspace_edits::prepare_action(
                                    &root, &snapshots, &raw, started,
                                ),
                                Edit::TypeScriptFiles(files) => {
                                    workspace_edits::typescript::prepare(
                                        &root, &snapshots, &files, started,
                                    )
                                }
                            }
                            .map(Arc::new)
                        })
                        .await
                        .map_err(|_| Key::EditorFixFailed)?
                        .map_err(|e| match e {
                            crate::infrastructure::editor::Error::Access => Key::EditorFixFailed,
                            e => super::menu::workspace::error(e),
                        })
                        .map(|plan| Resolution::Edit(plan, followup))
                    },
                    move |result| message(Event::Prepared(id, result)),
                );
            }
            Event::Prepared(id, result) => {
                let Some(b) = self.editor.actions.as_mut().filter(|a| a.id == id) else {
                    return Task::none();
                };
                match result {
                    Ok(Resolution::Command(command)) => {
                        let tab = b.tab;
                        self.editor.actions = None;
                        return self.finish_action_command(Some(After::Command { tab, command }));
                    }
                    Ok(Resolution::Edit(plan, followup))
                        if plan.files.len() == 1
                            && plan.files[0].path == b.path
                            && plan.files[0].before == b.snapshot =>
                    {
                        let tab = b.tab;
                        self.editor.actions = None;
                        return self.install_action_edit(
                            tab,
                            &plan,
                            followup.map(|command| After::Command { tab, command }),
                        );
                    }
                    Ok(Resolution::Edit(plan, followup)) => {
                        b.status = None;
                        self.editor.renames.review = Default::default();
                        b.preview = Some(plan);
                        b.followup = followup.map(|command| After::Command {
                            tab: b.tab,
                            command,
                        });
                    }
                    Err(key) => b.status = Some(key),
                }
            }
            Event::ServerEdit(tab, snapshot, cursor, plan, reply) => {
                let Some(buffer) = self.editor_buffer() else {
                    reply.finish(None);
                    return Task::none();
                };
                if self.navigation != crate::app::Navigation::Files
                    || self.preview().id != tab
                    || !Arc::ptr_eq(&buffer.document.text, &snapshot)
                    || buffer.content.cursor() != cursor
                    || buffer.saving
                    || self.editor.renames.active.is_some()
                    || self.editor.actions.is_some()
                    || self.files.operations.busy
                    || self.editor.pending.is_some()
                {
                    reply.finish(None);
                    return Task::none();
                }
                let Target::Local(path) = &buffer.target else {
                    reply.finish(None);
                    return Task::none();
                };
                if plan.files.len() == 1
                    && &plan.files[0].path == path
                    && plan.files[0].before == snapshot
                {
                    return self.install_action_edit(tab, &plan, Some(After::Reply(reply)));
                }
                let path = path.clone();
                self.editor.next_token += 1;
                self.editor.renames.review = Default::default();
                self.editor.actions = Some(Browser {
                    id: self.editor.next_token,
                    session: self.editor.session_revision,
                    tab,
                    path,
                    snapshot,
                    cursor,
                    started: SystemTime::now(),
                    buffers: Buffers::new(),
                    token: CancellationToken::new(),
                    choices: Vec::new(),
                    selected: 0,
                    status: None,
                    preview: Some(plan),
                    followup: Some(After::Reply(reply)),
                });
            }
            Event::Apply(id) => {
                if self.editor.renames.active.is_some() {
                    self.editor.actions = None;
                    return Task::none();
                }
                if let Some(plan) = self
                    .editor
                    .actions
                    .as_mut()
                    .filter(|a| a.id == id)
                    .and_then(|b| b.preview.take())
                {
                    let followup = self
                        .editor
                        .actions
                        .take()
                        .and_then(|mut b| b.followup.take());
                    self.editor.next_token += 1;
                    let id = self.editor.next_token;
                    let commit = self.commit_rename(id, plan, Direction::Apply);
                    if self.editor.renames.active.is_some() {
                        self.editor.action_followup = followup.map(|command| (id, command));
                    }
                    return commit;
                }
            }
        }
        Task::none()
    }
}
