//! Place virtual labels between source glyphs and translate pointer positions back to source.
use super::TEXT_PADDING;
use crate::{
    app::{App, editor::Buffer},
    domain::language::inlays::{Hints, Kind},
    ui::theme::{self, iced},
};
use iced::{
    Font, Point, Size,
    advanced::{
        graphics::text::Paragraph,
        text::{self, Paragraph as _},
    },
    alignment,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

mod widget;
pub(super) use widget::wrap;

pub(super) fn anchor_x(app: &App, line: usize, x: f32) -> f32 {
    app.editor_buffer().map_or(x, |buffer| {
        LayoutMap::new(
            app,
            buffer,
            app.current_diagnostic_report()
                .filter(|r| std::sync::Arc::ptr_eq(&r.text, &buffer.document.text))
                .and_then(|r| r.hints.as_deref()),
        )
        .visual_x(line, x)
    })
}

pub(super) struct LayoutMap<'a> {
    buffer: &'a Buffer,
    hints: Option<&'a Hints>,
    types: bool,
    parameters: bool,
    size: f32,
    font: Font,
    labels: RefCell<HashMap<String, Paragraph>>,
}

struct Label {
    source_x: f32,
    width: f32,
    paragraph: Paragraph,
}
struct Row {
    line: usize,
    y: f32,
    height: f32,
    labels: Vec<Label>,
}
struct Geometry {
    rows: Vec<Row>,
    pan: f32,
}
impl Geometry {
    fn source(&self, mut point: Point) -> Point {
        point.x += self.pan;
        let Some(row) = self
            .rows
            .iter()
            .find(|r| (r.y..r.y + r.height).contains(&point.y))
        else {
            return point;
        };
        for label in &row.labels {
            if point.x < label.source_x {
                break;
            }
            if point.x <= label.source_x + label.width {
                point.x = label.source_x;
                break;
            }
            point.x -= label.width;
        }
        point
    }
    fn visual_x(&self, line: usize, x: f32) -> f32 {
        self.rows
            .iter()
            .find(|row| row.line == line)
            .map_or(x, |row| {
                x + row
                    .labels
                    .iter()
                    .take_while(|label| label.source_x <= x)
                    .map(|label| label.width)
                    .sum::<f32>()
            })
            - self.pan
    }
}

impl<'a> LayoutMap<'a> {
    pub(super) fn new(app: &App, buffer: &'a Buffer, hints: Option<&'a Hints>) -> Rc<Self> {
        let p = &app.workspace.preferences;
        Rc::new(Self {
            buffer,
            hints,
            types: p.type_hints,
            parameters: p.parameter_hints,
            size: f32::from(p.code_size) * 0.86,
            font: theme::selected_code_font(p.code_font),
            labels: RefCell::default(),
        })
    }

    fn label(&self, value: &str) -> Paragraph {
        let mut labels = self.labels.borrow_mut();
        if let Some(paragraph) = labels.get(value) {
            return paragraph.clone();
        }
        let paragraph = Paragraph::with_text(text::Text {
            content: value,
            bounds: Size::INFINITE,
            size: self.size.into(),
            line_height: text::LineHeight::Relative(1.0),
            font: self.font,
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        });
        labels.insert(value.to_owned(), paragraph.clone());
        paragraph
    }
    fn geometry(&self) -> Geometry {
        let mut geometry = Geometry {
            rows: Vec::new(),
            pan: 0.,
        };
        let Some(hints) = self.hints.filter(|_| self.types || self.parameters) else {
            return geometry;
        };
        let cursor = self.buffer.content.cursor().position;
        self.buffer.content.with_editor(|editor| {
            let buffer = editor.buffer();
            let mut caret_x = None;
            for run in buffer.layout_runs() {
                let Some(items) = hints.get(&run.line_i) else {
                    continue;
                };
                let x_at = |byte: usize| {
                    let glyph = run.glyphs.iter().find(|g| g.start == byte);
                    let x = match glyph {
                        Some(g) if g.level.is_rtl() => g.x + g.w,
                        Some(g) => g.x,
                        None if byte == run.text.len() => run
                            .glyphs
                            .last()
                            .map_or(0., |g| if g.level.is_rtl() { g.x } else { g.x + g.w }),
                        None => return None,
                    };
                    Some(TEXT_PADDING + x - buffer.scroll().horizontal)
                };
                let mut labels = Vec::new();
                for hint in items {
                    if !(match hint.kind {
                        Kind::Type => self.types,
                        Kind::Parameter => self.parameters,
                    }) {
                        continue;
                    }
                    if let Some(source_x) = x_at(hint.byte) {
                        let paragraph = self.label(&hint.label);
                        labels.push(Label {
                            source_x,
                            width: paragraph.min_width().ceil() + 4.,
                            paragraph,
                        });
                    }
                }
                if labels.is_empty() {
                    continue;
                }
                labels.sort_by(|a, b| a.source_x.total_cmp(&b.source_x));
                if run.line_i == cursor.line {
                    caret_x = x_at(cursor.column);
                }
                geometry.rows.push(Row {
                    line: run.line_i,
                    y: TEXT_PADDING + run.line_top,
                    height: run.line_height,
                    labels,
                });
            }
            if let (Some(x), Some(width)) = (caret_x, buffer.size().0) {
                geometry.pan = (geometry.visual_x(cursor.line, x) - width).max(0.);
            }
        });
        geometry
    }
    pub(super) fn source(&self, point: Point) -> Point {
        self.geometry().source(point)
    }
    pub(super) fn visual_x(&self, line: usize, x: f32) -> f32 {
        self.geometry().visual_x(line, x)
    }
}

#[cfg(test)]
mod tests;
