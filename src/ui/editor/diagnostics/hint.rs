//! Render wrapped diagnostic text in editor coordinates with the native text renderer.

use super::Underlines;
use crate::ui::{theme, theme::iced};
use iced::{
    Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer,
        text::{self, Paragraph as _, Renderer as _},
        widget::{Id, Operation, Tree, tree},
    },
    alignment, mouse,
};
use std::cell::RefCell;

const EDGE: f32 = 4.;
const GAP: f32 = 5.;
const INSET: f32 = 10.;
const LINE: f32 = 18.;
const MAX_WIDTH: f32 = 460.;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

pub(super) struct Hover<'a>(pub(super) Underlines<'a>);

struct Card {
    index: usize,
    message: String,
    anchor: Rectangle,
    width: f32,
    font: Font,
    paragraph: Paragraph,
    bounds: Rectangle,
    offset: f32,
    overflow: f32,
}

impl Card {
    fn new(index: usize, message: &str, anchor: Rectangle, width: f32, font: Font) -> Self {
        let paragraph = Paragraph::with_text(text::Text {
            content: message,
            bounds: Size::new(width, f32::INFINITY),
            size: 13.into(),
            line_height: text::LineHeight::Absolute(LINE.into()),
            font,
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::WordOrGlyph,
        });
        Self {
            index,
            message: message.to_owned(),
            anchor,
            width,
            font,
            paragraph,
            bounds: Rectangle::default(),
            offset: 0.,
            overflow: 0.,
        }
    }

    fn position(&mut self, pane: Rectangle) {
        let width = (self.paragraph.min_width().ceil() + 2. * INSET).min(pane.width);
        let requested = self.paragraph.min_height().ceil() + 2. * INSET;
        let above = (self.anchor.y - GAP - pane.y).max(0.);
        let below = (pane.y + pane.height - self.anchor.y - self.anchor.height - GAP).max(0.);
        let place_below = below >= requested || below >= above;
        let available = if place_below { below } else { above };
        // In a very short pane the card may cover its anchor to keep one full line readable.
        let height = requested
            .min(available.max(LINE + 2. * INSET))
            .min(pane.height);
        let y = if place_below {
            self.anchor.y + self.anchor.height + GAP
        } else {
            self.anchor.y - GAP - height
        };
        self.bounds = Rectangle {
            x: self
                .anchor
                .x
                .clamp(pane.x, (pane.x + pane.width - width).max(pane.x)),
            y: y.clamp(pane.y, (pane.y + pane.height - height).max(pane.y)),
            width,
            height,
        };
        self.overflow = (requested - height).max(0.);
        self.offset = self.offset.clamp(0., self.overflow);
    }
}

type State = RefCell<Option<Card>>;

impl<M> Widget<M, Theme, Renderer> for Hover<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                shell.request_redraw()
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let mut state = tree.state.downcast_ref::<State>().borrow_mut();
                if let Some(card) = state.as_mut()
                    && card.overflow > 0.
                    && cursor.is_over(card.bounds)
                {
                    let y = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => y * LINE,
                        mouse::ScrollDelta::Pixels { y, .. } => *y,
                    };
                    card.offset = (card.offset - y).clamp(0., card.overflow);
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let mut state = tree.state.downcast_ref::<State>().borrow_mut();
        let Some(pane) = bounds.intersection(viewport).map(|rect| rect.shrink(EDGE)) else {
            *state = None;
            return;
        };
        let width = pane.width.min(MAX_WIDTH) - 2. * INSET;
        if width < 1. || pane.height <= 2. * INSET || !cursor.is_over(pane) {
            *state = None;
            return;
        }
        let Some(pointer) = cursor.position_in(bounds) else {
            return;
        };
        let held = state
            .as_ref()
            .filter(|card| cursor.is_over(card.bounds.expand(GAP)))
            .map(|card| (card.index, card.anchor));
        let y = held.map_or(pointer.y, |(_, anchor)| anchor.center_y() - bounds.y);
        let mut hit = None;
        self.0.regions(Some(y), |index, local| {
            let anchor = local + Vector::new(bounds.x, bounds.y);
            if cursor.is_over(anchor) || held == Some((index, anchor)) {
                hit = Some((index, anchor));
            }
        });
        let Some((index, anchor)) = hit else {
            *state = None;
            return;
        };
        let diagnostic = &self.0.diagnostics[index];
        if diagnostic.message.is_empty() {
            *state = None;
            return;
        }
        let message = diagnostic.origin().map_or_else(
            || std::borrow::Cow::Borrowed(diagnostic.message.as_str()),
            |origin| std::borrow::Cow::Owned(format!("{origin}\n{}", diagnostic.message)),
        );
        let font = theme::font();
        let unchanged = state.as_ref().is_some_and(|card| {
            card.index == index
                && card.message == *message
                && card.width == width
                && card.font == font
        });
        if !unchanged {
            *state = Some(Card::new(index, &message, anchor, width, font));
        }
        let Some(card) = state.as_mut() else { return };
        card.anchor = anchor;
        card.position(pane);
        let style = theme::tooltip(theme);
        let ink = theme::TEXT.resolve(theme);
        renderer.fill_quad(
            renderer::Quad {
                bounds: card.bounds,
                border: style.border,
                ..Default::default()
            },
            theme::ELEVATED.resolve(theme),
        );
        let inner = card.bounds.shrink(INSET);
        renderer.fill_paragraph(
            &card.paragraph,
            Point::new(inner.x, inner.y - card.offset),
            ink,
            inner,
        );
        if card.overflow > 0. {
            let track = inner.height;
            let thumb = (track * track / (track + card.overflow)).max(8.).min(track);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: card.bounds.x + card.bounds.width - 5.,
                        y: inner.y + (track - thumb) * card.offset / card.overflow,
                        width: 2.,
                        height: thumb,
                    },
                    ..Default::default()
                },
                theme::MUTED.resolve(theme),
            );
        }
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        _: Layout<'_>,
        _: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(card) = tree.state.downcast_ref::<State>().borrow().as_ref() {
            operation.text(
                Some(&Id::new("editor-diagnostic-hover")),
                card.bounds,
                &card.message,
            );
        }
    }
}
