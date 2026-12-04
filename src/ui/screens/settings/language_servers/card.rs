//! Keep each server's executable, verification result and controls in one row.

use super::{Server, executable, path_action};
use crate::{
    app::{App, Message},
    domain::language::Language,
    i18n::Key,
    ui::{
        file_icons,
        icons::{Icon, sized_icon},
        presentation::IconButton,
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, text},
};

pub(super) fn view<'a>(app: &'a App, server: Server<'a>) -> Element<'a, Message> {
    let id = server.id;
    let path = app.workspace.preferences.language_servers.get(id);
    let checking = app
        .language_server_settings
        .checking
        .get(id)
        .is_some_and(|pending| pending.as_ref() == path);
    let extensions = app
        .store
        .registry
        .packages
        .get(id)
        .and_then(|r| r.package.detect.as_ref())
        .into_iter()
        .flat_map(|d| d.extensions.iter().map(String::as_str));
    let mut title = row![text(server.name).size(15).font(theme::semibold())]
        .spacing(8)
        .align_y(Alignment::Center);
    if path.is_some() {
        title = title.push(
            text(app.i18n.text(Key::LanguageServerCustomPath))
                .size(12)
                .style(theme::BLUE.text()),
        );
    }
    if server.built_in.is_some()
        && !checking
        && let Some(found) = app.editor.server_checks.get(id)
    {
        let (icon, tone, label) = if *found {
            (Icon::Check, theme::GREEN, Key::LanguageServerFound)
        } else {
            (Icon::Warning, theme::YELLOW, Key::LanguageServerMissing)
        };
        title = title.push(
            row![
                sized_icon(icon, tone, 14.),
                text(app.i18n.text(label)).size(12).style(tone.text())
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    let info = column![
        title.wrap(),
        executable(path.map_or(server.program, String::as_str))
    ]
    .spacing(4)
    .width(Length::Fill);
    let choose = server.built_in.map_or_else(
        || Message::ChoosePackServer(id.to_owned()),
        |(lang, _)| Message::ChooseLanguageServer(lang),
    );
    let mut actions = row![].spacing(4).align_y(Alignment::Center);
    if let Some((language, _)) = server.built_in {
        actions = actions.push(detect(app, language, checking));
    }
    actions = actions.push(path_action(app, choose, id));
    if let Some((_, guide)) = server.built_in {
        actions = actions.push(
            container(IconButton::Tool.view(
                &app.i18n,
                Icon::External,
                Key::LanguageServerInstall,
                Some(Message::OpenUrl(guide.to_owned())),
            ))
            .id(format!("language-server-install-{id}")),
        );
    }
    if path.is_some() {
        let reset = server.built_in.map_or_else(
            || Message::ResetPackServer(id.to_owned()),
            |(lang, _)| Message::ResetLanguageServer(lang),
        );
        actions = actions.push(
            container(IconButton::Tool.view(
                &app.i18n,
                Icon::Refresh,
                Key::LanguageServerResetPath,
                Some(reset),
            ))
            .id(format!("language-server-automatic-{id}")),
        );
    }
    let mut card = column![
        row![
            file_icons::language_tile(id, extensions, 40.),
            info,
            actions
        ]
        .spacing(12)
        .align_y(Alignment::Center)
    ]
    .spacing(8);
    if let Some(root) = app.workspace.directory()
        && let Some(option) = app.package_build_option(id)
    {
        use crate::domain::language::build_options::BuildOption;
        let saved = app
            .workspace
            .preferences
            .build_selections
            .get(root)
            .and_then(|s| s.get(&option))
            .map(|names| names.join(", "))
            .unwrap_or_default();
        let draft = app
            .language_server_settings
            .build_inputs
            .get(&(root.clone(), option));
        let value = draft.unwrap_or(&saved);
        let valid = option.parse(value).is_some();
        let apply = Message::ApplyProjectBuildOption(option);
        let input = theme::compact_field(&app.i18n.text(Key::ProjectBuildNames), value)
            .id(format!("project-build-input-{id}"))
            .on_input(move |s| Message::EditProjectBuildOption(option, s))
            .on_submit_maybe((valid && draft.is_some()).then_some(apply.clone()));
        card = card
            .push(
                text(app.i18n.text(match option {
                    BuildOption::CargoFeatures => Key::ProjectCargoFeatures,
                    BuildOption::GoBuildTags => Key::ProjectGoBuildTags,
                }))
                .size(13),
            )
            .push(
                row![
                    input,
                    theme::compact_button(app.i18n.text(Key::ProjectBuildApply))
                        .on_press_maybe((valid && draft.is_some()).then_some(apply))
                ]
                .spacing(6),
            );
        if !valid {
            card = card.push(
                text(app.i18n.text(Key::ProjectBuildInvalid))
                    .size(12)
                    .style(theme::YELLOW.text()),
            );
        }
    }
    container(card)
        .id(format!("language-server-card-{id}"))
        .padding([12, 0])
        .width(Length::Fill)
        .into()
}

fn detect(app: &App, language: Language, checking: bool) -> Element<'_, Message> {
    let label = app.i18n.text(if checking {
        Key::LanguageServerChecking
    } else {
        Key::LanguageServerDetect
    });
    let action = button(
        row![
            sized_icon(Icon::Locate, theme::MUTED, 14.),
            text(label).size(12)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 9])
    .style(theme::secondary)
    .on_press_maybe((!checking).then_some(Message::DetectLanguageServer(language)));
    container(action)
        .id(format!("language-server-detect-{}", language.id()))
        .into()
}
