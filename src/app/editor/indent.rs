//! Translate editor selections into a single local newline edit.

use super::{Buffer, Target};
use crate::domain::editor::{Selection, indentation};
use iced::{
    advanced::graphics::text::cosmic_text::LineIter,
    widget::text_editor::{Action, Cursor, Edit, Position},
};
use std::{path::Path, sync::Arc};

#[cfg(test)]
mod tests;

impl Target {
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Local(path) => path,
            Self::Remote { path, .. } => Path::new(path),
        }
    }
}

pub(super) fn selection(cursor: Cursor) -> Selection {
    let point = |p: Position| (p.line, p.column);
    Selection {
        caret: point(cursor.position),
        anchor: cursor.selection.map(point),
    }
}

pub(super) fn restore(content: &mut iced::widget::text_editor::Content, selection: Selection) {
    let point = |(line, column)| Position { line, column };
    if selection.anchor.is_none() && content.cursor().selection.is_some() {
        content.perform(Action::Move(iced::widget::text_editor::Motion::Left));
    }
    content.move_to(Cursor {
        position: point(selection.caret),
        selection: selection.anchor.map(point),
    });
}

impl Buffer {
    pub(crate) fn tab_unit(&self) -> String {
        let position = self.content.cursor().position;
        let line = self.content.line(position.line);
        let before = line
            .as_ref()
            .and_then(|line| line.text.get(..position.column))
            .unwrap_or("");
        self.indentation.unit(before)
    }

    pub(super) fn enter(&mut self) -> bool {
        let current = self.content.cursor();
        let active = (current.position.line, current.position.column);
        let anchor = current
            .selection
            .map(|p| (p.line, p.column))
            .unwrap_or(active);
        let (start, end) = (active.min(anchor), active.max(anchor));
        let text = self.document.text.as_str();
        // LineIter excludes the final empty line after a newline.
        let mut rows = LineIter::new(text);
        let mut previous_ending = None;
        let mut offset = 0;
        for _ in 0..start.0 {
            let Some((range, ending)) = rows.next() else {
                return false;
            };
            previous_ending = Some(ending);
            offset = range.end + ending.as_str().len();
        }
        let current_ending = rows
            .next()
            .map(|(_, ending)| ending)
            .filter(|ending| !ending.as_str().is_empty());
        let ending = current_ending
            .or(previous_ending)
            .map(|e| e.as_str())
            .filter(|e| !e.is_empty())
            .unwrap_or("\n");
        let Some(before) = text.get(..offset + start.1) else {
            return false;
        };
        let Some(line) = self.content.line(end.0) else {
            return false;
        };
        let Some(right) = line.text.get(end.1..) else {
            return false;
        };
        let syntax = indentation::Syntax::for_path(self.target.path());
        let plan = indentation::newline(before, right, ending, syntax, self.indentation);
        if plan.trim_right != 0 {
            self.content.move_to(Cursor {
                position: Position {
                    line: end.0,
                    column: end.1 + plan.trim_right,
                },
                selection: Some(Position {
                    line: start.0,
                    column: start.1,
                }),
            });
        }
        self.content
            .perform(Action::Edit(Edit::Paste(Arc::new(plan.insertion))));
        self.content.move_to(Cursor {
            position: Position {
                line: start.0 + 1,
                column: plan.column,
            },
            selection: None,
        });
        true
    }
}
