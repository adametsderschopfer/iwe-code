//! Draw diagnostic ranges and attach a measured hover card to the active range.

use crate::ui::theme::iced;
use crate::{
    domain::language::{Diagnostic, Position, byte_offset},
    ui::theme,
};
use iced::{
    Element, Length, Point, Rectangle, Renderer, Theme, mouse,
    widget::{canvas, stack, text_editor},
};
mod hint;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Underlines<'a> {
    content: &'a text_editor::Content,
    diagnostics: &'a [Diagnostic],
}

pub(super) fn view<'a, M: 'a>(
    content: &'a text_editor::Content,
    diagnostics: &'a [Diagnostic],
    show_hint: bool,
) -> Element<'a, M> {
    let layer = Underlines {
        content,
        diagnostics,
    };
    let lines = stack![canvas(layer).width(Length::Fill).height(Length::Fill)];
    if show_hint {
        lines.push(Element::new(hint::Hover(layer))).into()
    } else {
        lines.into()
    }
}

impl Underlines<'_> {
    fn regions(&self, pointer_y: Option<f32>, mut visit: impl FnMut(usize, Rectangle)) {
        self.content.with_editor(|editor| {
            let offset = super::TEXT_PADDING - editor.buffer().scroll().horizontal;
            for run in editor.buffer().layout_runs() {
                let top = super::TEXT_PADDING + run.line_top;
                if pointer_y.is_some_and(|y| y < top || y >= top + run.line_height) {
                    continue;
                }
                let line = run.text;
                for (index, diagnostic) in
                    self.diagnostics.iter().enumerate().filter(|(_, value)| {
                        value.range.start.line as usize <= run.line_i
                            && value.range.end.line as usize >= run.line_i
                    })
                {
                    let start = if diagnostic.range.start.line as usize == run.line_i {
                        byte_offset(
                            line,
                            Position {
                                line: 0,
                                character: diagnostic.range.start.character,
                            },
                        )
                        .unwrap_or(line.len())
                    } else {
                        0
                    };
                    let end = if diagnostic.range.end.line as usize == run.line_i {
                        byte_offset(
                            line,
                            Position {
                                line: 0,
                                character: diagnostic.range.end.character,
                            },
                        )
                        .unwrap_or(line.len())
                    } else {
                        line.len()
                    };
                    let mut left = f32::MAX;
                    let mut right = 0_f32;
                    for glyph in run
                        .glyphs
                        .iter()
                        .filter(|glyph| glyph.start < end && glyph.end > start)
                    {
                        left = left.min(glyph.x);
                        right = right.max(glyph.x + glyph.w);
                    }
                    if left < right {
                        let area = Rectangle {
                            x: offset + left,
                            y: top,
                            width: right - left,
                            height: run.line_height,
                        };

                        visit(index, area);
                    }
                }
            }
        });
    }
}

impl<M> canvas::Program<M, Theme> for Underlines<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let visible = Rectangle::with_size(bounds.size());
        self.regions(None, |index, area| {
            let Some(region) = area.intersection(&visible) else {
                return;
            };
            let bottom = area.y + area.height - 2.;
            let path = canvas::Path::new(|builder| {
                let mut x = region.x;
                builder.move_to(Point::new(x, bottom));
                let mut down = true;
                let right = region.x + region.width;
                while x < right {
                    x = (x + 2.).min(right);
                    builder.line_to(Point::new(x, bottom + if down { 2. } else { 0. }));
                    down = !down;
                }
            });
            let tone = if self.diagnostics[index].severity == Some(1) {
                theme::RED
            } else {
                theme::MUTED
            };
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(tone.resolve(theme))
                    .with_width(1.),
            );
        });
        vec![frame.into_geometry()]
    }
}
