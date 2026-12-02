//! Show one package and keep its version, dependencies, and management actions together.

use super::{category, symbol};
use crate::{
    app::{App, Message, modules::external, store::Event},
    domain::store::{Kind, Package},
    i18n::{FluentArgs, Key},
    infrastructure::store::Change,
    ui::{
        icons::{Icon, sized_icon},
        presentation::IconButton,
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, text},
};
use semver::Version;

pub(super) fn installed_version<'a>(app: &'a App, item: &Package) -> Option<&'a Version> {
    if item.kind == Kind::Module {
        return app
            .modules
            .external
            .registry
            .get(&item.id)
            .map(|m| &m.manifest.version);
    }
    app.store
        .registry
        .packages
        .get(&item.id)
        .map(|p| &p.package.version)
}

pub(super) fn view<'a>(app: &'a App, item: &'a Package) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let lang = app.i18n.language().code();
    let installed = installed_version(app, item);
    let expanded = app.store.expanded.as_ref() == Some(&item.id);
    let ready = !app.store.busy && !app.modules.external.installing && app.store.pending.is_empty();
    let record = app.store.registry.packages.get(&item.id);
    let enabled = record.map_or_else(|| app.external_enabled(&item.id), |r| r.enabled);
    let project_disabled = record.is_some_and(|r| {
        app.workspace
            .directory()
            .is_some_and(|dir| r.disabled_projects.contains(dir))
    });
    let mut meta = row![
        text(format!(
            "{} · {}",
            t(category(Some(item.kind))),
            item.version
        ))
        .size(12)
        .style(theme::MUTED.text()),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if installed.is_some() {
        let (status, tone) = if !enabled {
            (Key::StoreInactive, theme::MUTED)
        } else if project_disabled {
            (Key::StoreInactiveProject, theme::MUTED)
        } else {
            (Key::StoreActive, theme::GREEN)
        };
        meta = meta.push(text(t(status)).size(12).style(tone.text()));
    }
    let mut info = column![
        text(item.name.resolve(lang))
            .size(15)
            .font(theme::semibold()),
        text(item.description.resolve(lang)).size(13),
        meta.wrap(),
    ]
    .spacing(4)
    .width(Length::Fill);
    if !item.compatible() {
        info = info.push(
            text(t(Key::StoreIncompatible))
                .size(12)
                .style(theme::YELLOW.text()),
        );
    }
    let mut actions = row![].align_y(Alignment::Center).spacing(4);
    if installed.is_none_or(|v| v < &item.version) {
        let key = if installed.is_some() {
            Key::StoreUpdate
        } else {
            Key::StoreInstall
        };
        actions = actions.push(
            button(
                row![
                    sized_icon(Icon::Update, theme::MUTED, 15.),
                    text(t(key)).size(12)
                ]
                .align_y(Alignment::Center)
                .spacing(4),
            )
            .padding([6, 9])
            .style(theme::secondary)
            .on_press_maybe(
                (ready && item.compatible())
                    .then(|| Message::Store(Event::Install(item.id.clone()))),
            ),
        );
    }
    actions = actions.push(
        container(IconButton::Tool.view(
            &app.i18n,
            if expanded { Icon::Up } else { Icon::Down },
            if expanded {
                Key::StoreHideDetails
            } else {
                Key::StoreDetails
            },
            Some(Message::Store(Event::Details(item.id.clone()))),
        ))
        .id(format!("store-details-{}", item.id)),
    );
    let mut body = column![
        row![symbol::tile(item), info, actions]
            .spacing(12)
            .align_y(Alignment::Center)
    ]
    .spacing(9);
    if expanded {
        body = body.push(details(
            app,
            item,
            installed,
            enabled,
            project_disabled,
            ready,
        ));
    }
    container(body).width(Length::Fill).padding([12, 0]).into()
}

fn details<'a>(
    app: &'a App,
    item: &'a Package,
    installed: Option<&Version>,
    enabled: bool,
    project_disabled: bool,
    ready: bool,
) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let lang = app.i18n.language().code();
    let mut body = column![
        text(format!("{} · {}", item.author, item.license))
            .size(12)
            .style(theme::MUTED.text())
    ]
    .spacing(7);
    if let Some(version) = installed {
        let mut args = FluentArgs::new();
        args.set("version", version.to_string());
        body = body.push(text(app.i18n.format(Key::StoreInstalledVersion, &args)).size(12));
    }
    if !item.dependencies.is_empty() {
        let dependencies = item
            .dependencies
            .iter()
            .map(|(id, v)| {
                let name = app
                    .store
                    .catalog
                    .as_ref()
                    .and_then(|c| c.packages.iter().find(|p| &p.id == id))
                    .map_or(id.as_str(), |p| p.name.resolve(lang));
                format!("{name} {v}")
            })
            .collect::<Vec<_>>()
            .join(", ");
        body = body.push(
            row![
                text(t(Key::StoreRequires))
                    .size(12)
                    .style(theme::MUTED.text()),
                text(dependencies).size(12)
            ]
            .spacing(6),
        );
    }
    if installed.is_some() && app.store.confirm_remove {
        let mut args = FluentArgs::new();
        args.set("name", item.name.resolve(lang));
        body = body
            .push(
                text(app.i18n.format(Key::StoreRemovePrompt, &args))
                    .size(13)
                    .font(theme::semibold()),
            )
            .push(
                row![
                    theme::compact_button(t(Key::StoreRemove))
                        .style(theme::danger)
                        .on_press_maybe(
                            ready.then(|| Message::Store(Event::ConfirmRemove(item.id.clone())))
                        ),
                    theme::compact_button(t(Key::Cancel))
                        .on_press(Message::Store(Event::Details(item.id.clone())))
                ]
                .spacing(8),
            );
    } else if installed.is_some() {
        let toggle = if item.kind == Kind::Module {
            external::message(external::Event::SetEnabled(item.id.clone(), !enabled))
        } else {
            Message::Store(Event::Change(item.id.clone(), Change::Enable(!enabled)))
        };
        let mut actions = row![
            theme::compact_button(t(if enabled {
                Key::StoreDisable
            } else {
                Key::StoreEnable
            }))
            .on_press_maybe(ready.then_some(toggle))
        ]
        .spacing(8);
        if enabled
            && item.kind == Kind::Language
            && let Some(project) = app.workspace.directory()
        {
            actions = actions.push(
                theme::compact_button(t(if project_disabled {
                    Key::StoreEnableProject
                } else {
                    Key::StoreDisableProject
                }))
                .on_press_maybe(ready.then(|| {
                    Message::Store(Event::Change(
                        item.id.clone(),
                        Change::Project(project.clone(), project_disabled),
                    ))
                })),
            );
        }
        body = body.push(
            actions
                .push(theme::compact_button(t(Key::StoreRemove)).on_press_maybe(
                    ready.then(|| Message::Store(Event::AskRemove(item.id.clone()))),
                ))
                .wrap(),
        );
    }
    container(body)
        .width(Length::Fill)
        .padding([10, 14])
        .style(theme::badge)
        .into()
}
