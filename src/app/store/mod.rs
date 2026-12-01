//! Coordinate the package store and present verified permissions before running new code.

use super::{App, Message, modules::external, themes};
use crate::{
    domain::store::{Catalog, Kind, Package},
    i18n::Key,
    infrastructure::store::{self, Change, Download, Error, Registry, Snapshot},
};
use iced::Task;

#[derive(Default)]
pub(crate) struct State {
    pub catalog: Option<Catalog>,
    pub registry: Registry,
    pub query: String,
    pub category: Option<Kind>,
    pub busy: bool,
    refresh_after_cache: bool,
    pub error: Option<Key>,
    pub pending: Vec<(Package, Download)>,
}

#[derive(Clone, Debug)]
pub(crate) struct InstalledChange {
    registry: Registry,
    kind: Kind,
    activate: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Open,
    Refresh,
    Loaded(Box<Result<Snapshot, Error>>),
    Query(String),
    Category(Option<Kind>),
    Install(String),
    Downloaded(Box<Result<Vec<(Package, Download)>, Error>>),
    Confirm,
    Cancel,
    Change(String, Change),
    Changed(Box<Result<InstalledChange, Error>>),
}

fn error_key(e: Error) -> Key {
    match e {
        Error::Network => Key::StoreOffline,
        Error::Invalid | Error::Integrity => Key::StoreInvalid,
        Error::Incompatible => Key::StoreIncompatible,
        Error::Dependency => Key::StoreDependencies,
        Error::Storage | Error::Conflict => Key::StoreStorage,
        Error::Theme(crate::infrastructure::themes::Error::TooMany) => Key::ThemeLimit,
        Error::Theme(crate::infrastructure::themes::Error::Conflict) => Key::ThemeConflict,
        Error::Theme(_) => Key::StoreInvalid,
    }
}

impl App {
    pub(super) fn update_store(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Open if !self.store.busy && self.store.catalog.is_none() => {
                self.store.busy = true;
                self.store.refresh_after_cache = true;
                return Task::perform(store::snapshot(false), |r| {
                    Message::Store(Event::Loaded(Box::new(r)))
                });
            }
            Event::Open if !self.store.busy => return self.update_store(Event::Refresh),
            Event::Refresh if !self.store.busy => {
                self.store.busy = true;
                self.store.error = None;
                return Task::perform(store::snapshot(true), |r| {
                    Message::Store(Event::Loaded(Box::new(r)))
                });
            }
            Event::Loaded(snapshot) => {
                self.store.busy = false;
                match *snapshot {
                    Ok(snapshot) => {
                        self.store.registry = snapshot.registry;
                        self.store.catalog = snapshot.catalog;
                        self.store.error = snapshot.refresh_error.map(error_key);
                        let recommendations = self.refresh_pack_recommendations();
                        if std::mem::take(&mut self.store.refresh_after_cache) {
                            return Task::batch([
                                recommendations,
                                self.update_store(Event::Refresh),
                            ]);
                        }
                        return recommendations;
                    }
                    Err(e) => {
                        self.store.refresh_after_cache = false;
                        self.store.error = Some(error_key(e));
                    }
                }
            }
            Event::Query(value) => self.store.query = value,
            Event::Category(kind) => self.store.category = kind,
            Event::Install(id)
                if !self.store.busy
                    && self.store.pending.is_empty()
                    && !self.modules.external.installing =>
            {
                let Some(catalog) = self.store.catalog.as_ref() else {
                    return Task::none();
                };
                let Some(item) = catalog.packages.iter().find(|p| p.id == id) else {
                    return Task::none();
                };
                let items = match store::plan(
                    &self.store.registry,
                    &self.modules.external.registry,
                    catalog,
                    item,
                ) {
                    Ok(plan) => plan,
                    Err(e) => {
                        self.store.error = Some(error_key(e));
                        return Task::none();
                    }
                };
                self.store.busy = true;
                self.store.error = None;
                return Task::perform(
                    async move {
                        let mut files = Vec::with_capacity(items.len());
                        for item in items {
                            let file = store::download(item.clone()).await?;
                            files.push((item, file));
                        }
                        Ok(files)
                    },
                    |r| Message::Store(Event::Downloaded(Box::new(r))),
                );
            }
            Event::Downloaded(result) => {
                self.store.busy = false;
                match *result {
                    Ok(files) => {
                        let theme = files.iter().all(|(p, _)| p.kind == Kind::Theme);
                        self.store.pending = files;
                        if theme {
                            return self.update_store(Event::Confirm);
                        }
                    }
                    Err(e) => self.store.error = Some(error_key(e)),
                }
            }
            Event::Cancel => self.store.pending.clear(),
            Event::Confirm if !self.store.busy => {
                let mut files = std::mem::take(&mut self.store.pending);
                let Some((item, _)) = files.first() else {
                    return Task::none();
                };
                let kind = item.kind;
                let activate =
                    (!self.store.registry.packages.contains_key(&item.id)).then(|| item.id.clone());
                if kind == Kind::Module {
                    let (package, file) = files.swap_remove(0);
                    self.modules.external.installing = true;
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                crate::infrastructure::modules::install::install_from_store(
                                    &file.path,
                                    &package.sha256,
                                )
                            })
                            .await
                            .map_err(|_| crate::infrastructure::modules::Error::Storage)?
                        },
                        |r| external::message(external::Event::Installed(r)),
                    );
                }
                self.store.busy = true;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            store::install_data(files).map(|registry| InstalledChange {
                                registry,
                                kind,
                                activate,
                            })
                        })
                        .await
                        .map_err(|_| Error::Storage)?
                    },
                    |r| Message::Store(Event::Changed(Box::new(r))),
                );
            }
            Event::Change(id, change) if !self.store.busy => {
                let Some(record) = self.store.registry.packages.get(&id) else {
                    return Task::none();
                };
                let kind = record.package.kind;
                self.store.busy = true;
                self.store.error = None;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            store::modify(&id, change).map(|r| InstalledChange {
                                registry: r,
                                kind,
                                activate: None,
                            })
                        })
                        .await
                        .map_err(|_| Error::Storage)?
                    },
                    |r| Message::Store(Event::Changed(Box::new(r))),
                );
            }
            Event::Changed(r) => {
                self.store.busy = false;
                match *r {
                    Ok(InstalledChange {
                        registry,
                        kind,
                        activate,
                    }) => {
                        let previous = std::mem::replace(&mut self.store.registry, registry);
                        if kind == Kind::Language {
                            return self.refresh_language_packs();
                        }
                        if kind == Kind::Theme {
                            if self.workspace.preferences.theme.as_ref().is_some_and(|id| {
                                previous.packages.contains_key(id)
                                    && !self.store.registry.packages.contains_key(id)
                            }) {
                                self.workspace.preferences.theme = None;
                            }
                            if let Some(theme) = activate.filter(|id| {
                                self.store
                                    .registry
                                    .packages
                                    .get(id)
                                    .is_some_and(|r| r.enabled)
                            }) {
                                self.workspace.preferences.theme = Some(theme);
                            }
                            return Task::batch([
                                self.save(),
                                Task::perform(crate::infrastructure::themes::load(), |defs| {
                                    Message::Themes(themes::Event::Loaded(defs))
                                }),
                            ]);
                        }
                    }
                    Err(e) => self.store.error = Some(error_key(e)),
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
