//! Browse packages and review downloads in the settings window.

mod card;
mod symbol;

use crate::{
    app::{App, Message, store::Event},
    domain::store::{Kind, Package},
    i18n::{FluentArgs, Key},
    ui::{
        icons::{Icon, sized_icon},
        modal,
        presentation::{IconButton, divider},
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, scrollable, space, stack, text},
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
    let packages = matches(app);
    let mut filters = row![].spacing(4).align_y(Alignment::Center);
    for kind in [
        None,
        Some(Kind::Module),
        Some(Kind::Theme),
        Some(Kind::Language),
    ] {
        let mut label = row![].spacing(5).align_y(Alignment::Center);
        if let Some(kind) = kind {
            let (glyph, _) = symbol::for_kind(kind);
            label = label.push(sized_icon(glyph, theme::MUTED, 14.));
        }
        filters = filters.push(
            button(label.push(text(t(category(kind))).size(12)))
                .padding([6, 10])
                .style(theme::action(state.category == kind))
                .on_press(Message::Store(Event::Category(kind))),
        );
    }
    let field = theme::text_field(&t(Key::StoreSearch), &state.query)
        .id("store-search")
        .padding(iced::Padding {
            left: 34.,
            ..iced::Padding::from([7., 10.])
        })
        .on_input(|v| Message::Store(Event::Query(v)));
    let search_icon = container(sized_icon(Icon::Search, theme::MUTED, 16.))
        .height(32)
        .padding([0, 10])
        .align_y(Alignment::Center);
    let mut query = row![stack![field, search_icon].width(Length::Fill)]
        .spacing(8)
        .align_y(Alignment::Center);
    if !state.query.is_empty() {
        query = query.push(IconButton::Tool.view(
            &app.i18n,
            Icon::Close,
            Key::StoreClearSearch,
            Some(Message::Store(Event::Query(String::new()))),
        ));
    }
    query = query.push(IconButton::Tool.view(
        &app.i18n,
        Icon::Refresh,
        Key::Refresh,
        (!state.busy).then_some(Message::Store(Event::Refresh)),
    ));
    let mut head = column![query, filters.wrap()].spacing(10);
    if let Some(error) = state.error {
        head = head.push(
            row![
                sized_icon(Icon::Warning, theme::YELLOW, 16.),
                text(t(error)).size(13).width(Length::Fill),
                theme::compact_button(t(Key::Retry))
                    .on_press_maybe((!state.busy).then_some(Message::Store(Event::Retry)))
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let mut args = FluentArgs::new();
    args.set("count", packages.len() as i64);
    let count = if state.busy || app.modules.external.installing {
        if let Some(item) = state.install_target.as_ref().and_then(|id| {
            state
                .catalog
                .as_ref()?
                .packages
                .iter()
                .find(|p| &p.id == id)
        }) {
            args.set("name", item.name.resolve(app.i18n.language().code()));
            app.i18n.format(Key::StoreWorkingPackage, &args)
        } else {
            t(Key::StoreWorking)
        }
    } else {
        app.i18n.format(Key::StoreCount, &args)
    };
    let installed = theme::checkbox(state.installed_only)
        .label(t(Key::StoreInstalled))
        .size(15)
        .text_size(12)
        .spacing(6)
        .on_toggle(|_| Message::Store(Event::InstalledOnly));
    head = head.push(
        row![
            text(count).size(12).style(theme::MUTED.text()),
            space::horizontal(),
            container(installed).id("store-installed-filter")
        ]
        .align_y(Alignment::Center),
    );
    let mut results = column![].width(Length::Fill);
    if packages.is_empty() {
        let filtered = state.category.is_some() || !state.query.is_empty() || state.installed_only;
        if !state.busy && (state.error.is_none() || state.catalog.is_some() || filtered) {
            let mut empty = column![
                sized_icon(
                    if filtered { Icon::Search } else { Icon::Cube },
                    theme::MUTED,
                    26.
                ),
                text(t(if filtered {
                    Key::StoreNoMatches
                } else {
                    Key::StoreEmpty
                }))
                .size(15)
            ]
            .spacing(10)
            .align_x(Alignment::Center);
            if filtered {
                empty = empty.push(
                    theme::compact_button(t(Key::StoreResetFilters))
                        .on_press(Message::Store(Event::ResetFilters)),
                );
            }
            results = results.push(container(empty).padding(32).center_x(Length::Fill));
        }
    } else {
        for item in packages {
            results = results.push(card::view(app, item)).push(divider());
        }
    }
    let inset = theme::SETTINGS_CONTENT_INSET;
    column![
        container(head).width(Length::Fill).padding([12., inset]),
        divider(),
        scrollable(container(results).padding([0., inset]).width(Length::Fill))
            .id("store-results")
            .style(theme::scroll)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn matches(app: &App) -> Vec<&Package> {
    let state = &app.store;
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
    let lang = app.i18n.language().code();
    let mut visible: Vec<_> = packages
        .into_values()
        .filter(|item| {
            (state.category.is_none_or(|k| k == item.kind))
                && (!state.installed_only || card::installed_version(app, item).is_some())
                && [
                    item.name.resolve(lang),
                    item.description.resolve(lang),
                    &item.id,
                    &item.author,
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        })
        .collect();
    visible.sort_by_cached_key(|item| item.name.resolve(lang).to_lowercase());
    visible
}

pub(crate) fn review<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    modal::bounded_overlay(
        base,
        move |height| review_content(app, height),
        520.,
        Message::Store(Event::Cancel),
    )
}

fn review_content(app: &App, height: f32) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let lang = app.i18n.language().code();
    let mut packages = column![].spacing(10);
    for (item, download) in &app.store.pending {
        let mut info = column![
            text(item.name.resolve(lang))
                .font(theme::semibold())
                .size(15),
            text(format!("{} · {}", item.author, item.version))
                .size(12)
                .style(theme::MUTED.text())
        ]
        .spacing(3);
        if let Some(manifest) = &download.manifest {
            for permission in &manifest.permissions {
                info = info.push(text(t(crate::ui::modules::permission_key(*permission))).size(13));
            }
        }
        packages = packages.push(
            row![symbol::tile(item), info]
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    let body = column![
        modal::title(t(Key::StoreReview)),
        text(t(Key::StoreConfirm))
            .size(13)
            .style(theme::MUTED.text()),
        divider(),
        packages
    ]
    .spacing(12);
    column![
        container(
            scrollable(body.padding([0, 4]))
                .style(theme::scroll)
                .height(Length::Shrink)
        )
        .max_height((height - 50.).max(32.)),
        modal::actions()
            .push(theme::text_button(t(Key::Cancel)).on_press(Message::Store(Event::Cancel)))
            .push(
                theme::text_button(t(Key::StoreInstall))
                    .on_press(Message::Store(Event::Confirm))
                    .style(theme::primary)
            )
    ]
    .spacing(14)
    .into()
}
