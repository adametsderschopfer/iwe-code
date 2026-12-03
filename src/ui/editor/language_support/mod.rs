//! Present recommended language packages and confirmed setup issues above the active document.

use crate::ui::theme::iced;
use crate::{
    app::{App, Message, editor::Event},
    i18n::{FluentArgs, Key},
    ui::{
        ellipsis, file_icons,
        icons::{Icon, sized_icon},
        presentation::{IconButton, divider},
        theme, tooltip,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{Column, button, column, container, responsive, row, space, text},
};
use std::fmt;

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq)]
struct PackageChoice<'a> {
    id: &'a str,
    name: &'a str,
    extensions: &'a [String],
}

impl fmt::Display for PackageChoice<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

pub(super) fn available(app: &App) -> impl Iterator<Item = &crate::domain::store::Package> {
    let preview = app.preview();
    let suggestions: &[String] = if preview.language_suggestions_dismissed || preview.path.is_none()
    {
        &[]
    } else {
        &app.editor.recommended
    };
    suggestions
        .iter()
        .filter(|id| !app.store.registry.packages.contains_key(*id))
        .filter_map(|id| {
            app.store
                .catalog
                .as_ref()?
                .packages
                .iter()
                .find(|package| &package.id == id)
        })
        .filter(|package| {
            package.kind == crate::domain::store::Kind::Language && package.compatible()
        })
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    let choices: Vec<_> = available(app)
        .map(|package| PackageChoice {
            id: &package.id,
            name: package.name.resolve(app.i18n.language().code()),
            extensions: package
                .detect
                .as_ref()
                .map_or(&[], |selector| selector.extensions.as_slice()),
        })
        .collect();
    let setup = app.language_status().and_then(|(key, detail)| {
        setup_action(app, key, detail).map(|action| (key, detail, action))
    });
    if choices.is_empty() && setup.is_none() {
        // A fixed zero height removes this child from Column and resets the following editor.
        return space().into();
    }
    responsive(move |size| {
        let compact = size.width < 375.;
        let mut notices = Column::new();
        if let Some((key, detail, (label, message))) = &setup {
            notices = notices.push(notice(
                mark(Icon::Warning, theme::YELLOW),
                app.i18n.text(*key),
                detail.map(str::to_owned),
                action(
                    app.i18n.text(*label),
                    message.clone(),
                    "editor-language-setup-action",
                ),
                None,
                compact,
            ));
        }
        if !choices.is_empty() {
            if setup.is_some() {
                notices = notices.push(divider());
            }
            notices = notices.push(recommendations(app, &choices, compact));
        }
        container(container(notices).width(Length::Fill).style(theme::tooltip))
            .id("editor-language-notices")
            .padding([5, 8])
            .width(Length::Fill)
            .into()
    })
    .height(Length::Shrink)
    .into()
}

fn setup_action(app: &App, key: Key, detail: Option<&str>) -> Option<(Key, Message)> {
    let settings = Message::Editor(Event::OpenLanguageSettings);
    Some(match key {
        Key::PackProgramMissing => (
            Key::EditorConfigureServer,
            detail.map_or(settings, |name| {
                Message::ShowLanguageServer(name.to_owned())
            }),
        ),
        Key::PackInterpreterMissing if app.workspace.directory().is_some() => (
            Key::EditorChooseInterpreter,
            Message::ChoosePythonInterpreter,
        ),
        Key::PackAdapterMissing => detail.filter(|id| !id.is_empty()).map_or(
            (
                Key::EditorOpenPackageStore,
                Message::Editor(Event::OpenLanguageStore),
            ),
            |id| {
                (
                    Key::EditorViewPackage,
                    Message::Editor(Event::OpenSuggested(id.to_owned())),
                )
            },
        ),
        Key::PackDependencyMissing | Key::PackProjectDependencies => project_manifest(app)
            .map_or((Key::EditorReviewSetup, settings), |path| {
                (Key::EditorOpenManifest, Message::OpenFile(path.to_owned()))
            }),
        Key::PackServerVersion => (Key::EditorReviewSetup, settings),
        _ => return None,
    })
}

fn project_manifest(app: &App) -> Option<&std::path::Path> {
    let root = app.workspace.directory()?;
    let parent = app.preview().path.as_ref()?.parent()?;
    for directory in parent.ancestors().take_while(|dir| dir.starts_with(root)) {
        // An unindexed directory can contain a nearer manifest in a monorepo.
        let entries = app.tree.get(directory)?;
        if let Some(manifest) = entries
            .iter()
            .find(|entry| entry.name == "package.json" && !entry.directory)
        {
            return Some(&manifest.path);
        }
    }
    None
}

fn recommendations<'a>(
    app: &'a App,
    choices: &[PackageChoice<'a>],
    compact: bool,
) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let (symbol, title, detail, control) = if let [item] = choices {
        let preview = app.preview();
        let filename = preview
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map_or_else(
                || preview.title.as_str().into(),
                |name| name.to_string_lossy(),
            );
        let mut args = FluentArgs::new();
        args.set("name", filename.as_ref());
        (
            file_icons::language_tile(item.id, item.extensions.iter().map(String::as_str), 28.),
            item.name.to_owned(),
            app.i18n.format(Key::RecommendedPacks, &args),
            action(
                t(Key::EditorViewPackage),
                Message::Editor(Event::OpenSuggested(item.id.to_owned())),
                "editor-view-package",
            ),
        )
    } else {
        let label = t(Key::EditorChoosePackage);
        let width = ellipsis::measured_width(&label, 12.) + 44.;
        let select = theme::Select::Compact
            .view(choices.to_vec(), None::<PackageChoice<'a>>, |item| {
                Message::Editor(Event::OpenSuggested(item.id.to_owned()))
            })
            .width(width)
            .placeholder(label);
        (
            mark(Icon::Code, theme::BLUE),
            t(Key::EditorSuggestedPackages),
            choices
                .iter()
                .map(|item| item.name)
                .collect::<Vec<_>>()
                .join(", "),
            container(select).id("editor-choose-package").into(),
        )
    };
    let dismiss = container(IconButton::Compact.view(
        &app.i18n,
        Icon::Close,
        Key::EditorDismissSuggestion,
        Some(Message::Editor(Event::DismissLanguageRecommendation(
            app.preview().id,
        ))),
    ))
    .id("editor-dismiss-language-suggestion")
    .into();
    notice(symbol, title, Some(detail), control, Some(dismiss), compact)
}

fn action<'a>(label: String, message: Message, id: &'static str) -> Element<'a, Message> {
    container(
        button(
            row![
                text(label).size(12),
                sized_icon(Icon::Right, theme::MUTED, 12.)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 9])
        .style(theme::secondary)
        .on_press(message),
    )
    .id(id)
    .into()
}

fn notice<'a>(
    symbol: Element<'a, Message>,
    title: String,
    detail: Option<String>,
    action: Element<'a, Message>,
    dismiss: Option<Element<'a, Message>>,
    compact: bool,
) -> Element<'a, Message> {
    let mut info = column![text(title).size(13).font(theme::semibold())]
        .width(Length::Fill)
        .spacing(2);
    if let Some(detail) = detail {
        info = info.push(tooltip::view(
            container(ellipsis::text(detail.clone(), 12.)).style(|selected| container::Style {
                text_color: Some(theme::MUTED.resolve(selected)),
                ..Default::default()
            }),
            text(detail).size(12),
            tooltip::Position::Bottom,
        ));
    }
    let content = if compact {
        row![symbol, info.push(action).spacing(4)]
            .align_y(Alignment::Start)
            .spacing(9)
    } else {
        row![symbol, info, action]
            .align_y(Alignment::Center)
            .spacing(9)
    };
    container(content.extend(dismiss))
        .padding([6, 9])
        .width(Length::Fill)
        .into()
}

fn mark(symbol: Icon, tone: theme::Tone) -> Element<'static, Message> {
    container(sized_icon(symbol, tone, 16.))
        .center(28)
        .style(move |selected| container::Style {
            background: Some(tone.resolve(selected).scale_alpha(0.12).into()),
            ..theme::badge(selected)
        })
        .into()
}
