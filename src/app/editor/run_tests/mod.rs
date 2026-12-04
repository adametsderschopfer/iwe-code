//! Save local project drafts and run the selected test from the editor.
use super::{App, Message, Target};
use crate::{
    domain::language::Position,
    i18n::Key,
    infrastructure::language_server::run_tests::{self as runner, Mode, Report, Runner, Test},
};
use iced::Task;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) enum Event {
    AtCaret,
    OpenFailure,
    Again,
    ChooseMode(Option<Mode>),
    Stop,
    Close,
    Selected(u64, Result<Option<Arc<Test>>, Key>),
    Finished(u64, Result<Arc<Report>, Key>),
}

pub(crate) fn message(event: Event) -> Message {
    Message::Editor(super::Event::Tests(event))
}

#[derive(Debug)]
pub(crate) enum Phase {
    Saving,
    Selecting,
    Running,
    Stopping,
    Result(Arc<Report>),
    Error(Key),
    Stopped,
}

pub(crate) struct Session {
    pub phase: Phase,
    pub selected: Option<Arc<Test>>,
    pub mode: Option<Mode>,
    pub file: PathBuf,
    root: PathBuf,
    text: Arc<String>,
    cursor: Position,
    runner: Runner,
    generation: u64,
    id: u64,
    cancel: CancellationToken,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl App {
    pub(crate) fn can_run_test_at_caret(&self) -> bool {
        self.editor_buffer().is_some_and(|b| {
            matches!(&b.target, Target::Local(path) if self.workspace.directory().is_some_and(|r| path.starts_with(r))
                && runner::runner(&self.editor.packs, path, None).is_some())
        })
    }
    pub(crate) fn current_test(&self) -> Option<&Session> {
        self.editor.test.as_ref().filter(|session| {
            session.generation == self.generation
                && self.workspace.directory() == Some(&session.root)
        })
    }

    pub(super) fn test_save_result(&mut self, path: &Path, error: Option<Key>) -> Task<Message> {
        let Some(s) = self.current_test() else {
            return Task::none();
        };
        if !matches!(s.phase, Phase::Saving) || !path.starts_with(&s.root) {
            return Task::none();
        }
        if let Some(error) = error {
            self.editor.test.as_mut().unwrap().phase = Phase::Error(error);
            return Task::none();
        }
        self.prepare_test()
    }

    fn prepare_test(&mut self) -> Task<Message> {
        let Some(session) = self.current_test() else {
            return Task::none();
        };
        let root = session.root.clone();
        let file = session.file.clone();
        let saved = self.language_buffers();
        if saved
            .iter()
            .any(|(p, t)| p == &file && **t != *session.text)
        {
            self.editor.test.as_mut().unwrap().phase = Phase::Error(Key::TestSourceChanged);
            return Task::none();
        }
        let dirty: Vec<_> = self
            .tabs
            .files
            .iter()
            .filter_map(|tab| {
                let b = tab.editor.as_ref()?;
                (matches!(&b.target, Target::Local(path) if path.starts_with(&root))
                    && b.protected())
                .then_some((tab.id, b.saving))
            })
            .collect();
        if !dirty.is_empty() {
            self.editor.test.as_mut().unwrap().phase = Phase::Saving;
            let todo: Vec<_> = dirty
                .into_iter()
                .filter(|(_, saving)| !saving)
                .map(|(id, _)| self.save_editor(id))
                .collect();
            return Task::batch(todo);
        }
        if let Some(test) = session.selected.clone() {
            let selected = session
                .mode
                .and_then(|mode| test.choice(mode))
                .map(|choice| Arc::new(test.with_choice(choice)))
                .unwrap_or(test);
            return self.launch_test(selected);
        }
        let (cursor, text, runner, id, cancel) = (
            session.cursor,
            session.text.clone(),
            session.runner.clone(),
            session.id,
            session.cancel.clone(),
        );
        let service = self.editor.languages.clone();
        let configured = self.workspace.preferences.language_servers.clone();
        self.editor.test.as_mut().unwrap().phase = Phase::Selecting;
        Task::perform(
            async move {
                let mut svc = service.lock().await;
                svc.configure(&configured);
                svc.maintain(&root, saved).await;
                runner::discover(&mut svc, runner, &root, &file, text, cursor, cancel)
                    .await
                    .map(|s| s.map(Arc::new))
                    .map_err(super::language_error)
            },
            move |r| message(Event::Selected(id, r)),
        )
    }

    fn launch_test(&mut self, test: Arc<Test>) -> Task<Message> {
        let Some(s) = &mut self.editor.test else {
            return Task::none();
        };
        s.selected = Some(test.clone());
        s.phase = Phase::Running;
        let (id, cancel) = (s.id, s.cancel.clone());
        Task::perform(
            async move {
                runner::run(&test, cancel).await.map(Arc::new).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        Key::TestToolMissing
                    } else {
                        Key::TestRunUnavailable
                    }
                })
            },
            move |r| message(Event::Finished(id, r)),
        )
    }

    pub(super) fn update_project_tests(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::OpenFailure => {
                let Some(s) = self.current_test() else {
                    return Task::none();
                };
                if let Phase::Result(report) = &s.phase
                    && let Some((path, line)) = &report.failure
                    && path.starts_with(&s.root)
                {
                    return self.jump_to_symbol(
                        path.clone(),
                        Position {
                            line: *line,
                            character: 0,
                        },
                    );
                }
                Task::none()
            }
            Event::AtCaret => {
                let Some(root) = self.workspace.directory().cloned() else {
                    return Task::none();
                };
                let Some(b) = self.editor_buffer() else {
                    return Task::none();
                };
                let Target::Local(file) = &b.target else {
                    return Task::none();
                };
                let Some(runner) = runner::runner(
                    &self.editor.packs,
                    file,
                    self.workspace.preferences.build_selections.get(&root),
                )
                .filter(|_| file.starts_with(&root)) else {
                    return Task::none();
                };
                let caret = b.content.cursor().position;
                let Some(line) = b.content.line(caret.line) else {
                    return Task::none();
                };
                let Some(prefix) = line.text.get(..caret.column) else {
                    return Task::none();
                };
                let cursor = Position {
                    line: caret.line as u32,
                    character: prefix.encode_utf16().count() as u32,
                };
                let file = file.clone();
                let text = b.document.text.clone();
                self.editor.next_token += 1;
                self.editor.test = Some(Session {
                    root,
                    file,
                    runner,
                    text,
                    cursor,
                    id: self.editor.next_token,
                    generation: self.generation,
                    cancel: self.editor.session_cancel.child_token(),
                    selected: None,
                    mode: None,
                    phase: Phase::Saving,
                });
                self.prepare_test()
            }
            Event::Again | Event::ChooseMode(_) => {
                let Some(s) = self.current_test() else {
                    return Task::none();
                };
                if s.selected.is_none()
                    || matches!(
                        s.phase,
                        Phase::Running | Phase::Saving | Phase::Selecting | Phase::Stopping
                    )
                {
                    return Task::none();
                }
                let mode = if let Event::ChooseMode(requested) = event {
                    if requested
                        .is_some_and(|m| s.selected.as_ref().and_then(|t| t.choice(m)).is_none())
                    {
                        return Task::none();
                    }
                    requested
                } else {
                    s.mode
                };
                let saved = self
                    .language_buffers()
                    .into_iter()
                    .find(|(p, _)| p == &s.file)
                    .map(|(_, t)| t);
                self.editor.next_token += 1;
                let s = self.editor.test.as_mut().unwrap();
                s.mode = mode;
                if let Some(current) = saved {
                    s.text = current;
                }
                s.id = self.editor.next_token;
                s.cancel = self.editor.session_cancel.child_token();
                s.phase = Phase::Saving;
                self.prepare_test()
            }
            Event::Close => {
                self.editor.test = None;
                Task::none()
            }
            Event::Stop => {
                if let Some(s) = &mut self.editor.test {
                    s.cancel.cancel();
                    s.phase = if matches!(s.phase, Phase::Running | Phase::Stopping) {
                        Phase::Stopping
                    } else {
                        Phase::Stopped
                    };
                }
                Task::none()
            }
            Event::Selected(id, result) => {
                if !self
                    .current_test()
                    .is_some_and(|s| s.id == id && matches!(s.phase, Phase::Selecting))
                {
                    return Task::none();
                }
                match result {
                    Ok(Some(test)) => {
                        self.editor.test.as_mut().unwrap().selected = Some(test);
                        self.prepare_test()
                    }
                    other => {
                        self.editor.test.as_mut().unwrap().phase =
                            Phase::Error(other.err().unwrap_or(Key::TestNotFound));
                        Task::none()
                    }
                }
            }
            Event::Finished(id, result) => {
                if let Some(s) = &mut self.editor.test
                    && s.id == id
                    && matches!(s.phase, Phase::Running | Phase::Stopping)
                {
                    s.phase = match result {
                        Ok(r) => Phase::Result(r),
                        Err(e) => Phase::Error(e),
                    };
                }
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests;
