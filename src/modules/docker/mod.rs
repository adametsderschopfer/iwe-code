//! Coordinate Docker connections, resource lists and explicit operations.

mod adapter;
mod compose;
mod container;
mod graph;
mod model;
mod output;
pub(crate) mod registry;
mod relations;
mod view;
use crate::i18n::Key;
use adapter::Error;
use iced::{Point, Task};
use model::{Action, Filter, Item, Kind};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};
pub(crate) use view::{overlay, panel};

const PAGE: usize = 40;

#[derive(Debug)]
pub(crate) struct Output {
    text: String,
    offsets: Vec<usize>,
}
impl Output {
    fn new(text: String) -> Self {
        let mut offsets = vec![0];
        let mut lines = 0;
        let mut start = 0;
        for (byte, ch) in text.char_indices() {
            if byte - start >= 32 * 1024 || lines == 100 {
                offsets.push(byte);
                start = byte;
                lines = 0;
            }
            lines += usize::from(ch == '\n');
        }
        Self { text, offsets }
    }
    fn page(&self, index: usize) -> Option<&str> {
        let start = *self.offsets.get(index)?;
        Some(
            &self.text[start
                ..self
                    .offsets
                    .get(index + 1)
                    .copied()
                    .unwrap_or(self.text.len())],
        )
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Registry(registry::Event),
    PublishImage,
    Refresh,
    Tick,
    Connections,
    Connected(u64, Result<(Vec<String>, String), Error>),
    Context(String),
    Kind(Kind),
    Listed(u64, Result<Arc<Vec<Item>>, Error>),
    Search(String),
    Filter(Filter),
    ClearFilters,
    ScrollList(f32),
    Focus(iced::widget::Id),
    MoreRows(Kind, usize),
    Select(String),
    BackToList,
    ResizeProperties(f32),
    ShowRunning(bool),
    RunningLoaded(u64, Result<Arc<Vec<relations::Running>>, Error>),
    MoreRunningRows(usize),
    ProjectGraph(String),
    GraphLoaded(u64, Result<Arc<graph::Data>, Error>),
    Diagram(graph::Interaction),
    OpenNode(graph::Id),
    OpenImage,
    OpenContainer(String),
    Linked(u64, Kind, Result<(Arc<Vec<Item>>, String), Error>),
    Menu(String, Point),
    MoveMenu(bool),
    ActivateMenu,
    Dismiss,
    Act(Action),
    RowAction(String, Action),
    ServicesLoaded(u64, Result<Arc<Vec<compose::Service>>, Error>),
    ToggleService(String),
    ServiceLogs(String, Option<String>),
    Value(String),
    Extra(String),
    ContainerField(container::Field, String),
    Browse,
    Picked(u64, Option<String>),
    Submit,
    Finished(u64, Action, Result<(), Error>),
    OutputLoaded(u64, Result<Arc<Output>, Error>),
    Shell(u64),
    Hide,
    OutputPage(bool),
}

struct Draft {
    action: Action,
    value: String,
    extra: String,
    target: Option<String>,
    container: container::Options,
}

#[derive(Default)]
struct Services {
    request: u64,
    loading: Option<iced::task::Handle>,
    result: Option<Result<Arc<Vec<compose::Service>>, Error>>,
    expanded: BTreeSet<String>,
}

struct RowOperation {
    target: String,
    action: Action,
    failed: bool,
}

impl Draft {
    fn arguments(&self, kind: Kind, selected: Option<&Item>) -> Option<Vec<String>> {
        if kind == Kind::Containers && self.action == Action::Create {
            return self
                .container
                .arguments(self.value.trim(), self.extra.trim());
        }
        model::arguments(kind, self.action, selected, &self.value, &self.extra)
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub open: bool,
    pub registry_open: bool,
    pub registry: registry::State,
    pub profiles: Vec<crate::domain::images::Registry>,
    request: u64,
    contexts: Vec<String>,
    context: Option<String>,
    kind: Kind,
    items: Arc<Vec<Item>>,
    inventories: BTreeMap<Kind, Arc<Vec<Item>>>,
    inventory_request: Option<u64>,
    filtered: Vec<usize>,
    query: String,
    filter: Filter,
    extra_batches: usize,
    list_scroll: f32,
    properties_width: Option<f32>,
    project_graph: Option<graph::Project>,
    show_running: bool,
    running: Option<Arc<Vec<relations::Running>>>,
    running_batches: usize,
    selected: Option<String>,
    menu: Option<(String, Point)>,
    menu_index: Option<usize>,
    draft: Option<Draft>,
    pending_form: Option<Draft>,
    started: Option<std::time::Instant>,
    busy: Option<Key>,
    error: Option<Error>,
    connection_error: Option<Error>,
    connected: bool,
    output: Option<output::Dialog>,
    completed: Option<Action>,
    services: Services,
    row_operation: Option<RowOperation>,
}

impl State {
    pub(crate) fn refresh_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(if self.busy.is_some() || self.loading_inventory() {
            1
        } else if self.project_graph.is_some() {
            60
        } else {
            12
        })
    }
    pub(crate) fn has_dialog(&self) -> bool {
        self.open
            && (self.draft.is_some()
                || self.project_graph.is_some()
                || self.output.is_some()
                || (self.registry_open && self.registry.editor().is_some()))
    }
    pub(crate) fn reset(&mut self) {
        self.registry.reset();
        *self = Self {
            registry: std::mem::take(&mut self.registry),
            request: self.request + 1,
            services: Services {
                request: self.services.request + 1,
                ..Services::default()
            },
            ..Default::default()
        };
    }
    pub(crate) fn take_shell(&mut self, request: u64) -> Option<(String, Vec<String>)> {
        if !self.open || self.request != request || self.busy.is_some() {
            return None;
        }
        let draft = self
            .draft
            .as_ref()
            .filter(|d| d.action == Action::Terminal)?;
        let container = self.find(draft.target.as_deref())?;
        let name = container.name.clone();
        let mut args = vec!["--context".into(), self.context.clone()?];
        args.extend(draft.arguments(self.kind, Some(container))?);
        self.draft = None;
        Some((name, args))
    }
    pub(crate) fn needs_connection(&self) -> bool {
        self.context.is_none() && self.busy.is_none()
    }
    fn selected(&self) -> Option<&Item> {
        self.find(self.selected.as_deref())
    }
    fn find(&self, id: Option<&str>) -> Option<&Item> {
        let id = id?;
        self.items.iter().find(|item| item.id == id)
    }
    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.filtered = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.search.contains(&query) && self.filter.matches(&item.state))
            .map(|(i, _)| i)
            .collect();
        self.extra_batches = self
            .extra_batches
            .min(self.filtered.len().saturating_sub(1) / PAGE);
    }
    fn clear_selection(&mut self) {
        self.selected = None;
        self.show_running = false;
        self.running = None;
        self.running_batches = 0;
        self.menu = None;
        self.draft = None;
        self.completed = None;
        self.services = Services {
            request: self.services.request + 1,
            ..Services::default()
        };
    }
    fn list_failed(&mut self, error: Error) {
        if let Some(project) = &mut self.project_graph {
            project.error = Some(error);
            return;
        }
        if matches!(error, Error::Stopped | Error::Unavailable | Error::Missing) {
            self.inventories.clear();
            self.connection_error = Some(error);
            self.connected = false;
            self.items = Arc::default();
            self.clear_selection();
            self.filter();
        } else {
            self.connection_error = None;
            self.error = Some(error);
        }
    }
    fn begin(&mut self, key: Key) -> u64 {
        self.request += 1;
        self.started = Some(std::time::Instant::now());
        self.busy = Some(key);
        self.error = None;
        self.request
    }
    fn loading_inventory(&self) -> bool {
        self.inventory_request == Some(self.request)
    }

    fn set_inventory(&mut self, items: Arc<Vec<Item>>) {
        self.inventories.insert(self.kind, Arc::clone(&items));
        self.items = items;
    }

    fn list(&mut self, root: &Path) -> Task<Event> {
        let Some(context) = self.context.clone() else {
            return self.connections(root);
        };
        let kind = self.kind;
        let root = root.to_owned();
        let id = self.begin(Key::Loading);
        if let Some(project) = &mut self.project_graph {
            project.error = None;
            let name = project.name.clone();
            let previous = project.data.clone();
            return Task::perform(
                async move { graph::load(&context, &root, &name, previous).await },
                move |r| Event::GraphLoaded(id, r),
            );
        }
        self.inventory_request = Some(id);
        if self.inventories.contains_key(&kind) {
            self.busy = None;
        }
        Task::perform(
            async move { relations::inventory(&context, &root, kind).await },
            move |result| Event::Listed(id, result),
        )
    }
    fn load_running(&mut self, root: &Path) -> Task<Event> {
        let (Some(context), Some(image)) = (self.context.clone(), self.selected()) else {
            return Task::none();
        };
        let digest = image.detail.clone();
        let id = self.begin(Key::Loading);
        let root = root.to_owned();
        Task::perform(
            async move { relations::running(&context, &root, &digest).await },
            move |result| Event::RunningLoaded(id, result),
        )
    }
    fn load_services(&mut self, root: &Path) -> Task<Event> {
        let (Some(context), Some(project)) = (self.context.clone(), self.selected.clone()) else {
            return Task::none();
        };
        if self.kind != Kind::Compose || self.services.loading.is_some() {
            return Task::none();
        }
        self.services.request += 1;
        let id = self.services.request;
        let root = root.to_owned();
        let (task, handle) = Task::perform(
            async move { compose::load(&context, &root, &project).await.map(Arc::new) },
            move |result| Event::ServicesLoaded(id, result),
        )
        .abortable();
        self.services.loading = Some(handle.abort_on_drop());
        task
    }
    fn reveal_link(&mut self, kind: Kind, items: Arc<Vec<Item>>, id: String) -> Task<Event> {
        let Some(index) = items.iter().position(|row| row.id == id) else {
            self.error = Some(Error::NotFound);
            return Task::none();
        };
        self.clear_selection();
        self.project_graph = None;
        self.kind = kind;
        self.set_inventory(items);
        self.query.clear();
        self.filter = Filter::All;
        self.filter();
        self.extra_batches = index / PAGE;
        self.selected = Some(id);
        crate::ui::reveal_file::in_list("docker-rows".into(), "docker-selected-row".into(), 0.)
    }
    fn change_connection(&mut self, name: String) {
        self.registry.engine_changed();
        self.project_graph = None;
        self.inventories.clear();
        self.context = Some(name);
        self.connection_error = None;
        self.connected = false;
        self.row_operation = None;
        self.list_scroll = 0.;
        self.items = Arc::default();
        self.clear_selection();
        self.filter();
    }
    fn connections(&mut self, root: &Path) -> Task<Event> {
        let id = self.begin(Key::Loading);
        let root = root.to_owned();
        Task::perform(
            async move { adapter::contexts(&root).await },
            move |result| Event::Connected(id, result),
        )
    }

    pub(crate) fn update(&mut self, event: Event, root: &Path, terminal: bool) -> Task<Event> {
        if let Event::ServicesLoaded(id, result) = event {
            if id == self.services.request {
                self.services.loading = None;
                if let Ok(services) = &result {
                    self.services
                        .expanded
                        .retain(|name| services.iter().any(|service| &service.name == name));
                }
                self.services.result = Some(result);
            }
            return Task::none();
        }
        if let Event::Registry(e) = event {
            if matches!(
                e,
                registry::Event::Open
                    | registry::Event::Find(_)
                    | registry::Event::Pick(_)
                    | registry::Event::Publish(_)
            ) {
                self.registry_open = true;
                self.menu = None;
            }
            let engine = self
                .context
                .as_deref()
                .filter(|_| self.connection_error.is_none());
            return self
                .registry
                .update(e, &mut self.profiles, engine, root)
                .map(Event::Registry);
        }
        if self.registry_open && matches!(event, Event::Tick) {
            return Task::none();
        }
        if self.output.is_some() {
            return self.update_output(event, root);
        }
        if self.project_graph.is_some()
            && !matches!(
                event,
                Event::Diagram(_)
                    | Event::OpenNode(_)
                    | Event::GraphLoaded(..)
                    | Event::Linked(..)
                    | Event::Refresh
                    | Event::Tick
                    | Event::Dismiss
            )
        {
            return Task::none();
        }
        match event {
            Event::Connected(id, result) if id == self.request => {
                self.busy = None;
                match result {
                    Ok((names, current)) => {
                        if self
                            .context
                            .as_ref()
                            .is_none_or(|name| !names.contains(name))
                        {
                            self.change_connection(current);
                        }
                        self.contexts = names;
                        return self.list(root);
                    }
                    Err(error) => self.list_failed(error),
                }
            }
            Event::Listed(id, result) if id == self.request => {
                self.inventory_request = None;
                self.busy = None;
                match result {
                    Ok(items) => {
                        self.connection_error = None;
                        self.connected = true;
                        self.set_inventory(items);
                        if self.row_operation.as_ref().is_some_and(|operation| {
                            operation.failed
                                && self.find(Some(&operation.target)).is_none_or(|item| {
                                    Action::quick(&item.state) != Some(operation.action)
                                })
                        }) {
                            self.row_operation = None;
                        }
                        self.filter();
                        if self.selected.is_some() && self.selected().is_none() {
                            self.clear_selection();
                        } else if self.show_running {
                            return self.load_running(root);
                        } else {
                            return self.load_services(root);
                        }
                    }
                    Err(error) => self.list_failed(error),
                }
            }
            Event::Diagram(event) => {
                if let Some(project) = &mut self.project_graph {
                    project.viewport.update(event);
                }
            }
            Event::GraphLoaded(id, result) if id == self.request => {
                let Some(project) = &mut self.project_graph else {
                    return Task::none();
                };
                self.busy = None;
                match result {
                    Ok(data) if !Arc::ptr_eq(&data, &project.data) => {
                        project.viewport.reconcile(&data);
                        project.data = data;
                    }
                    Ok(_) => {}
                    Err(error) => project.error = Some(error),
                }
            }
            Event::RunningLoaded(id, result) if id == self.request => {
                self.busy = None;
                match result {
                    Ok(rows) => {
                        self.running_batches = self
                            .running_batches
                            .min(rows.len().saturating_sub(1) / PAGE);
                        self.running = Some(rows);
                    }
                    Err(error) => self.list_failed(error),
                }
            }
            Event::Linked(id, kind, result) if id == self.request => {
                self.busy = None;
                match result {
                    Ok((items, target)) => return self.reveal_link(kind, items, target),
                    Err(error) => self.list_failed(error),
                }
            }
            Event::Finished(id, action, result) if id == self.request => {
                let form = self.pending_form.take();
                self.busy = None;
                if let Some(operation) = &mut self.row_operation
                    && operation.action == action
                    && !operation.failed
                {
                    match result {
                        Ok(()) => self.row_operation = None,
                        Err(error)
                            if !matches!(
                                error,
                                Error::Stopped | Error::Missing | Error::Unavailable
                            ) =>
                        {
                            operation.failed = true;
                            return Task::none();
                        }
                        Err(_) => self.row_operation = None,
                    }
                }
                match result {
                    Err(error @ (Error::Stopped | Error::Missing | Error::Unavailable)) => {
                        self.list_failed(error)
                    }
                    Err(error) => {
                        self.error = Some(error);
                        self.draft = form;
                    }
                    Ok(()) => {
                        self.completed = Some(action);
                        if action == Action::AddContext {
                            return self.connections(root);
                        }
                        return self.list(root);
                    }
                }
            }
            Event::Picked(id, path) if id == self.request => {
                self.busy = None;
                if let (Some(path), Some(draft)) = (path, &mut self.draft) {
                    draft.value = path;
                }
            }
            Event::Dismiss if self.project_graph.is_some() => {
                self.project_graph = None;
                self.request += 1;
                self.busy = None;
            }
            Event::Dismiss if self.busy.is_none() => {
                self.menu = None;
                self.draft = None;
            }
            Event::Search(query) => {
                self.query = query;
                return self.apply_filters();
            }
            Event::Filter(filter) if self.kind == Kind::Containers && self.filter != filter => {
                self.filter = filter;
                return self.apply_filters();
            }
            Event::ClearFilters => {
                self.query.clear();
                self.filter = Filter::All;
                return self.apply_filters();
            }
            Event::ScrollList(y) => {
                self.list_scroll = y;
            }
            Event::Focus(id) => {
                return iced::widget::operation::focus(id);
            }
            Event::ResizeProperties(width) if width.is_finite() => {
                self.properties_width = Some(width)
            }
            Event::MoreRows(kind, shown)
                if kind == self.kind
                    && shown == (self.extra_batches + 1) * PAGE
                    && shown < self.filtered.len() =>
            {
                self.extra_batches += 1;
            }
            Event::MoreRunningRows(shown)
                if self.show_running
                    && shown == (self.running_batches + 1) * PAGE
                    && self.running.as_ref().is_some_and(|rows| shown < rows.len()) =>
            {
                self.running_batches += 1;
            }
            Event::ShowRunning(false)
                if self.show_running
                    && (self.busy.is_none() || self.busy == Some(Key::Loading)) =>
            {
                self.request += 1;
                self.busy = None;
                self.show_running = false;
                self.error = None;
            }
            Event::Kind(kind)
                if (self.registry_open || kind != self.kind)
                    && (self.busy.is_none() || self.loading_inventory()) =>
            {
                self.registry_open = false;
                if self.kind == kind {
                    return self.list(root);
                }

                self.kind = kind;
                self.items = self.inventories.get(&kind).cloned().unwrap_or_default();
                self.extra_batches = 0;
                self.query.clear();
                self.filter = Filter::All;
                self.list_scroll = 0.;
                self.row_operation = None;
                self.clear_selection();
                self.filter();
                return self.list(root);
            }
            _ if self.busy.is_some() => {}
            Event::ShowRunning(true)
                if !self.show_running && self.kind == Kind::Images && self.selected().is_some() =>
            {
                self.show_running = true;
                return self.load_running(root);
            }
            Event::ProjectGraph(project)
                if self.kind == Kind::Compose
                    && self.context.is_some()
                    && self.connection_error.is_none()
                    && self.find(Some(&project)).is_some() =>
            {
                self.menu = None;
                self.project_graph = Some(graph::Project {
                    name: project,
                    ..Default::default()
                });
                return self.list(root);
            }
            Event::OpenNode(key)
                if self
                    .project_graph
                    .as_ref()
                    .and_then(|p| p.viewport.selected.as_ref())
                    == Some(&key) =>
            {
                let Some(context) = self.context.clone() else {
                    return Task::none();
                };
                let root = root.to_owned();
                let id = self.begin(Key::Loading);
                let kind = key.0;
                return Task::perform(
                    async move {
                        let items = relations::inventory(&context, &root, kind).await?;
                        let target = if kind == Kind::Images {
                            items.iter().find(|r| r.detail == key.1)
                        } else {
                            items.iter().find(|r| r.id == key.1)
                        }
                        .ok_or(Error::NotFound)?
                        .id
                        .clone();
                        Ok((items, target))
                    },
                    move |result| Event::Linked(id, kind, result),
                );
            }
            Event::OpenImage if self.kind == Kind::Containers => {
                let (Some(context), Some(container)) =
                    (self.context.clone(), self.selected().cloned())
                else {
                    return Task::none();
                };
                let id = self.begin(Key::Loading);
                let root = root.to_owned();
                return Task::perform(
                    async move { relations::open_image(&context, &root, &container).await },
                    move |res| Event::Linked(id, Kind::Images, res),
                );
            }
            Event::OpenContainer(target)
                if self.show_running
                    && self
                        .running
                        .as_ref()
                        .is_some_and(|list| list.iter().any(|row| row.id == target)) =>
            {
                let Some(context) = self.context.clone() else {
                    return Task::none();
                };
                let id = self.begin(Key::Loading);
                let root = root.to_owned();
                return Task::perform(
                    async move {
                        relations::inventory(&context, &root, Kind::Containers)
                            .await
                            .map(|items| (items, target))
                    },
                    move |res| Event::Linked(id, Kind::Containers, res),
                );
            }
            Event::Tick
                if !self.open
                    || self.loading_inventory()
                    || self.error.is_some()
                    || self
                        .project_graph
                        .as_ref()
                        .is_some_and(|p| p.error.is_some())
                    || self.menu.is_some()
                    || self.draft.is_some() => {}
            Event::Connections => return self.connections(root),
            Event::Tick | Event::Refresh => return self.list(root),
            Event::Context(name)
                if self.context.as_ref() != Some(&name) && self.contexts.contains(&name) =>
            {
                self.change_connection(name);
                return self.list(root);
            }
            Event::PublishImage if self.kind == Kind::Images => {
                if let Some(item) = self.selected().cloned() {
                    return self.update(
                        Event::Registry(registry::Event::Publish(item)),
                        root,
                        terminal,
                    );
                }
            }
            Event::Menu(id, point) if self.items.iter().any(|item| item.id == id) => {
                self.menu = Some((id, point));
                self.menu_index = None;
            }
            Event::MoveMenu(next) => {
                let count = self.menu_item_count(terminal);
                if count > 0 {
                    self.menu_index = Some(self.menu_index.map_or(
                        if next { 0 } else { count - 1 },
                        |index| {
                            if next {
                                (index + 1) % count
                            } else {
                                (index + count - 1) % count
                            }
                        },
                    ));
                }
            }
            Event::ActivateMenu => {
                if let Some((id, _)) = &self.menu
                    && let Some(item) = self.find(Some(id))
                {
                    let index = self.menu_index.unwrap_or(0);
                    let graph = usize::from(self.kind == Kind::Compose);
                    if graph == 1 && index == 0 {
                        return self.update(Event::ProjectGraph(id.clone()), root, terminal);
                    }
                    if let Some(&action) =
                        Action::actions(self.kind, item, terminal).get(index - graph)
                    {
                        return self.update(Event::Act(action), root, terminal);
                    }
                }
            }
            Event::BackToList => {
                let target = self.selected.clone();
                self.clear_selection();
                return self.restore_list(target.as_deref());
            }
            Event::Select(id)
                if self.selected.as_ref() != Some(&id)
                    && self.items.iter().any(|item| item.id == id) =>
            {
                self.clear_selection();
                self.selected = Some(id);
                return self.load_services(root);
            }
            Event::Act(action) => {
                let target = self
                    .menu
                    .take()
                    .map(|(id, _)| id)
                    .or_else(|| self.selected.clone());
                return self.act(action, target, root, terminal);
            }
            Event::RowAction(id, action)
                if self.kind == Kind::Containers
                    && !self.loading_inventory()
                    && self.find(Some(&id)).is_some_and(|item| {
                        action == Action::Logs || Action::quick(&item.state) == Some(action)
                    }) =>
            {
                self.menu = None;
                let task = self.act(action, Some(id.clone()), root, terminal);
                if self.pending_form.as_ref().is_some_and(|form| {
                    form.action == action && form.target.as_deref() == Some(id.as_str())
                }) {
                    self.row_operation = Some(RowOperation {
                        target: id,
                        action,
                        failed: false,
                    });
                }
                return task;
            }
            Event::ToggleService(name) if self.service(&name).is_some() => {
                if !self.services.expanded.remove(&name) {
                    self.services.expanded.insert(name);
                }
            }
            Event::ServiceLogs(name, member) => {
                return self.service_logs(&name, member.as_deref(), root);
            }
            Event::Value(value) => {
                if let Some(draft) = &mut self.draft {
                    draft.value = value;
                }
            }
            Event::ContainerField(field, value) => {
                if let Some(draft) = &mut self.draft {
                    draft.container.set(field, value);
                }
            }
            Event::Extra(value) => {
                if let Some(draft) = &mut self.draft {
                    draft.extra = value;
                }
            }
            Event::Browse
                if self
                    .draft
                    .as_ref()
                    .is_some_and(|draft| matches!(draft.action, Action::Up | Action::Build)) =>
            {
                let compose = self
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.action == Action::Up);
                let id = self.begin(Key::Loading);
                let root = root.to_owned();
                return Task::perform(
                    async move {
                        let picker = rfd::AsyncFileDialog::new().set_directory(root);
                        let picker = if compose {
                            picker.add_filter("YAML", &["yaml", "yml"])
                        } else {
                            picker
                        };
                        picker
                            .pick_file()
                            .await
                            .and_then(|file| file.path().to_str().map(str::to_owned))
                    },
                    move |path| Event::Picked(id, path),
                );
            }
            Event::Submit => return self.submit(root),
            _ => {}
        }
        Task::none()
    }

    fn apply_filters(&mut self) -> Task<Event> {
        self.extra_batches = 0;
        self.list_scroll = 0.;
        self.filter();
        if self.selected.as_ref().is_some_and(|id| {
            !self
                .filtered
                .iter()
                .any(|&index| &self.items[index].id == id)
        }) {
            self.clear_selection();
        }
        iced::widget::operation::scroll_to(
            view::ROWS,
            iced::widget::operation::AbsoluteOffset { x: 0., y: 0. },
        )
    }

    fn menu_item_count(&self, terminal: bool) -> usize {
        self.menu
            .as_ref()
            .and_then(|(id, _)| self.find(Some(id)))
            .map_or(0, |item| {
                Action::actions(self.kind, item, terminal).len()
                    + usize::from(self.kind == Kind::Compose)
            })
    }

    fn restore_list(&self, target: Option<&str>) -> Task<Event> {
        use iced::widget::operation;
        let id = target
            .filter(|target| {
                self.filtered
                    .iter()
                    .take((self.extra_batches + 1) * PAGE)
                    .any(|&index| self.items[index].id == *target)
            })
            .map_or_else(|| view::FILTER.into(), view::row_id);
        Task::batch([
            operation::scroll_to(
                view::ROWS,
                operation::AbsoluteOffset {
                    x: 0.,
                    y: self.list_scroll,
                },
            ),
            operation::focus(id),
        ])
    }

    fn service(&self, name: &str) -> Option<&compose::Service> {
        self.services
            .result
            .as_ref()?
            .as_ref()
            .ok()?
            .iter()
            .find(|service| service.name == name)
    }

    fn service_logs(&mut self, name: &str, id: Option<&str>, root: &Path) -> Task<Event> {
        let (Some(project), Some(service)) = (self.selected.as_deref(), self.service(name)) else {
            return Task::none();
        };
        if self.kind != Kind::Compose || self.connection_error.is_some() {
            return Task::none();
        }
        let member = match id {
            Some(id) => {
                let Some(member) = service.members.iter().find(|member| member.id == id) else {
                    return Task::none();
                };
                Some(member)
            }
            None => None,
        };
        self.read_output(
            output::Request {
                action: Action::Logs,
                name: member.map_or_else(|| name.to_owned(), |member| member.name.clone()),
                args: compose::log_args(project, name, member),
                origin: Some(output::Origin::Control(view::service_log_id(name, id))),
            },
            root,
        )
    }

    fn act(
        &mut self,
        action: Action,
        target: Option<String>,
        root: &Path,
        terminal: bool,
    ) -> Task<Event> {
        let available = self
            .find(target.as_deref())
            .is_some_and(|item| Action::actions(self.kind, item, terminal).contains(&action));
        if action != Action::AddContext
            && (self.connection_error.is_some()
                || self.context.is_none()
                || action != self.kind.create()
                    && !(self.kind == Kind::Images && action == Action::Build)
                    && !available)
        {
            return Task::none();
        }
        if matches!(action, Action::Inspect | Action::Logs) {
            return self.open_output(action, target.as_deref(), root);
        }
        self.error = None;
        self.row_operation = None;
        if action == Action::Terminal {
            self.request += 1;
        }
        self.draft = Some(Draft {
            action,
            value: if action == Action::Terminal {
                "sh".into()
            } else {
                String::new()
            },
            extra: String::new(),
            target,
            container: Default::default(),
        });
        if matches!(action, Action::Start | Action::Resume) {
            return self.submit(root);
        }
        Task::none()
    }

    fn submit(&mut self, root: &Path) -> Task<Event> {
        let Some(draft) = &self.draft else {
            return Task::none();
        };
        let action = draft.action;
        if action == Action::Terminal {
            return Task::none();
        }
        let target = self.find(draft.target.as_deref());
        if draft.target.is_some() && target.is_none() {
            self.draft = None;
            return Task::none();
        }
        let Some(args) = draft.arguments(self.kind, target) else {
            self.error = Some(Error::Invalid);
            return Task::none();
        };
        let context = self.context.clone();
        let root = root.to_owned();
        self.pending_form = self.draft.take();
        let id = self.begin(action.key());
        Task::perform(
            async move {
                adapter::run(
                    if action == Action::AddContext {
                        None
                    } else {
                        context.as_deref()
                    },
                    &args,
                    &root,
                    action.writes(),
                    false,
                )
                .await
                .map(|_| ())
            },
            move |result| Event::Finished(id, action, result),
        )
    }
}

#[cfg(test)]
mod tests;
