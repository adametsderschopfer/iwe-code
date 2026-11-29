//! Shared vertical toolbar for workspace tool windows.
use super::{
    icons::{Icon, sized_icon},
    theme, tooltip,
};
use iced::{
    Element, Length,
    widget::{Column, button, container, row, scrollable, text},
};

use crate::ui::theme::iced;
pub(crate) const WIDTH: f32 = 42.;
pub(crate) const LABELED_WIDTH: f32 = 146.;
pub(crate) const GAP: f32 = 2.;

pub(crate) fn item<'a, M: Clone + 'a>(
    id: &'static str,
    symbol: Icon,
    label: String,
    active: bool,
    message: Option<M>,
) -> Element<'a, M> {
    item_with_label(id, symbol, label, active, message, false)
}

pub(crate) fn item_with_label<'a, M: Clone + 'a>(
    id: &'static str,
    symbol: Icon,
    label: String,
    active: bool,
    message: Option<M>,
    labeled: bool,
) -> Element<'a, M> {
    let color = if active { theme::BLUE } else { theme::MUTED };
    let icon = sized_icon(symbol, color, 16.);
    let content: Element<'a, M> = if labeled {
        row![icon, super::ellipsis::text(label.clone(), 12.)]
            .spacing(7)
            .align_y(iced::Alignment::Center)
            .into()
    } else {
        container(icon).center_x(Length::Fill).into()
    };
    tooltip::view(
        container(
            button(content)
                .width(Length::Fill)
                .padding([7, if labeled { 7 } else { 0 }])
                .on_press_maybe(message)
                .style(theme::tree_item(active)),
        )
        .id(id),
        text(label).size(12),
        tooltip::Position::Right,
    )
    .into()
}

pub(crate) fn view<'a, M: 'a>(
    id: &'static str,
    scroll_id: &'static str,
    items: Column<'a, M>,
) -> Element<'a, M> {
    view_with_width(id, scroll_id, items, WIDTH)
}

pub(crate) fn view_with_width<'a, M: 'a>(
    id: &'static str,
    scroll_id: &'static str,
    items: Column<'a, M>,
    width: f32,
) -> Element<'a, M> {
    container(
        scrollable(items.spacing(GAP).padding(3))
            .id(scroll_id)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .height(Length::Fill)
            .style(theme::scroll),
    )
    .id(id)
    .width(width)
    .height(Length::Fill)
    .style(theme::surface)
    .into()
}
