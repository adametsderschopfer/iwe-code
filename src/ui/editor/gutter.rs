//! Draw line numbers from the editor's actual layout and scroll position.

use crate::ui::theme::iced;
use crate::{
    app::{
        Message,
        editor::{Event, marks},
    },
    domain::editor::hunks,
    ui::theme,
};
use iced::{
    Point, Rectangle, Renderer, Theme, mouse,
    widget::{canvas, text_editor},
};

// Reserve the splitter's drag area beside the file tree.
const MARKER_START: f32 = theme::FILE_PANEL_RESIZE_GRAB + 2.;
const MARKER_WIDTH: f32 = 4.;
pub(super) const MARKER_LANE: f32 = MARKER_START + MARKER_WIDTH + 3.;

pub(super) const DEBUG_LANE: f32 = 16.;

pub(super) struct Gutter<'a> {
    pub content: &'a text_editor::Content,
    pub tab: u64,
    pub marks: &'a [hunks::Hunk],
    pub numbers: bool,
    pub breakpoint: Option<(u32, bool)>,
    pub execution: Option<u32>,
    pub size: f32,
    pub line_height: f32,
    pub font: iced::Font,
}

impl Gutter<'_> {
    fn hit(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let point = cursor.position_in(bounds)?;
        if !(MARKER_START - 2. ..=MARKER_LANE).contains(&point.x) {
            return None;
        }
        self.content.with_editor(|editor| {
            let line = editor.buffer().layout_runs().find(|run| {
                let top = super::TEXT_PADDING + run.line_top;
                point.y >= top && point.y < top + run.line_height
            })?;
            hunks::at(self.marks, line.line_i)
        })
    }
}

impl canvas::Program<Message, Theme> for Gutter<'_> {
    type State = ();

    fn mouse_interaction(
        &self,
        _: &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.hit(bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn update(
        &self,
        _: &mut (),
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if matches!(
            event,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) {
            let index = self.hit(bounds, cursor)?;
            return Some(
                canvas::Action::publish(Message::Editor(Event::Marks(marks::Event::Show(
                    self.tab,
                    index,
                    cursor.position()?,
                ))))
                .and_capture(),
            );
        }
        None
    }

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            theme::EDITOR_GUTTER.resolve(theme),
        );
        frame.with_clip(Rectangle::with_size(bounds.size()), |frame| {
            self.content.with_editor(|editor| {
                let mut previous = None;
                for line in editor.buffer().layout_runs() {
                    if previous != Some(line.line_i) {
                        previous = Some(line.line_i);
                        let row = line.line_i as u32;
                        let y = super::TEXT_PADDING + line.line_top + line.line_height * 0.5;
                        if let Some((_, verified)) = self.breakpoint.filter(|(at, _)| *at == row) {
                            let point = canvas::Path::circle(Point::new(MARKER_LANE + 4., y), 3.3);
                            if verified {
                                frame.fill(&point, theme::RED.resolve(theme));
                            } else {
                                frame.stroke(
                                    &point,
                                    canvas::Stroke::default()
                                        .with_width(1.3)
                                        .with_color(theme::RED.resolve(theme)),
                                );
                            }
                        }
                        if self.execution == Some(row) {
                            let x = MARKER_LANE + 9.;
                            let arrow = canvas::Path::new(|b| {
                                b.move_to(Point::new(x, y - 4.));
                                b.line_to(Point::new(x + 5., y));
                                b.line_to(Point::new(x, y + 4.));
                                b.close();
                            });
                            frame.fill(&arrow, theme::BLUE.resolve(theme));
                        }
                    }
                    if let Some(index) = hunks::at(self.marks, line.line_i) {
                        let hunk = &self.marks[index];
                        let color = if hunk.old.is_empty() {
                            theme::GIT_ADDED
                        } else if hunk.new.is_empty() {
                            theme::GIT_REMOVED
                        } else {
                            theme::DIFF_MODIFIED
                        };
                        frame.fill_rectangle(
                            Point::new(MARKER_START, super::TEXT_PADDING + line.line_top),
                            iced::Size::new(
                                MARKER_WIDTH,
                                if hunk.new.is_empty() {
                                    4.
                                } else {
                                    line.line_height
                                },
                            ),
                            color.resolve(theme),
                        );
                    }
                    if !self.numbers {
                        continue;
                    }
                    frame.fill_text(canvas::Text {
                        content: (line.line_i + 1).to_string(),
                        position: Point::new(
                            bounds.width - 8.,
                            super::TEXT_PADDING + line.line_top,
                        ),
                        color: theme::EDITOR_LINE_NUMBER.resolve(theme),
                        size: self.size.into(),
                        line_height: iced::widget::text::LineHeight::Relative(self.line_height),
                        font: self.font,
                        align_x: iced::widget::text::Alignment::Right,
                        ..Default::default()
                    });
                }
            });
        });
        vec![frame.into_geometry()]
    }
}
