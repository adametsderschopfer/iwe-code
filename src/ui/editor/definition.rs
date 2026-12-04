//! Select a definition or usage and show the surrounding source.

use crate::ui::theme::iced;
use crate::{
    app::{App, Message, editor::Event},
    i18n::{FluentArgs, Key},
    ui::{context_menu, theme},
};
use iced::{
    Element, Length,
    widget::{button, column, container, rich_text, row, rule, scrollable, space, text},
};

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    if app.editor.definitions.is_empty() {
        let pending = app.editor.location_search.is_some();
        let dismiss = Message::Editor(Event::DismissDefinitions);
        // The editor keeps its widget state and keyboard focus when the status appears or closes.
        let mut layers = iced::widget::stack![base];
        if pending {
            let status = row![
                text(app.i18n.text(Key::EditorSearchingLocations)).size(12),
                theme::text_button(app.i18n.text(Key::Cancel)).on_press(dismiss.clone())
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center);
            layers = layers.push(
                container(container(status).padding(4).style(theme::panel))
                    .align_right(Length::Fill)
                    .align_bottom(Length::Fill),
            );
        }
        return context_menu::on_key(layers, move |event| {
            (pending
                && matches!(
                    event,
                    iced::keyboard::Event::KeyPressed {
                        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                        ..
                    }
                ))
            .then(|| dismiss.clone())
        });
    }
    let anchor = app.editor_buffer().and_then(|buffer| {
        let cursor = buffer.content.cursor().position;
        buffer.content.with_editor(|editor| {
            let buffer = editor.buffer();
            buffer
                .layout_runs()
                .filter(|run| run.line_i == cursor.line)
                .find_map(|run| {
                    let glyph = run
                        .glyphs
                        .iter()
                        .find(|glyph| (glyph.start..glyph.end).contains(&cursor.column))
                        .or_else(|| run.glyphs.last().filter(|g| g.end == cursor.column))?;
                    Some(iced::Point::new(
                        (super::TEXT_PADDING + glyph.x - buffer.scroll().horizontal).max(0.),
                        super::TEXT_PADDING + run.line_top + run.line_height,
                    ))
                })
        })
    });
    let anchor = anchor.map(|mut p| {
        if let Some(buffer) = app.editor_buffer() {
            p.x = super::inlays::anchor_x(app, buffer.content.cursor().position.line, p.x);
        }
        p
    });
    let overlay = context_menu::overlay(
        base,
        anchor.unwrap_or(iced::Point::new(24., 48.)),
        iced::Size::new(560., 320.),
        move || {
            let mut rows = column![].spacing(2);
            let font = theme::selected_code_font(app.workspace.preferences.code_font);
            let palette = app.theme();
            let match_background = theme::CODE_SELECTION.resolve(&palette);
            for (index, definition) in app.editor.definitions.iter().enumerate() {
                let path = app
                    .workspace
                    .directory()
                    .and_then(|root| definition.path.strip_prefix(root).ok())
                    .unwrap_or(&definition.path);
                let location = format!("{}:{}", path.display(), definition.range.start.line + 1);
                let label: Element<'_, Message> = if let Some(excerpt) = &definition.excerpt {
                    let mut spans = crate::ui::code::emphasized_spans(
                        &excerpt.colors,
                        std::slice::from_ref(&excerpt.highlight),
                        match_background,
                        &palette,
                    );
                    for span in spans.iter_mut().filter(|span| span.highlight.is_some()) {
                        span.font = Some(iced::Font {
                            weight: iced::font::Weight::Bold,
                            ..font
                        });
                    }
                    column![
                        text(location).size(11).style(theme::MUTED.text()),
                        rich_text(spans)
                            .font(font)
                            .size(f32::from(app.workspace.preferences.code_size)),
                    ]
                    .spacing(3)
                    .into()
                } else {
                    text(format!(
                        "{location}{}",
                        definition
                            .context
                            .as_deref()
                            .map_or_else(String::new, |context| format!("  {context}"))
                    ))
                    .font(font)
                    .size(13)
                    .into()
                };
                rows = rows.push(
                    button(label)
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::action(index == app.editor.definition_selected))
                        .on_press(Message::Editor(Event::OpenDefinition(index))),
                );
            }
            let mut body = column![];
            if let Some(symbol) = &app.editor.usage_symbol {
                let mut args = FluentArgs::new();
                args.set("count", app.editor.definitions.len());
                body = body
                    .push(
                        container(
                            row![
                                text(symbol.as_str()).font(font).size(14),
                                space().width(Length::Fill),
                                text(app.i18n.format(Key::EditorUsageLocations, &args))
                                    .size(12)
                                    .style(theme::MUTED.text())
                            ]
                            .align_y(iced::Alignment::Center),
                        )
                        .padding([7, 12]),
                    )
                    .push(rule::horizontal(1));
            }
            body.push(
                container(
                    scrollable(rows)
                        .id("definition-locations")
                        .style(theme::scroll)
                        .height(Length::Shrink),
                )
                .max_height(300),
            )
            .into()
        },
        Message::Editor(Event::DismissDefinitions),
    );
    context_menu::on_key(overlay, move |event| {
        use iced::keyboard::{Event as KeyEvent, Key, key::Named};
        let KeyEvent::KeyPressed {
            key: Key::Named(key),
            ..
        } = event
        else {
            return None;
        };
        Some(Message::Editor(match key {
            Named::ArrowDown => Event::StepDefinition(true),
            Named::ArrowUp => Event::StepDefinition(false),
            Named::Enter => Event::OpenDefinition(app.editor.definition_selected),
            Named::Escape => Event::DismissDefinitions,
            _ => return None,
        }))
    })
}
