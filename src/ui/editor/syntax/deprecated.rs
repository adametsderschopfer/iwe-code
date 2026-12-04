//! Draw a strike through deprecated names without changing editor text or selection.
use crate::{
    domain::language::semantic::Tokens,
    ui::{
        editor::TEXT_PADDING,
        theme::{self, iced},
    },
};
use iced::{
    Point, Rectangle, Renderer, Size, Theme, mouse,
    widget::{canvas, text_editor},
};

pub(in crate::ui::editor) struct Deprecated<'a> {
    pub content: &'a text_editor::Content,
    pub tokens: &'a Tokens,
}

impl<M> canvas::Program<M, Theme> for Deprecated<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        palette: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let color = theme::MUTED.resolve(palette);
        self.content.with_editor(|editor| {
            let buffer = editor.buffer();
            let left = TEXT_PADDING - buffer.scroll().horizontal;
            for run in buffer.layout_runs() {
                let marked = self.tokens.deprecated(run.line_i);
                if marked.is_empty() {
                    continue;
                }
                let y = TEXT_PADDING + run.line_y - run.line_height * 0.20;
                for glyph in run.glyphs {
                    let i = marked.partition_point(|range| range.end <= glyph.start);
                    if marked.get(i).is_some_and(|range| range.start < glyph.end) {
                        frame.fill_rectangle(
                            Point::new(left + glyph.x, y),
                            Size::new(glyph.w, 1.),
                            color,
                        );
                    }
                }
            }
        });
        vec![frame.into_geometry()]
    }
}
