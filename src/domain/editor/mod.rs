//! Track editable text and bounded undo history independently of the interface.

pub(crate) mod colors;
pub(crate) mod hunks;
pub(crate) mod indentation;

use std::{collections::VecDeque, sync::Arc};

pub(crate) const LIMIT: usize = 2 * 1024 * 1024;
const HISTORY_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Selection {
    pub caret: (usize, usize),
    pub anchor: Option<(usize, usize)>,
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    text: Arc<String>,
    selections: Option<(Selection, Selection)>,
    group: Option<u64>,
}

#[derive(Debug, Clone)]
pub(crate) struct Document {
    pub text: Arc<String>,
    pub saved: Arc<String>,
    undo: VecDeque<HistoryEntry>,
    redo: Vec<HistoryEntry>,
}

impl Document {
    pub(crate) fn new(text: String) -> Self {
        let text = Arc::new(text);
        Self {
            saved: text.clone(),
            text,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    pub(crate) fn can_undo(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }

    pub(crate) fn dirty(&self) -> bool {
        self.text != self.saved
    }

    pub(crate) fn edit(&mut self, text: String) -> bool {
        self.edit_with_selection(text, None)
    }

    pub(crate) fn edit_with_selection(
        &mut self,
        text: String,
        selections: Option<(Selection, Selection)>,
    ) -> bool {
        if text.len() > LIMIT || text == *self.text {
            return false;
        }
        self.undo.push_back(HistoryEntry {
            text: std::mem::replace(&mut self.text, Arc::new(text)),
            selections,
            group: None,
        });
        self.redo.clear();
        let mut bytes: usize = self.undo.iter().map(|entry| entry.text.len()).sum();
        while bytes > HISTORY_LIMIT || self.undo.len() > 200 {
            bytes -= self.undo.pop_front().map_or(0, |entry| entry.text.len());
        }
        true
    }

    pub(crate) fn history_selection(&self, redo: bool) -> Option<Selection> {
        if redo {
            self.redo.last()?.selections.map(|(_, after)| after)
        } else {
            self.undo.back()?.selections.map(|(before, _)| before)
        }
    }

    pub(crate) fn history_group(&self, redo: bool) -> Option<u64> {
        if redo {
            self.redo.last()?.group
        } else {
            self.undo.back()?.group
        }
    }

    /// Record one participant in an already committed workspace edit.
    pub(crate) fn install_group(&mut self, id: u64, target: &Arc<String>, undo: Option<bool>) {
        if let Some(redo) = undo {
            if self.history_group(redo) == Some(id) {
                self.undo(redo);
            } else {
                // A participant reopened since the rename has no local history entry.
                let entry = HistoryEntry {
                    text: std::mem::replace(&mut self.text, target.clone()),
                    selections: None,
                    group: Some(id),
                };
                if redo {
                    self.undo.push_back(entry);
                } else {
                    self.redo.push(entry);
                }
            }
        } else if self.edit(target.as_ref().clone())
            && let Some(entry) = self.undo.back_mut()
        {
            entry.group = Some(id);
        }
        self.saved.clone_from(&self.text);
    }

    pub(crate) fn undo(&mut self, redo: bool) -> bool {
        let replacement = if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        };
        let Some(mut replacement) = replacement else {
            return false;
        };
        std::mem::swap(&mut self.text, &mut replacement.text);
        if redo {
            self.undo.push_back(replacement);
        } else {
            self.redo.push(replacement);
        }
        true
    }
}

#[cfg(test)]
mod tests;
