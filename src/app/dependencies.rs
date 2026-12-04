//! Browse the resolved dependencies of the active workspace member.

pub(crate) mod management;
use super::{App, Message};
use crate::{
    domain::{
        Failure,
        language::{
            Position,
            dependencies::{Graph, Target},
        },
        workspace::FilePanel,
    },
    infrastructure::language_server::{dependencies, routing::Installed},
};
use iced::Task;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Weak},
};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(crate) struct State {
    root: Option<PathBuf>,
    packs: Weak<Vec<Installed>>,
    cancel: CancellationToken,
    request: u64,
    file: Option<PathBuf>,
    reader: Option<dependencies::Reader>,
    panel_target: Option<PathBuf>,
    pub graph: Option<Arc<Graph>>,
    pub loading: bool,
    pub error: Option<Failure>,
    pub member: Option<String>,
    pub selected: Option<String>,
    pub query: String,
    pub shown: usize,
    pub parents: BTreeMap<String, String>,
    lookup_sequence: u64,
    lookup: Option<(u64, CancellationToken)>,
    paths: Option<Vec<PathBuf>>,
    pub candidates: Option<Vec<String>>,
}

impl State {
    pub(super) fn file_saved(&mut self, path: &std::path::Path) {
        let affected = self.graph.as_ref().is_some_and(|graph| {
            graph.packages.values().any(|p| {
                p.manifest.as_deref() == Some(path)
                    || p.locked.as_ref().is_some_and(|target| target.path == path)
            })
        });
        let marker = self
            .root
            .as_ref()
            .is_some_and(|root| path.starts_with(root))
            && self.packs.upgrade().is_some_and(|packs| {
                packs
                    .iter()
                    .filter(|p| p.enabled)
                    .flat_map(|p| &p.profile.routes)
                    .filter_map(|r| r.project_model())
                    .any(|(files, _)| {
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| files.contains(&n))
                    })
            });
        if affected || marker {
            self.root = None;
        }
    }
    fn cancel_lookup(&mut self) {
        if let Some((_, token)) = self.lookup.take() {
            token.cancel();
        }
        self.paths = None;
        self.candidates = None;
    }
    fn select_package(&mut self, id: String) {
        self.cancel_lookup();
        if self.member.is_none() && self.graph.as_ref().is_some_and(|g| g.members.contains(&id)) {
            self.choose_member(id);
        } else {
            self.selected = Some(id);
            self.query.clear();
        }
    }
    fn match_paths(&mut self) {
        let Some(graph) = self.graph.as_ref() else {
            return;
        };
        let Some(paths) = self.paths.take() else {
            return;
        };
        let mut ids: Vec<_> = paths
            .iter()
            .flat_map(|path| graph.packages_for(path))
            .map(str::to_owned)
            .collect();
        ids.sort();
        ids.dedup();
        if ids.len() == 1 {
            self.select_package(ids.pop().expect("one package"));
        } else {
            self.candidates = Some(ids);
        }
    }
    fn choose_member(&mut self, id: String) {
        if let Some(graph) = &self.graph
            && graph.members.contains(&id)
        {
            self.parents = graph
                .parents(&id)
                .into_iter()
                .map(|(child, parent)| (child.to_owned(), parent.to_owned()))
                .collect();
            self.member = Some(id.clone());
            self.selected = Some(id);
            self.query.clear();
        }
    }
    pub(crate) fn results(&self) -> Vec<&str> {
        let Some(graph) = &self.graph else {
            return vec![];
        };
        let term = self.query.to_lowercase();
        let mut ids: Vec<_> = graph
            .packages
            .iter()
            .filter(|(id, p)| {
                (self.member.is_none()
                    || self.member.as_ref() == Some(id)
                    || p.origin == crate::domain::language::dependencies::Origin::Standard
                    || self.parents.contains_key(*id))
                    && (p.name.to_lowercase().contains(&term) || p.version.contains(&term))
            })
            .map(|(id, _)| id.as_str())
            .collect();
        ids.sort_by_key(|id| (&graph.packages[*id].name, &graph.packages[*id].version));
        ids
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Manage(management::Event),
    Focus(iced::widget::Id),
    Refresh,
    AtCaret,
    Located(u64, Vec<PathBuf>),
    Loaded(u64, PathBuf, Result<Option<dependencies::Model>, Failure>),
    Members,
    Member(String),
    Select(String),
    Search(String),
    More,
    FirstResult,
    Open(Target),
    Archive(String),
    Extracted(u64, String, Result<PathBuf, Failure>),
}

impl App {
    pub(super) fn sync_dependencies(&mut self, task: Task<Message>) -> Task<Message> {
        let root = self.workspace.directory().cloned();
        let visible =
            self.file_panel == FilePanel::Dependencies && self.file_panel_visible && root.is_some();
        self.reconcile_dependency_operation(visible);
        if !visible {
            if self.dependencies.root.take().is_some() {
                self.dependencies.cancel.cancel();
                self.dependencies.cancel_lookup();
                self.dependencies.request += 1;
                self.dependencies.graph = None;
                self.dependencies.parents.clear();
            }
            return task;
        }
        let root = root.expect("visible project");
        let file = self.preview().path.clone().unwrap_or_else(|| root.clone());
        let packs = &self.editor.packs;
        let state = &mut self.dependencies;
        let same = state.root.as_ref() == Some(&root) && state.packs.ptr_eq(&Arc::downgrade(packs));
        if same
            && (state.file.as_ref() == Some(&file)
                || state.panel_target.as_ref() == Some(&file)
                || !file.starts_with(&root))
        {
            return task;
        }
        state.cancel.cancel();
        state.cancel_lookup();
        let request = state.request + 1;
        let cache = same
            .then(|| {
                Some(dependencies::Model {
                    reader: state.reader.clone()?,
                    graph: state.graph.clone()?,
                })
            })
            .flatten();
        let previous = same.then(|| {
            (
                state.member.take(),
                state.selected.take(),
                std::mem::take(&mut state.parents),
            )
        });
        *state = State {
            root: Some(root.clone()),
            file: Some(file.clone()),
            request,
            lookup_sequence: state.lookup_sequence,
            packs: Arc::downgrade(packs),
            loading: true,
            ..Default::default()
        };
        if let Some((member, selected, parents)) = previous {
            state.member = member;
            state.selected = selected;
            state.parents = parents;
        }
        let cancel = state.cancel.clone();
        let packs = Arc::clone(packs);
        let configured = self.workspace.preferences.language_servers.clone();
        let features = self
            .workspace
            .preferences
            .build_selections
            .get(&root)
            .and_then(|s| {
                s.get(&crate::domain::language::build_options::BuildOption::CargoFeatures)
            })
            .cloned()
            .unwrap_or_default();
        let selected = file.clone();
        Task::batch([
            task,
            Task::perform(
                async move {
                    tokio::select! {
                        () = cancel.cancelled() => Ok(None),
                        graph = dependencies::read(&root,&file,&packs,cache,&configured,&features) => graph,
                    }
                },
                move |result| {
                    Message::Dependencies(Event::Loaded(request, selected.clone(), result))
                },
            ),
        ])
    }
    pub(super) fn update_dependencies(&mut self, event: Event) -> Task<Message> {
        let state = &mut self.dependencies;
        match event {
            Event::Focus(id) => return iced::widget::operation::focus(id),
            Event::Manage(event) => return self.manage_dependency(event),
            Event::AtCaret => {
                let open = self.update(Message::SelectFilePanel(FilePanel::Dependencies));
                self.dependencies.cancel_lookup();
                self.dependencies.lookup_sequence =
                    self.dependencies.lookup_sequence.wrapping_add(1);
                let id = self.dependencies.lookup_sequence;
                let cancel = self.dependencies.cancel.child_token();
                self.dependencies.lookup = Some((id, cancel.clone()));
                return Task::batch([open, self.request_dependency_at_caret(id, cancel)]);
            }
            Event::Located(id, paths) => {
                if state
                    .lookup
                    .as_ref()
                    .is_some_and(|(active, _)| *active == id)
                {
                    state.lookup = None;
                    state.paths = Some(paths);
                    state.match_paths();
                }
            }
            Event::Refresh => {
                state.root = None;
            }
            Event::Loaded(request, file, result) if request == state.request => {
                state.loading = false;
                match result {
                    Ok(model) => {
                        state.reader = model.as_ref().map(|m| m.reader.clone());
                        state.graph = model.map(|m| m.graph);
                        let member = state
                            .graph
                            .as_ref()
                            .and_then(|g| {
                                self.dependency_operation
                                    .restore_member
                                    .take()
                                    .as_deref()
                                    .and_then(|manifest| g.member_for(manifest))
                                    .or_else(|| g.member_for(&file))
                                    .or_else(|| {
                                        (g.members.len() == 1).then(|| g.members[0].as_str())
                                    })
                            })
                            .map(str::to_owned);
                        if let Some(id) = member
                            && (state.member.as_ref() != Some(&id)
                                || !state.selected.as_ref().is_some_and(|chosen| {
                                    state
                                        .graph
                                        .as_ref()
                                        .is_some_and(|g| g.packages.contains_key(chosen))
                                }))
                        {
                            state.choose_member(id);
                        } else if state.member.as_ref().is_some_and(|id| {
                            !state
                                .graph
                                .as_ref()
                                .is_some_and(|graph| graph.members.contains(id))
                        }) {
                            state.member = None;
                            state.selected = None;
                            state.parents.clear();
                        }
                        state.match_paths();
                        if state.graph.is_some() && self.dependency_operation.session.is_none() {
                            return iced::widget::operation::focus("dependency-search");
                        }
                    }
                    Err(err) => state.error = Some(err),
                }
            }
            Event::Loaded(..) => {}
            Event::Members => {
                state.cancel_lookup();
                state.member = None;
                state.selected = None;
                state.parents.clear();
                state.query.clear();
                return iced::widget::operation::focus("dependency-search");
            }
            Event::Member(id) => {
                state.cancel_lookup();
                state.choose_member(id);
                return iced::widget::operation::focus("dependency-search");
            }
            Event::Select(id)
                if state
                    .graph
                    .as_ref()
                    .is_some_and(|g| g.packages.contains_key(&id)) =>
            {
                state.select_package(id);
                return iced::widget::operation::focus("dependency-search");
            }
            Event::Select(_) => {}
            Event::Search(query) => {
                state.cancel_lookup();
                state.query = query.chars().take(200).collect();
                state.shown = 100;
            }
            Event::More => state.shown = state.shown.saturating_add(100),
            Event::FirstResult if !state.query.is_empty() => {
                if let Some(id) = state.results().first().map(|id| id.to_string()) {
                    state.select_package(id);
                }
            }
            Event::FirstResult => {}
            Event::Archive(id) if state.selected.as_ref() == Some(&id) => {
                let Some(reader) = state.reader.clone() else {
                    return Task::none();
                };
                let Some(archive) = state
                    .graph
                    .as_ref()
                    .and_then(|g| g.packages.get(&id))
                    .and_then(|p| p.archive.clone())
                else {
                    return Task::none();
                };
                let request = state.request;
                return Task::perform(
                    dependencies::archive_source(reader, archive),
                    move |outcome| {
                        Message::Dependencies(Event::Extracted(request, id.clone(), outcome))
                    },
                );
            }
            Event::Extracted(request, id, result)
                if request == state.request && state.selected.as_ref() == Some(&id) =>
            {
                match result {
                    Ok(path) => {
                        return self.update_dependencies(Event::Open(Target {
                            path,
                            line: 0,
                            character: 0,
                        }));
                    }
                    Err(_) => self
                        .notifications
                        .error(crate::i18n::Key::DependencyArchiveError, None),
                }
            }
            Event::Archive(_) | Event::Extracted(..) => {}
            Event::Open(target) => {
                state.panel_target = Some(target.path.clone());
                return self.jump_to_symbol(
                    target.path,
                    Position {
                        line: target.line,
                        character: target.character,
                    },
                );
            }
        }
        Task::none()
    }
}
