//! Show the active document status and relevant project interpreter settings.

use super::{executable, matches_search, path_action};
use crate::{
    app::{App, Message},
    domain::language::Language,
    i18n::Key,
    ui::{
        ellipsis,
        icons::{Icon, sized_icon},
        presentation::IconButton,
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{column, container, row, text},
};
use std::path::Path;

fn python_project(app: &App, root: &Path) -> bool {
    if app
        .preview()
        .path
        .as_deref()
        .is_some_and(|path| Language::for_path(path) == Some(Language::Python))
    {
        return true;
    }
    app.tree.get(root).into_iter().flatten().any(|entry| {
        !entry.directory
            && (entry
                .path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("py") || ext.eq_ignore_ascii_case("pyi")
                })
                || matches!(
                    entry.name.as_str(),
                    "pyproject.toml"
                        | "pyrightconfig.json"
                        | "requirements.txt"
                        | "Pipfile"
                        | "poetry.lock"
                        | "uv.lock"
                ))
    })
}

pub(super) fn interpreter<'a>(app: &'a App, query: &str) -> Option<Element<'a, Message>> {
    let root = app.workspace.directory()?;
    let t = |key| app.i18n.text(key);
    let label = t(Key::PythonInterpreter);
    let path = app
        .workspace
        .preferences
        .python_interpreters
        .get(root)
        .map(|p| p.to_string_lossy());
    if !matches_search(
        query,
        app.language_server_settings.custom_only,
        path.as_deref(),
        &[&label, "python"],
    ) || (query.is_empty() && path.is_none() && !python_project(app, root))
    {
        return None;
    }
    let mut actions = row![path_action(
        app,
        Message::ChoosePythonInterpreter,
        "project-interpreter"
    )]
    .spacing(5)
    .align_y(Alignment::Center);
    if path.is_some() {
        actions = actions.push(IconButton::Tool.view(
            &app.i18n,
            Icon::Refresh,
            Key::LanguageServerResetPath,
            Some(Message::ResetPythonInterpreter),
        ));
    }
    let value = path.map_or_else(
        || {
            text(t(Key::LanguageServerAutomatic))
                .size(12)
                .style(theme::MUTED.text())
                .into()
        },
        executable,
    );
    let name = root
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    let body = column![
        row![
            sized_icon(Icon::Folder, theme::MUTED, 14.),
            text(t(Key::LanguageServerProject))
                .size(12)
                .style(theme::MUTED.text()),
            ellipsis::text(name, 12.)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            column![text(label).size(14).font(theme::semibold()), value]
                .spacing(3)
                .width(Length::Fill),
            actions
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    ]
    .spacing(8);
    Some(
        container(
            container(body)
                .width(Length::Fill)
                .padding([10, 12])
                .style(theme::badge),
        )
        .padding([10, 0])
        .width(Length::Fill)
        .into(),
    )
}

pub(super) fn file_status<'a>(app: &'a App, query: &str) -> Option<Element<'a, Message>> {
    let (status, detail) = app.language_status()?;
    let mut message = app.i18n.text(status);
    if let Some(detail) = detail {
        message.push(' ');
        message.push_str(detail);
    }
    let name = app
        .preview()
        .path
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if app.language_server_settings.custom_only
        || !matches_search(query, false, None, &[name, &message])
    {
        return None;
    }
    let mut body = column![].spacing(3);
    if !name.is_empty() {
        body = body.push(ellipsis::text_with_font(name, 13., theme::semibold()));
    }
    body = body.push(text(message).size(12));
    Some(
        container(
            row![
                sized_icon(Icon::Warning, theme::YELLOW, 16.),
                body.width(Length::Fill)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .id("language-server-file-status")
        .padding([10, 0])
        .width(Length::Fill)
        .into(),
    )
}
