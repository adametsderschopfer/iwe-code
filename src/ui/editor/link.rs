//! Show a definition link over the shaped glyphs that the pointer actually touches.

use super::TEXT_PADDING;
use crate::{
    app::{
        Message,
        editor::{Buffer, Event, Target, definition::Symbol},
    },
    ui::theme::{self, iced},
};
use iced::{Point, Rectangle, Renderer, Size, Theme, keyboard, mouse, widget::canvas, window};
use std::{
    ops::Range,
    sync::{Arc, Weak},
};

pub(super) struct Link<'a> {
    pub buffer: &'a Buffer,
    pub tab: u64,
    pub enabled: bool,
    pub command: bool,
    pub resolved: Option<&'a Symbol>,
}

#[derive(Default)]
pub(super) struct State {
    command: Option<bool>,
    reported: Option<(u64, Weak<String>, Symbol)>,
}

fn symbol_range(line: &str, index: usize) -> Option<Range<usize>> {
    let name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let (before, after) = line.split_at_checked(index)?;
    let current = after.chars().next()?;
    if !name(current) && current != '-' {
        return None;
    }
    // A custom element can include hyphens. An expression such as a-b has two names.
    let tag_char = |c| name(c) || c == '-';
    let prefix = before.trim_end_matches(tag_char);
    let tag = prefix.ends_with('<') || prefix.ends_with("</");
    let part = |c| name(c) || (tag && c == '-');
    if !part(current) {
        return None;
    }
    let start = before.trim_end_matches(part).len();
    let end = line.len() - after.trim_start_matches(part).len();
    Some(start..end)
}

impl Link<'_> {
    fn hit(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<(Symbol, Rectangle)> {
        if !self.enabled || !matches!(self.buffer.target, Target::Local(_)) {
            return None;
        }
        let point = cursor.position_in(bounds)?;
        let clip = Rectangle::with_size(bounds.size()).shrink(TEXT_PADDING);
        if !clip.contains(point) {
            return None;
        }
        self.buffer.content.with_editor(|editor| {
            let buffer = editor.buffer();
            let run = buffer.layout_runs().find(|run| {
                let y = TEXT_PADDING + run.line_top;
                (y..y + run.line_height).contains(&point.y)
            })?;
            let dx = TEXT_PADDING - buffer.scroll().horizontal;
            let x = point.x - dx;
            let glyph = run
                .glyphs
                .iter()
                .find(|glyph| (glyph.x..glyph.x + glyph.w).contains(&x))?;
            let bytes = symbol_range(run.text, glyph.start)?;
            let mut left = f32::INFINITY;
            let mut right = f32::NEG_INFINITY;
            for glyph in run
                .glyphs
                .iter()
                .filter(|g| g.start < bytes.end && g.end > bytes.start)
            {
                left = left.min(glyph.x);
                right = right.max(glyph.x + glyph.w);
            }
            let area = Rectangle {
                x: left + dx,
                y: TEXT_PADDING + run.line_top + run.line_height - 2.,
                width: right - left,
                height: 1.,
            };
            Some((
                Symbol {
                    line: run.line_i,
                    bytes,
                },
                area,
            ))
        })
    }

    fn underline(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Rectangle> {
        let resolved = self
            .resolved
            .filter(|_| state.command.unwrap_or(self.command))?;
        let (symbol, area) = self.hit(bounds, cursor)?;
        (&symbol == resolved).then_some(area)
    }
}

impl canvas::Program<Message, Theme> for Link<'_> {
    type State = State;
    fn update(
        &self,
        state: &mut State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let mut clear = false;
        match event {
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.command = Some(*modifiers == keyboard::Modifiers::COMMAND);
            }
            canvas::Event::Window(window::Event::Unfocused) => state.command = Some(false),
            canvas::Event::Mouse(mouse::Event::CursorLeft | mouse::Event::WheelScrolled { .. }) => {
                clear = true
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {}
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if state.command.unwrap_or(self.command) =>
            {
                let (symbol, _) = self.hit(bounds, cursor)?;
                return Some(
                    canvas::Action::publish(Message::Editor(Event::ClickDefinition(
                        self.tab, symbol,
                    )))
                    .and_capture(),
                );
            }
            _ => return None,
        }
        let hit = (state.command.unwrap_or(self.command) && !clear)
            .then(|| self.hit(bounds, cursor))
            .flatten()
            .map(|(symbol, _)| symbol);
        if let Some((tab, snapshot, symbol)) = &state.reported
            && *tab == self.tab
            && snapshot.ptr_eq(&Arc::downgrade(&self.buffer.document.text))
            && Some(symbol) == hit.as_ref()
        {
            return None;
        }
        if hit.is_none() && state.reported.is_none() {
            return None;
        }
        state.reported = hit.as_ref().map(|symbol| {
            (
                self.tab,
                Arc::downgrade(&self.buffer.document.text),
                symbol.clone(),
            )
        });
        Some(canvas::Action::publish(Message::Editor(
            Event::PointAtDefinition(self.tab, hit),
        )))
    }

    fn mouse_interaction(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.underline(state, bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some(area) = self.underline(state, bounds, cursor) else {
            return Vec::new();
        };
        let clip = Rectangle::with_size(bounds.size()).shrink(TEXT_PADDING);
        let Some(area) = area.intersection(&clip) else {
            return Vec::new();
        };
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::new(area.x, area.y),
            Size::new(area.width, area.height),
            theme::BLUE.resolve(theme),
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests;
