//! Show the active call chain, its next level, and exact source locations.
use crate::{
    app::{
        App, Message,
        editor::hierarchy::{Browser, Event, message},
    },
    i18n::Key,
    infrastructure::language_server::service::hierarchy::Direction,
    ui::{
        context_menu, ellipsis, modal,
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length,
    keyboard::{self, key::Named},
    widget::{button, column, container, row, rule, scrollable, space, text},
};

pub(super) fn overlay<'a>(
    app: &'a App,
    browser: &'a Browser,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let mut header = row![
        text(t(Key::CallHierarchy)).font(theme::semibold()),
        space::horizontal()
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if browser.can_go_back() {
        header =
            header.push(theme::text_button(t(Key::NavigateBack)).on_press(message(Event::Back)));
    }
    header =
        header.push(theme::text_button(t(Key::HierarchyClose)).on_press(message(Event::Close)));
    let mut content = column![header].spacing(8);
    if !browser.trail.is_empty() {
        let chain = browser
            .trail
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(" › ");
        content = content.push(
            text(chain)
                .font(theme::selected_code_font(
                    app.workspace.preferences.code_font,
                ))
                .size(14),
        );
        let mut directions = row![].spacing(4);
        for (dir, key) in [
            (Direction::Incoming, Key::HierarchyIncoming),
            (Direction::Outgoing, Key::HierarchyOutgoing),
        ] {
            directions = directions.push(
                button(text(t(key)).size(13))
                    .style(theme::action(browser.direction == dir))
                    .on_press(message(Event::Direction(dir))),
            );
        }
        content = content.push(directions);
    }
    if let Some(key) = browser.status {
        content = content.push(text(t(key)).size(13).style(theme::MUTED.text()));
        if key == Key::EditorAnalysisPending {
            content =
                content.push(theme::text_button(t(Key::Retry)).on_press(message(Event::Start)));
        }
    }
    let root = app.workspace.directory();
    if !browser.rows.is_empty() {
        let mut rows = column![].spacing(2);
        for (i, entry) in browser.rows.iter().enumerate() {
            let path = root
                .and_then(|p| entry.path.strip_prefix(p).ok())
                .unwrap_or(&entry.path);
            let place = format!("{}:{}", path.display(), entry.selection.start.line + 1);
            let label = row![
                ellipsis::text(&entry.name, 14.),
                space::horizontal(),
                text(place).size(12).style(theme::MUTED.text())
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            rows = rows.push(
                button(label)
                    .width(Length::Fill)
                    .style(theme::action(i == browser.selected))
                    .on_press(message(Event::Select(i))),
            );
        }
        content = content.push(
            container(
                scrollable(rows)
                    .id("hierarchy-results")
                    .style(theme::scroll),
            )
            .max_height(theme::SEARCH_RESULTS_HEIGHT),
        );
        let selected = browser.selected;
        content = content.push(
            row![
                theme::text_button(t(Key::HierarchyOpen)).on_press(message(Event::Open(selected))),
                theme::text_button(t(Key::HierarchyExplore))
                    .on_press(message(Event::Explore(selected)))
            ]
            .spacing(6),
        );
        if let Some(entry) = browser.rows.get(selected).filter(|s| !s.sites.is_empty()) {
            let mut sites = column![
                text(t(Key::HierarchySites))
                    .size(12)
                    .style(theme::MUTED.text())
            ];
            for (i, range) in entry.sites.iter().enumerate() {
                sites = sites.push(
                    theme::text_button(format!(
                        "{}:{}",
                        range.start.line + 1,
                        range.start.character + 1
                    ))
                    .on_press(message(Event::Site(i))),
                );
            }
            content = content
                .push(rule::horizontal(1))
                .push(container(scrollable(sites)).max_height(84));
        }
    }
    let view = modal::top_overlay(
        base,
        container(content).id("editor-call-hierarchy").into(),
        theme::SEARCH_OVERLAY_WIDTH,
        theme::SEARCH_OVERLAY_TOP_INSET,
        message(Event::Close),
    );
    context_menu::on_key(view, move |event| {
        let keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if modifiers.alt() {
            return match key {
                Named::ArrowLeft => Some(message(Event::Direction(Direction::Incoming))),
                Named::ArrowRight => Some(message(Event::Direction(Direction::Outgoing))),
                Named::Enter => Some(message(Event::Site(0))),
                _ => None,
            };
        }
        if !modifiers.is_empty() {
            return None;
        }
        let i = browser.selected;
        Some(message(match key {
            Named::ArrowUp => Event::Step(false),
            Named::ArrowDown => Event::Step(true),
            Named::ArrowLeft => Event::Back,
            Named::ArrowRight => Event::Explore(i),
            Named::Enter if browser.status == Some(Key::EditorAnalysisPending) => Event::Start,
            Named::Enter => Event::Open(i),
            Named::Escape => Event::Close,
            _ => return None,
        }))
    })
}
