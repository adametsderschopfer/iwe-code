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
use iced::{
    Element,
    widget::{container, text},
};

pub(super) fn for_kind(kind: Kind) -> (Icon, theme::Tone) {
    match kind {
        Kind::Module => (Icon::Cube, theme::ICON_CYAN),
        Kind::Theme => (Icon::Palette, theme::PURPLE),
        Kind::Language => (Icon::Code, theme::BLUE),
    }
}

pub(super) fn tile(item: &Package) -> Element<'_, Message> {
    let (symbol, tone) = for_kind(item.kind);
    let language_mark = if item.kind == Kind::Language {
        // Frameworks sharing their primary file extension need a distinct mark.
        let mark = match item.id.as_str() {
            "angular" => Some(("A", theme::RED)),
            "django" => Some(("dj", theme::GREEN)),
            "laravel" => Some(("La", theme::ICON_ORANGE)),
            "next" => Some(("N", theme::TEXT)),
            "php" => Some(("php", theme::PURPLE)),
            _ => None,
        };
        mark.map(|(letters, tone)| {
            text(letters)
                .size(18)
                .font(theme::semibold())
                .style(tone.text())
                .into()
        })
        .or_else(|| {
            item.detect
                .as_ref()?
                .extensions
                .iter()
                .find_map(|ext| file_icons::extension(ext, 26.))
        })
    } else {
        None
    };
    container(language_mark.unwrap_or_else(|| sized_icon(symbol, tone, 24.)))
        .center(40)
        .style(theme::badge)
        .into()
}
