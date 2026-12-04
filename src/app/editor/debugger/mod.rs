//! Coordinate the active project's debugger and ignore obsolete session events.
use super::{App, Message, Target};
use crate::{
    domain::{
        debugger::{Adapter, Command, Configuration, Movement, Paused, ProjectAction, Update},
        language::Position,
    },
    i18n::Key,
    infrastructure::debugger as backend,
};
use iced::{Task, futures::stream};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Start,
    Project(ProjectAction),
    Completed(
        u64,
        Result<Arc<crate::infrastructure::language_server::run_tests::Report>, Key>,
    ),
    Choose(usize),
    EditConfig,
    OpenConfig(u64, Result<PathBuf, Key>),
    Loaded(u64, Result<Vec<Configuration>, Key>),
    Progress(u64, Update),
    End(u64, Result<(), Key>),
    Move(Movement),
    SelectFrame(usize),
    Expression(String),
    Evaluate,
    Stop,
    Close,
}
pub(crate) fn message(e: Event) -> Message {
    Message::Editor(super::Event::Debugger(e))
}
#[derive(Debug)]
pub(crate) enum Phase {
    Saving,
    Loading,
    Choosing,
    Starting,
    Running,
    Paused(Paused),
    Finished,
    Stopping,
    Stopped,
    Error(Key),
}
pub(crate) struct Session {
    pub project_action: Option<ProjectAction>,
    pub report: Option<Arc<crate::infrastructure::language_server::run_tests::Report>>,
    pub phase: Phase,
    pub configs: Vec<Configuration>,
    pub expression: String,
    watched: Option<String>,
    pub watch: Option<(String, Option<String>)>,
    pub verified: bool,
    pub paused_once: bool,
    pub name: String,
    pub file: PathBuf,
    pub line: u32,
    root: PathBuf,
    source: Arc<String>,
    adapter: Adapter,
    id: u64,
    generation: u64,
    commands: Option<mpsc::Sender<Command>>,
    cancel: CancellationToken,
}
impl Session {
    pub(crate) fn marks(&self, path: &Path) -> (Option<(u32, bool)>, Option<u32>) {
        if self.project_action.is_some()
            || !matches!(
                self.phase,
                Phase::Starting | Phase::Running | Phase::Paused(_)
            )
        {
            return (None, None);
        }
        let breakpoint = (path == self.file).then_some((self.line, self.verified));
        let execution = match &self.phase {
            Phase::Paused(p) => p
                .frames
                .get(p.selected)
                .and_then(|f| f.source.as_ref())
                .filter(|(file, _)| file == path)
                .map(|(_, line)| *line),
            _ => None,
        };
        (breakpoint, execution)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl App {
    pub(super) fn debug_adapter(&self, file: &Path) -> Option<Adapter> {
        self.editor
            .packs
            .iter()
            .filter(|p| p.enabled)
            .flat_map(|p| &p.profile.routes)
            .find_map(|r| {
                let language = r.language(file)?;
                let mut spec = r.debugger()?;
                if let Some(option) = r.build_option()
                    && let Some(names) = self
                        .workspace
                        .directory()
                        .and_then(|root| self.workspace.preferences.build_selections.get(root))
                        .and_then(|s| s.get(&option))
                    && !names.is_empty()
                {
                    use crate::domain::language::build_options::BuildOption;
                    match option {
                        BuildOption::GoBuildTags => {
                            let flag = format!("-tags={}", names.join(","));
                            spec.launch_defaults
                                .insert("buildFlags".into(), serde_json::json!(&flag));
                            spec.build_flags = vec![flag];
                        }
                        BuildOption::CargoFeatures => {
                            spec.build_flags = vec!["--features".into(), names.join(",")]
                        }
                    }
                }
                spec.languages.iter().any(|s| s == language).then_some(spec)
            })
    }

    pub(crate) fn can_debug(&self) -> bool {
        self.editor_buffer().is_some_and(|b|matches!(&b.target,Target::Local(f) if self.workspace.directory().is_some_and(|root|f.starts_with(root)) && self.debug_adapter(f).is_some()))
    }

    pub(crate) fn current_debugger(&self) -> Option<&Session> {
        self.editor.debugger.as_ref().filter(|s| {
            s.generation == self.generation && self.workspace.directory() == Some(&s.root)
        })
    }

    pub(super) fn debug_save_result(&mut self, path: &Path, error: Option<Key>) -> Task<Message> {
        let Some(s) = self.current_debugger() else {
            return Task::none();
        };
        if !matches!(s.phase, Phase::Saving) || !path.starts_with(&s.root) {
            return Task::none();
        }
        if let Some(e) = error {
            self.editor.debugger.as_mut().unwrap().phase = Phase::Error(e);
            return Task::none();
        }
        self.prepare_debugger()
    }

    fn prepare_debugger(&mut self) -> Task<Message> {
        let Some(s) = self.current_debugger() else {
            return Task::none();
        };
        let root = s.root.clone();
        let (id, adapter) = (s.id, s.adapter.id.clone());
        if self
            .language_buffers()
            .iter()
            .any(|(p, t)| p == &s.file && **t != *s.source)
        {
            self.editor.debugger.as_mut().unwrap().phase = Phase::Error(Key::DebugSourceChanged);
            return Task::none();
        }
        let dirty = self
            .tabs
            .files
            .iter()
            .filter_map(|tab| {
                let b = tab.editor.as_ref()?;
                (matches!(&b.target,Target::Local(p) if p.starts_with(&root)) && b.protected())
                    .then_some((tab.id, b.saving))
            })
            .collect::<Vec<_>>();
        if !dirty.is_empty() {
            return Task::batch(
                dirty
                    .into_iter()
                    .filter(|(_, saving)| !*saving)
                    .map(|(id, _)| self.save_editor(id))
                    .collect::<Vec<_>>(),
            );
        }
        self.editor.debugger.as_mut().unwrap().phase = Phase::Loading;
        Task::perform(
            async move {
                backend::configurations(&root, &adapter)
                    .await
                    .map_err(|_| Key::DebugConfigNeeded)
            },
            move |r| message(Event::Loaded(id, r)),
        )
    }

    pub(super) fn update_debugger(&mut self, e: Event) -> Task<Message> {
        if matches!(e, Event::Start | Event::Project(_)) {
            let Some(root) = self.workspace.directory().cloned() else {
                return Task::none();
            };
            let Some(b) = self.editor_buffer() else {
                return Task::none();
            };
            let Target::Local(file) = &b.target else {
                return Task::none();
            };
            let Some(adapter) = self.debug_adapter(file).filter(|_| file.starts_with(&root)) else {
                return Task::none();
            };
            let (file, line, source) = (
                file.clone(),
                b.content.cursor().position.line as u32,
                b.document.text.clone(),
            );
            self.editor.next_token += 1;
            self.editor.debugger = Some(Session {
                project_action: if let Event::Project(action) = e {
                    Some(action)
                } else {
                    None
                },
                report: None,
                phase: Phase::Saving,
                configs: vec![],
                expression: String::new(),
                watched: None,
                watch: None,
                verified: false,
                paused_once: false,
                name: String::new(),
                file,
                line,
                root,
                source,
                adapter,
                id: self.editor.next_token,
                generation: self.generation,
                commands: None,
                cancel: CancellationToken::new(),
            });
            return self.prepare_debugger();
        }
        let Some(s) = self.editor.debugger.as_mut() else {
            return Task::none();
        };
        if s.generation != self.generation || self.workspace.directory() != Some(&s.root) {
            return Task::none();
        }
        match e {
            Event::Loaded(id, r) if s.id == id && matches!(s.phase, Phase::Loading) => match r {
                Ok(configs) => {
                    s.configs = configs;
                    s.phase = Phase::Choosing;
                    if s.configs.len() == 1 {
                        return self.update_debugger(Event::Choose(0));
                    }
                }
                Err(e) => s.phase = Phase::Error(e),
            },
            Event::Choose(i) if matches!(s.phase, Phase::Choosing) => {
                let Some(config) = s.configs.get(i).cloned() else {
                    return Task::none();
                };
                let id = s.id;
                s.name = config.name.clone();
                let launch = backend::Launch {
                    root: s.root.clone(),
                    file: s.file.clone(),
                    line: s.line,
                    adapter: s.adapter.clone(),
                    config,
                };
                let cancel = s.cancel.clone();
                if let Some(action) = s.project_action {
                    s.phase = Phase::Running;
                    return Task::perform(
                        async move {
                            backend::run_project(launch, action, cancel)
                                .await
                                .map(Arc::new)
                                .map_err(|e| {
                                    if e.kind() == std::io::ErrorKind::InvalidInput {
                                        Key::DebugConfigNeeded
                                    } else {
                                        Key::ProjectCommandFailed
                                    }
                                })
                        },
                        move |r| message(Event::Completed(id, r)),
                    );
                }
                let (commands, rx) = mpsc::channel(8);
                let (updates, stream_rx) = mpsc::channel(16);
                s.commands = Some(commands);
                s.phase = Phase::Starting;
                return Task::batch([
                    Task::run(
                        stream::unfold(stream_rx, |mut rx| async move {
                            rx.recv().await.map(|v| (v, rx))
                        }),
                        move |u| message(Event::Progress(id, u)),
                    ),
                    Task::perform(
                        async move {
                            backend::run(launch, rx, updates, cancel)
                                .await
                                .map_err(|e| {
                                    if e.kind() == std::io::ErrorKind::NotFound {
                                        Key::DebugToolMissing
                                    } else {
                                        Key::DebugUnavailable
                                    }
                                })
                        },
                        move |r| message(Event::End(id, r)),
                    ),
                ]);
            }
            Event::Progress(id, u)
                if s.id == id
                    && !matches!(
                        s.phase,
                        Phase::Finished | Phase::Error(_) | Phase::Stopping | Phase::Stopped
                    ) =>
            {
                match u {
                    Update::Breakpoint(value) => s.verified = value,
                    Update::Watch(expression, value) => {
                        if matches!(s.phase, Phase::Paused(_))
                            && s.watched.as_ref() == Some(&expression)
                        {
                            s.watch = Some((expression, value));
                        }
                    }
                    Update::Running => {
                        s.watch = None;
                        s.phase = Phase::Running;
                    }
                    Update::Paused(p) => {
                        let location = p.frames.get(p.selected).and_then(|f| f.source.clone());
                        s.paused_once = true;
                        s.phase = Phase::Paused(p);
                        if let (Some(c), Some(expr)) = (&s.commands, &s.watched) {
                            let _ = c.try_send(Command::Evaluate(expr.clone()));
                        }
                        s.watch = None;
                        if let Some((file, line)) = location
                            && file.is_absolute()
                        {
                            return self.jump_to_symbol(file, Position { line, character: 0 });
                        }
                    }
                }
            }
            Event::Completed(id, result) if s.id == id && s.project_action.is_some() => {
                if s.cancel.is_cancelled() {
                    s.phase = Phase::Stopped;
                } else {
                    match result {
                        Ok(report) => {
                            s.report = Some(report);
                            s.phase = Phase::Finished;
                        }
                        Err(key) => s.phase = Phase::Error(key),
                    }
                }
            }
            Event::End(id, r) if s.id == id && !matches!(s.phase, Phase::Stopped) => {
                s.phase = if matches!(s.phase, Phase::Stopping) {
                    Phase::Stopped
                } else {
                    r.map_or_else(Phase::Error, |()| Phase::Finished)
                };
                s.commands = None;
            }
            Event::Move(m) if matches!(s.phase, Phase::Paused(_)) => {
                if s.commands
                    .as_ref()
                    .is_some_and(|c| c.try_send(Command::Move(m)).is_ok())
                {
                    s.phase = Phase::Running;
                    s.watch = None;
                }
            }
            Event::SelectFrame(i) if matches!(s.phase, Phase::Paused(_)) => {
                if let Some(c) = &s.commands {
                    let _ = c.try_send(Command::Frame(i));
                }
            }
            Event::Expression(text) => s.expression = text,
            Event::Evaluate
                if matches!(s.phase, Phase::Paused(_)) && !s.expression.trim().is_empty() =>
            {
                if let Some(c) = &s.commands
                    && c.try_send(Command::Evaluate(s.expression.clone())).is_ok()
                {
                    s.watched = Some(s.expression.clone());
                }
            }
            Event::EditConfig => {
                let root = s.root.clone();
                let id = s.id;
                let adapter = s.adapter.clone();
                return Task::perform(
                    async move {
                        backend::prepare_configuration_file(&root, &adapter)
                            .await
                            .map_err(|_| Key::DebugConfigNeeded)
                    },
                    move |r| message(Event::OpenConfig(id, r)),
                );
            }
            Event::OpenConfig(id, Ok(path)) if s.id == id => return self.open_file(path),
            Event::OpenConfig(id, Err(key)) if s.id == id => s.phase = Phase::Error(key),
            Event::Stop => {
                s.cancel.cancel();
                s.phase = if s.commands.take().is_some()
                    || s.project_action.is_some() && matches!(s.phase, Phase::Running)
                {
                    Phase::Stopping
                } else {
                    Phase::Stopped
                };
            }
            Event::Close => self.editor.debugger = None,
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
