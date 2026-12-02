//! Search local language tools and change their executable or project interpreter.

mod card;
mod project;

use crate::{
    app::{App, Message},
    domain::language::{self, Language},
    i18n::{FluentArgs, Key},
    ui::{
        ellipsis,
        icons::{Icon, sized_icon},
        presentation::{IconButton, divider},
        theme::{self, iced},
        tooltip,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, scrollable, space, stack, text},
};

struct Server<'a> {
    id: &'a str,
    name: &'a str,
    program: &'a str,
    built_in: Option<(Language, &'static str)>,
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let state = &app.language_server_settings;
    let query = state.query.trim().to_lowercase();
    let mut servers = Vec::new();
    for (id, program) in app.installed_language_servers() {
        let name = app
            .store
            .registry
            .packages
            .get(id)
            .map_or(id, |r| r.package.name.resolve(app.i18n.language().code()));
        servers.push(Server {
            id,
            name,
            program,
            built_in: None,
        });
    }
    for profile in language::compatibility() {
        if let (Some(name), Some(program), Some(guide)) =
            (profile.name, profile.program, profile.guide)
            && !servers.iter().any(|s| s.id == profile.id)
        {
            servers.push(Server {
                id: profile.id,
                name,
                program,
                built_in: Some((profile.language, guide)),
            });
        }
    }
    servers.retain(|server| {
        matches_search(
            &query,
            state.custom_only,
            app.workspace
                .preferences
                .language_servers
                .get(server.id)
                .map(String::as_str),
            &[server.id, server.name, server.program],
        )
    });
    let project = project::interpreter(app, &query);
    let status = project::file_status(app, &query);
    let mut results = column![].width(Length::Fill);
    let count = servers.len();
    if count == 0 && project.is_none() && status.is_none() {
        results = results.push(
            container(
                column![
                    sized_icon(Icon::Search, theme::MUTED, 26.),
                    text(app.i18n.text(Key::LanguageServerNoMatches)).size(15),
                    theme::compact_button(app.i18n.text(Key::StoreResetFilters)).on_press(
                        Message::SelectSettingsTab(crate::app::SettingsTab::LanguageServers)
                    ),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .padding(28)
            .center_x(Length::Fill),
        );
    }
    if let Some(status) = status {
        results = results.push(status).push(divider());
    }
    if let Some(project) = project {
        results = results.push(project).push(divider());
    }
    for server in servers {
        results = results.push(card::view(app, server)).push(divider());
    }
    let inset = theme::SETTINGS_CONTENT_INSET;
    column![
        container(toolbar(app, count))
            .width(Length::Fill)
            .padding([12., inset]),
        divider(),
        scrollable(container(results).padding([0., inset]).width(Length::Fill))
            .id("language-server-results")
            .style(theme::scroll)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn matches_search(query: &str, custom_only: bool, path: Option<&str>, names: &[&str]) -> bool {
    if custom_only && path.is_none() {
        return false;
    }
    query.split_whitespace().all(|word| {
        names
            .iter()
            .copied()
            .chain(path)
            .any(|part| part.to_lowercase().contains(word))
    })
}

fn toolbar(app: &App, count: usize) -> Element<'_, Message> {
    let state = &app.language_server_settings;
    let t = |key| app.i18n.text(key);
    let field = theme::text_field(&t(Key::LanguageServerSearch), &state.query)
        .padding(iced::Padding {
            left: 34.,
            ..iced::Padding::from([7., 10.])
        })
        .id("language-server-search")
        .on_input(Message::SearchLanguageServers);
    let icon = container(sized_icon(Icon::Search, theme::MUTED, 16.))
        .height(32)
        .padding([0, 10])
        .align_y(Alignment::Center);
    let mut search = row![stack![field, icon].width(Length::Fill)]
        .spacing(6)
        .align_y(Alignment::Center);
    if !state.query.is_empty() {
        search = search.push(IconButton::Tool.view(
            &app.i18n,
            Icon::Close,
            Key::StoreClearSearch,
            Some(Message::SearchLanguageServers(String::new())),
        ));
    }
    let mut args = FluentArgs::new();
    args.set("count", count as i64);
    let filter = theme::checkbox(state.custom_only)
        .label(t(Key::LanguageServerCustomPaths))
        .size(15)
        .text_size(12)
        .spacing(6)
        .on_toggle(Message::FilterCustomServerPaths);
    column![
        text(t(Key::LanguageServersDescription))
            .size(13)
            .style(theme::MUTED.text()),
        search,
        row![
            text(app.i18n.format(Key::LanguageServerCount, &args))
                .size(12)
                .style(theme::MUTED.text()),
            space::horizontal(),
            container(filter).id("language-server-custom-filter"),
        ]
        .align_y(Alignment::Center)
    ]
    .spacing(9)
    .into()
}

fn path_action<'a>(app: &App, message: Message, id: &str) -> Element<'a, Message> {
    let action = button(
        row![
            sized_icon(Icon::Folder, theme::MUTED, 15.),
            text(app.i18n.text(Key::LanguageServerChoosePath)).size(12)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 9])
    .style(theme::secondary)
    .on_press(message);
    container(action)
        .id(format!("language-server-path-{id}"))
        .into()
}

fn executable<'a>(value: impl Into<std::borrow::Cow<'a, str>>) -> Element<'a, Message> {
    let value = value.into();
    tooltip::view(
        ellipsis::text_with_font(value.clone(), 12., theme::code_font()),
        text(value).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}
