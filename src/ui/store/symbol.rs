//! Represent known language families with familiar marks and other packages by category.

use crate::{
    app::Message,
    domain::store::{Kind, Package},
    ui::{
        file_icons,
        icons::{Icon, sized_icon},
        theme::{self, iced},
    },
};
use iced::{Element, widget::container};

pub(super) fn for_kind(kind: Kind) -> (Icon, theme::Tone) {
    match kind {
        Kind::Module => (Icon::Cube, theme::ICON_CYAN),
        Kind::Theme => (Icon::Palette, theme::PURPLE),
        Kind::Language => (Icon::Code, theme::BLUE),
    }
}

pub(super) fn tile(item: &Package) -> Element<'_, Message> {
    if item.kind == Kind::Language {
        let extensions = item
            .detect
            .iter()
            .flat_map(|d| d.extensions.iter().map(String::as_str));
        return file_icons::language_tile(&item.id, extensions, 40.);
    }
    let (symbol, tone) = for_kind(item.kind);
    container(sized_icon(symbol, tone, 24.))
        .center(40)
        .style(theme::badge)
        .into()
}
