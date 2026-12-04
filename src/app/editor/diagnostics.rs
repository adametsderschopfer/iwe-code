//! Refresh diagnostics for the active local document.

use super::{Event, Target};
use crate::{
    app::{App, Message},
    domain::language::{Diagnostic, Language, Position},
};
use iced::{Subscription, Task};
use std::{path::Path, sync::Arc, time::Duration};

#[derive(Debug, Clone)]
pub(crate) struct Report {
    pub generation: u64,
    pub tab: u64,
    pub text: Arc<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub tokens: Option<Arc<crate::domain::language::semantic::Tokens>>,
    pub hints: Option<Arc<crate::domain::language::inlays::Hints>>,
    pub navigation: crate::infrastructure::language_server::service::NavigationSupport,
    pub failed: bool,
    pub issue: Option<crate::infrastructure::language_server::routing::SetupIssue>,
}

impl Report {
    pub(super) fn matches(&self, app: &App) -> bool {
        self.generation == app.generation
            && self.tab == app.preview().id
            && app
                .editor_buffer()
                .is_some_and(|buffer| buffer.document.text == self.text)
    }
}

impl App {
    pub(in crate::app) fn diagnostics_subscription(&self) -> Subscription<Message> {
        match self.diagnostics_interval() {
            Some(delay) => {
                iced::time::every(delay).map(|_| Message::Editor(Event::RefreshDiagnostics))
            }
            None => Subscription::none(),
        }
    }

    pub(in crate::app) fn retry_diagnostics_for(&mut self, language: Language) -> Task<Message> {
        use crate::infrastructure::language_server::routing::SetupIssue;

        let Some(report) = self
            .editor
            .diagnostics
            .as_ref()
            .filter(|report| report.failed && report.matches(self))
        else {
            return Task::none();
        };
        let provider = language.provider();
        match &report.issue {
            Some(SetupIssue::Program(missing)) if provider.program == Some(missing.as_str()) => {}
            None if self
                .preview()
                .path
                .as_deref()
                .and_then(Language::for_path)
                .is_some_and(|current| current.provider().id == provider.id) =>
            {
                self.editor.diagnostics = None;
            }
            _ => return Task::none(),
        }
        self.refresh_diagnostics()
    }

    pub(super) fn diagnostics_interval(&self) -> Option<Duration> {
        let normal = Duration::from_millis(800);
        if self.diagnostic_document().is_none() {
            return self.languages_need_maintenance().then_some(normal);
        }
        let failed = self
            .editor
            .diagnostics
            .as_ref()
            .is_some_and(|report| report.failed && report.matches(self));
        Some(if failed && !self.languages_need_maintenance() {
            Duration::from_secs(30)
        } else {
            normal
        })
    }

    pub(crate) fn can_view_file_problems(&self) -> bool {
        self.diagnostic_document().is_some()
    }

    pub(crate) fn current_diagnostic_report(&self) -> Option<&Report> {
        self.editor
            .diagnostics
            .as_ref()
            .filter(|report| report.matches(self))
    }

    pub(super) fn open_file_problem(
        &mut self,
        tab: u64,
        text: &Arc<String>,
        diagnostic: &Diagnostic,
    ) -> Task<Message> {
        if self.current_diagnostic_report().is_none_or(|report| {
            report.tab != tab
                || !Arc::ptr_eq(text, &report.text)
                || !report.diagnostics.contains(diagnostic)
        }) {
            return Task::none();
        }
        let Some((path, current)) = self.diagnostic_document() else {
            return Task::none();
        };
        if !Arc::ptr_eq(text, current)
            || crate::domain::language::byte_offset(current, diagnostic.range.start).is_none()
        {
            return Task::none();
        }
        self.jump_to_symbol(path.to_owned(), diagnostic.range.start)
    }

    fn diagnostic_document(&self) -> Option<(&Path, &Arc<String>)> {
        self.workspace.directory()?;
        let buffer = self.editor_buffer()?;
        let Target::Local(path) = &buffer.target else {
            return None;
        };
        let language = Language::for_path(path);
        if language == Some(Language::Env) || !self.handles_language_file(path) {
            return None;
        }
        Some((path, &buffer.document.text))
    }

    fn languages_need_maintenance(&self) -> bool {
        self.editor.languages.try_lock().is_ok_and(|service| {
            service.needs_maintenance(
                self.workspace.directory().map(|root| root.as_path()),
                |path| {
                    self.tabs.files.iter().any(|tab| {
                        tab.editor.as_ref().is_some_and(|buffer| {
                        matches!(&buffer.target, Target::Local(local) if local == path)
                    })
                    })
                },
            )
        })
    }

    pub(super) fn refresh_diagnostics(&mut self) -> Task<Message> {
        if self.editor.diagnostics_busy || self.editor.pending.is_some() {
            return Task::none();
        }
        let root = self.workspace.directory().cloned().unwrap_or_default();
        let Some((path, text)) = self.diagnostic_document() else {
            if !self.languages_need_maintenance() {
                return Task::none();
            }
            let buffers = self.language_buffers();
            let service = Arc::clone(&self.editor.languages);
            self.editor.diagnostics_busy = true;
            let revision = self.editor.session_revision;
            return Task::perform(
                async move { service.lock().await.maintain(&root, buffers).await },
                move |_| {
                    Message::Editor(Event::SessionResult(
                        revision,
                        Box::new(Event::LanguagesMaintained),
                    ))
                },
            );
        };
        let (path, text) = (path.to_owned(), Arc::clone(text));
        let buffers = self.language_buffers();
        let tab = self.preview().id;
        let generation = self.generation;
        let service = Arc::clone(&self.editor.languages);
        let session_revision = self.editor.session_revision;
        let configured = self.workspace.preferences.language_servers.clone();
        let hint_rows = (self.workspace.preferences.type_hints
            || self.workspace.preferences.parameter_hints)
            .then(|| {
                self.editor_buffer().unwrap().content.with_editor(|editor| {
                    let buffer = editor.buffer();
                    let first = buffer.scroll().line / 32 * 32;
                    let last = buffer
                        .layout_runs()
                        .last()
                        .map_or(first + 63, |run| run.line_i);
                    first..(last / 32 + 2) * 32
                })
            });
        self.editor.diagnostics_busy = true;
        Task::perform(
            async move {
                let mut service = service.lock().await;
                service.configure(&configured);
                service.maintain(&root, buffers).await;
                let result = service
                    .request(
                        &root,
                        &path,
                        &text,
                        Position {
                            line: 0,
                            character: 0,
                        },
                        "textDocument/diagnostic",
                    )
                    .await;
                let issue = service.setup_issue.clone();
                let failed = result.is_err();
                let diagnostics = result
                    .ok()
                    .and_then(|value| serde_json::from_value(value).ok())
                    .unwrap_or_default();
                let tokens = service.semantic_tokens(&root, &path, &text).await;
                let hints = match hint_rows {
                    Some(rows) => service.inlay_hints(&root, &path, &text, rows).await,
                    None => None,
                };
                let navigation = service.navigation_support(&root, &path);
                Report {
                    generation,
                    tab,
                    text,
                    diagnostics,
                    tokens,
                    hints,
                    navigation,
                    failed,
                    issue,
                }
            },
            move |report| {
                Message::Editor(Event::SessionResult(
                    session_revision,
                    Box::new(Event::Diagnostics(report)),
                ))
            },
        )
    }
}
