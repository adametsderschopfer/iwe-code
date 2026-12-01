//! Browse available packages and manage their installation.

use crate::{
    app::{App, Message, modules::external, store::Event},
    domain::store::{Kind, Package},
    i18n::Key,
    infrastructure::store::Change,
    ui::theme::{self, iced},
};
use iced::{
    Element, Length,
    widget::{column, container, row, text},
};
use std::collections::BTreeMap;

fn category(kind: Option<Kind>) -> Key {
    match kind {
        None => Key::StoreAll,
        Some(Kind::Module) => Key::Modules,
        Some(Kind::Theme) => Key::StoreThemes,
        Some(Kind::Language) => Key::StoreLanguages,
    }
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let state = &app.store;
    let mut filters = row![].spacing(4);
    for kind in [
        None,
        Some(Kind::Module),
        Some(Kind::Theme),
        Some(Kind::Language),
    ] {
        filters = filters.push(
            theme::text_button(t(category(kind)))
                .style(theme::action(state.category == kind))
                .on_press(Message::Store(Event::Category(kind))),
        );
    }
    let mut content = column![
        theme::text_field(&t(Key::StoreSearch), &state.query)
            .on_input(|v| Message::Store(Event::Query(v))),
        filters.wrap(),
        theme::text_button(t(if state.error.is_some() {
            Key::Retry
        } else {
            Key::Refresh
        }))
        .on_press_maybe((!state.busy).then_some(Message::Store(Event::Refresh))),
    ]
    .spacing(10);
    if state.busy {
        content = content.push(text(t(Key::StoreWorking)).size(13));
    }
    if let Some(error) = state.error {
        content = content.push(text(t(error)).size(13));
    }
    if let Some((item, _)) = state.pending.first() {
        let mut confirm = column![
            text(item.name.resolve(app.i18n.language().code())).font(theme::semibold()),
            text(t(Key::StoreConfirm)).size(13)
        ]
        .spacing(5);
        for (package, download) in &state.pending {
            if state.pending.len() > 1 {
                confirm = confirm.push(
                    text(format!(
                        "{} {}",
                        package.name.resolve(app.i18n.language().code()),
                        package.version
                    ))
                    .size(13),
                );
            }
            if let Some(m) = &download.manifest {
                for permission in &m.permissions {
                    confirm =
                        confirm.push(text(t(super::modules::permission_key(*permission))).size(13));
                }
            }
        }
        content = content.push(
            container(
                confirm.push(
                    row![
                        theme::text_button(t(Key::StoreInstall))
                            .on_press(Message::Store(Event::Confirm))
                            .style(theme::primary),
                        theme::text_button(t(Key::Cancel)).on_press(Message::Store(Event::Cancel))
                    ]
                    .spacing(8),
                ),
            )
            .padding(12)
            .style(theme::surface),
        );
    }
    let mut packages = BTreeMap::new();
    for installed in state.registry.packages.values() {
        packages.insert(&installed.package.id, &installed.package);
    }
    if let Some(catalog) = &state.catalog {
        for item in &catalog.packages {
            packages.insert(&item.id, item);
        }
    }
    let query = state.query.trim().to_lowercase();
    let language = app.i18n.language().code();
    for item in packages.values() {
        if state.category.is_some_and(|k| k != item.kind) {
            continue;
        }
        if ![
            item.name.resolve(language),
            item.description.resolve(language),
            &item.id,
            &item.author,
        ]
        .iter()
        .any(|s| s.to_lowercase().contains(&query))
        {
            continue;
        }
        content = content.push(card(app, item));
    }
    content.into()
}

fn card<'a>(app: &'a App, item: &'a Package) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let lang = app.i18n.language().code();
    let managed = app.store.registry.packages.get(&item.id);
    let module = app
        .modules
        .external
        .registry
        .get(&item.id)
        .filter(|_| item.kind == Kind::Module);
    let installed = managed
        .map(|p| &p.package.version)
        .or_else(|| module.map(|m| &m.manifest.version));
    let enabled = managed
        .map(|i| i.enabled)
        .unwrap_or_else(|| app.external_enabled(&item.id));
    let ready = !app.store.busy && !app.modules.external.installing && app.store.pending.is_empty();
    let mut controls = row![].spacing(8);
    if installed.is_none_or(|v| v < &item.version) {
        let key = if installed.is_some() {
            Key::StoreUpdate
        } else {
            Key::StoreInstall
        };
        controls = controls.push(theme::text_button(t(key)).on_press_maybe(
            (ready && item.compatible()).then(|| Message::Store(Event::Install(item.id.clone()))),
        ));
    }
    if installed.is_some() {
        let toggle = if module.is_some() {
            external::message(external::Event::SetEnabled(item.id.clone(), !enabled))
        } else {
            Message::Store(Event::Change(item.id.clone(), Change::Enable(!enabled)))
        };
        let remove = if module.is_some() {
            external::message(external::Event::Remove(item.id.clone()))
        } else {
            Message::Store(Event::Change(item.id.clone(), Change::Remove))
        };
        controls = controls
            .push(
                theme::text_button(t(if enabled {
                    Key::StoreDisable
                } else {
                    Key::StoreEnable
                }))
                .on_press_maybe(ready.then_some(toggle)),
            )
            .push(
                theme::text_button(t(Key::StoreRemove))
                    .style(theme::danger)
                    .on_press_maybe(ready.then_some(remove)),
            );
    }
    if let Some(record) = managed
        && item.kind == Kind::Language
        && enabled
        && let Some(project) = app.workspace.directory()
    {
        let active = !record.disabled_projects.contains(project);
        controls = controls.push(
            theme::text_button(t(if active {
                Key::StoreDisableProject
            } else {
                Key::StoreEnableProject
            }))
            .on_press_maybe(ready.then(|| {
                Message::Store(Event::Change(
                    item.id.clone(),
                    Change::Project(project.clone(), !active),
                ))
            })),
        );
    }
    let mut card = column![
        text(item.name.resolve(lang))
            .size(15)
            .font(theme::semibold()),
        text(format!(
            "{} · {} · {}",
            t(category(Some(item.kind))),
            item.author,
            item.version
        ))
        .size(12)
        .style(theme::MUTED.text()),
        text(item.description.resolve(lang)).size(13)
    ]
    .spacing(6);
    if !item.compatible() {
        card = card.push(text(t(Key::StoreIncompatible)).size(13));
    }
    if !item.dependencies.is_empty() {
        let deps = item
            .dependencies
            .iter()
            .map(|(id, v)| format!("{id} {v}"))
            .collect::<Vec<_>>()
            .join(", ");
        card =
            card.push(row![text(t(Key::StoreRequires)).size(12), text(deps).size(12)].spacing(4));
    }
    container(card.push(controls.wrap()))
        .width(Length::Fill)
        .padding(12)
        .style(theme::surface)
        .into()
}
