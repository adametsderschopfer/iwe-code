//! Keep package changes bound to the chosen workspace member and an explicit confirmation.
#[cfg(test)]
mod tests;
use super::{App, Message};
use crate::{
    domain::{Failure, language::dependencies::Kind},
    i18n::Key,
    infrastructure::language_server::dependencies::{
        Reader,
        management::{self, Action, Plan, Report, Request},
    },
};
use iced::Task;
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub(crate) struct State {
    next: u64,
    pub session: Option<Session>,
    pub(super) restore_member: Option<PathBuf>,
}
pub(crate) struct Session {
    id: u64,
    root: PathBuf,
    member_id: String,
    manifest: PathBuf,
    reader: Reader,
    pub member_name: String,
    pub shown: usize,
    pub request: Request,
    pub phase: Phase,
    pub error: Option<Key>,
}
pub(crate) enum Phase {
    Input,
    Preparing,
    Review(Arc<Plan>),
    Running(Arc<Plan>),
    Finished(Arc<Plan>, Arc<Report>),
}
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Start(Action, Option<usize>),
    Name(String),
    Version(String),
    Prepare,
    Prepared(u64, Result<Arc<Plan>, Failure>),
    Confirm,
    Finished(u64, Arc<Report>),
    Close,
    More,
}

fn notification(event: Event) -> Message {
    Message::Dependencies(super::Event::Manage(event))
}

impl App {
    pub(super) fn reconcile_dependency_operation(&mut self, visible: bool) {
        let state = &mut self.dependency_operation;
        if let Some(s) = &state.session {
            let same_root = self.workspace.directory() == Some(&s.root);
            if !same_root {
                state.restore_member = None;
            }
            let pending = !matches!(s.phase, Phase::Finished(..) | Phase::Running(_));
            if !matches!(s.phase, Phase::Running(_))
                && (!same_root
                    || pending
                        && (!visible
                            || self.dependencies.root.as_ref() != Some(&s.root)
                            || self.dependencies.member.as_ref() != Some(&s.member_id)
                            || self.dependencies.reader.as_ref() != Some(&s.reader)
                            || !self
                                .dependencies
                                .packs
                                .ptr_eq(&Arc::downgrade(&self.editor.packs))))
            {
                state.session = None;
            }
        }
    }

    pub(crate) fn dependency_session(&self) -> Option<&Session> {
        self.dependency_operation
            .session
            .as_ref()
            .filter(|s| self.workspace.directory() == Some(&s.root))
    }

    pub(super) fn manage_dependency(&mut self, event: Event) -> Task<Message> {
        if let Event::Start(action, index) = event {
            if self
                .dependency_operation
                .session
                .as_ref()
                .is_some_and(|s| matches!(s.phase, Phase::Running(_)))
            {
                return Task::none();
            }
            let state = &self.dependencies;
            let (Some(root), Some(graph), Some(member_id), Some(reader)) = (
                state.root.clone(),
                state.graph.as_ref(),
                state.member.as_ref(),
                state.reader.clone(),
            ) else {
                return Task::none();
            };
            if !graph.manages_dependencies || !graph.members.contains(member_id) {
                return Task::none();
            }
            let member = &graph.packages[member_id];
            let Some(manifest) = member.manifest.clone().filter(|p| p.starts_with(&root)) else {
                return Task::none();
            };
            let mut request = Request {
                action,
                name: String::new(),
                version: String::new(),
                alias: String::new(),
                kind: String::new(),
                platform: None,
                resolved: String::new(),
            };
            if action != Action::Add {
                let Some(edge) = index
                    .and_then(|i| member.dependencies.get(i))
                    .filter(|e| e.declared())
                else {
                    return Task::none();
                };
                let package = &graph.packages[&edge.package];
                request.name = package.name.clone();
                request.resolved = package.version.clone();
                request.alias = edge.alias.clone();
                request.platform = edge.platform.clone();
                request.kind = match edge.kind {
                    Kind::Normal => "normal",
                    Kind::Dev => "dev",
                    Kind::Build => "build",
                    Kind::Peer => "peer",
                    Kind::Test => "test",
                }
                .into();
            }
            self.dependency_operation.next += 1;
            self.dependency_operation.session = Some(Session {
                id: self.dependency_operation.next,
                root,
                member_id: member_id.clone(),
                manifest,
                reader,
                member_name: member.name.clone(),
                shown: 16,
                request,
                phase: Phase::Input,
                error: None,
            });
            if action == Action::Remove {
                return self.manage_dependency(Event::Prepare);
            }
            return iced::widget::operation::focus(if action == Action::Add {
                "dependency-name"
            } else {
                "dependency-version"
            });
        }
        let Some(s) = self.dependency_operation.session.as_mut() else {
            return Task::none();
        };
        let id = s.id;
        match event {
            Event::Name(text)
                if matches!(s.phase, Phase::Input) && s.request.action == Action::Add =>
            {
                s.request.name = text.chars().take(256).collect();
                s.error = None;
            }
            Event::Version(text) if matches!(s.phase, Phase::Input) => {
                s.request.version = text.chars().take(192).collect();
                s.error = None;
            }
            Event::Prepare
                if matches!(s.phase, Phase::Input) && !s.request.name.trim().is_empty() =>
            {
                s.phase = Phase::Preparing;
                s.error = None;
                let (reader, root, manifest, request) = (
                    s.reader.clone(),
                    s.root.clone(),
                    s.manifest.clone(),
                    s.request.clone(),
                );
                return Task::perform(
                    async move { management::prepare(&reader, &root, &manifest, request).await },
                    move |result| notification(Event::Prepared(id, result)),
                );
            }
            Event::Prepared(seq, result) if seq == id && matches!(s.phase, Phase::Preparing) => {
                match result {
                    Ok(plan) => {
                        s.phase = Phase::Review(plan);
                        return iced::widget::operation::focus("dependency-operation-close");
                    }
                    Err(_) => {
                        s.phase = Phase::Input;
                        s.error = Some(Key::DependencyPlanError);
                    }
                }
            }
            Event::Confirm => {
                let Phase::Review(plan) = &s.phase else {
                    return Task::none();
                };
                if self.workspace.directory() != Some(&s.root)
                    || self.dependencies.reader.as_ref() != Some(&s.reader)
                    || self.dependencies.member.as_ref() != Some(&s.member_id)
                {
                    return Task::none();
                }
                if self.tabs.files.iter().any(|t| {
                    t.path.as_ref().is_some_and(|p| plan.files().contains(p))
                        && t.editor.as_ref().is_some_and(|b| b.protected())
                }) {
                    s.error = Some(Key::DependencySaveFirst);
                    return Task::none();
                }
                let plan = Arc::clone(plan);
                s.phase = Phase::Running(Arc::clone(&plan));
                s.error = None;
                return Task::perform(management::apply(plan), move |report| {
                    notification(Event::Finished(id, Arc::new(report)))
                });
            }
            Event::Finished(seq, report) if seq == id => {
                let Phase::Running(plan) = &s.phase else {
                    return Task::none();
                };
                if self.workspace.directory() == Some(&s.root) {
                    self.dependency_operation.restore_member = Some(s.manifest.clone());
                    self.dependencies.root = None;
                }
                s.shown = 16;
                s.phase = Phase::Finished(plan.clone(), report);
                return Task::batch([
                    self.refresh_preview(),
                    iced::widget::operation::focus("dependency-operation-close"),
                ]);
            }
            Event::More => s.shown = s.shown.saturating_add(32),
            Event::Close if !matches!(s.phase, Phase::Running(_)) => {
                self.dependency_operation.session = None;
                return iced::widget::operation::focus("dependency-search");
            }
            _ => {}
        }
        Task::none()
    }
}
