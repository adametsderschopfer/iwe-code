//! Display context-specific edits and preview changes that affect multiple files.
use crate::{
    app::{
        App, Message,
        editor::actions::{Browser, Event, message},
    },
    i18n::Key,
    ui::{
        context_menu, modal,
        theme::{self, iced},
    },
};
use iced::{
    Element, Length,
    keyboard::{self, key::Named},
    widget::{button, column, container, row, scrollable, space, text},
};

pub(super) fn overlay<'a>(
    app: &'a App,
    browser: &'a Browser,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let id = browser.id;
    if let Some(plan) = &browser.preview {
        return super::edit_preview::overlay(
            app,
            base,
            plan,
            browser
                .choices
                .get(browser.selected)
                .map(|choice| choice.display_title(app.i18n.language()).to_owned())
                .unwrap_or_else(|| app.i18n.text(Key::CodeActions)),
            Key::ApplyEdit,
            message(Event::Apply(id)),
            message(Event::Close),
        );
    }
    let mut content = column![
        text(app.i18n.text(Key::CodeActions))
            .font(theme::semibold())
            .size(16)
    ]
    .spacing(8);
    if let Some(status) = browser.status {
        content = content.push(text(app.i18n.text(status)).size(13));
    } else {
        let mut choices = column![].spacing(2);
        for (i, choice) in browser.choices.iter().enumerate() {
            choices = choices.push(
                button(
                    row![
                        text(choice.display_title(app.i18n.language())).size(14),
                        space::horizontal(),
                        text(&choice.source).size(12).style(theme::MUTED.text())
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .style(theme::action(i == browser.selected))
                .on_press(message(Event::Choose(id, i))),
            );
        }
        content = content.push(
            container(
                scrollable(choices)
                    .id("code-action-choices")
                    .style(theme::scroll),
            )
            .max_height(theme::SEARCH_RESULTS_HEIGHT),
        );
    }
    let view = modal::top_overlay(
        base,
        container(content).id("editor-code-actions").into(),
        theme::SEARCH_OVERLAY_WIDTH,
        theme::SEARCH_OVERLAY_TOP_INSET,
        message(Event::Close),
    );
    context_menu::on_key(view, move |key| {
        let keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modifiers,
            ..
        } = key
        else {
            return None;
        };
        if !modifiers.is_empty() {
            return None;
        }
        Some(message(match key {
            Named::Escape => Event::Close,
            Named::ArrowDown => Event::Step(true),
            Named::ArrowUp => Event::Step(false),
            Named::Enter if browser.status.is_none() => Event::Choose(id, browser.selected),
            _ => return None,
        }))
    })
}
