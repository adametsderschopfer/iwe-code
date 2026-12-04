//! Present, apply and undo a project rename as one editor command.

use super::{App, Event, Key, Message, Target, message};
use crate::infrastructure::editor::{
    self,
    workspace_edits::{self, Direction, Plan},
};
use iced::Task;
use std::{collections::VecDeque, path::Path, sync::Arc};

struct History {
    id: u64,
    plan: Arc<Plan>,
    applied: bool,
}

#[derive(Default)]
pub(crate) struct Review {
    pub file: usize,
    pub change: usize,
    pub page: usize,
    pub line_numbers: std::cell::OnceCell<(usize, usize)>,
    pub snippets: crate::ui::code::snippets::Snippets,
}

#[derive(Default)]
pub(crate) struct State {
    pub review: Review,
    pub preview: Option<Arc<Plan>>,
    pub(super) request: u64,
    pub active: Option<Arc<Plan>>,
    history: VecDeque<History>,
}

pub(in crate::app::editor) fn error(error: editor::Error) -> Key {
    match error {
        editor::Error::TooLarge => Key::EditorTooLarge,
        editor::Error::Changed => Key::EditorConflict,
        editor::Error::Symlink => Key::EditorSymlink,
        editor::Error::Access => Key::EditorRenameScope,
    }
}

impl App {
    fn rename_fits(&self, plan: &Plan, direction: Direction, group: u64) -> bool {
        self.workspace.directory() == Some(&plan.root)
            && (direction != Direction::Apply
                || plan.files.iter().all(|file| {
                    file.before == file.saved
                        || self.tabs.files.iter().any(|tab| {
                            tab.editor.as_ref().is_some_and(
                                |b| matches!(&b.target, Target::Local(path) if *path == file.path),
                            )
                        })
                }))
            && self.tabs.files.iter().all(|tab| {
                let Some(buffer) = tab.editor.as_ref() else {
                    return true;
                };
                let Target::Local(path) = &buffer.target else {
                    return true;
                };
                let Some(file) = plan
                    .files
                    .iter()
                    .find(|f| plan.current_path(f, direction) == path)
                else {
                    return true;
                };
                let redo = direction == Direction::Redo;
                !buffer.saving
                    && buffer.document.text == *file.source(direction)
                    && buffer.document.saved == *file.disk(direction)
                    && (direction == Direction::Apply
                        || !buffer.document.can_undo(redo)
                        || buffer.document.history_group(redo) == Some(group))
            })
    }

    pub(crate) fn rename_history_group(&self, path: &Path, text: &str, redo: bool) -> Option<u64> {
        let direction = if redo {
            Direction::Redo
        } else {
            Direction::Undo
        };
        let root = self.workspace.directory()?;
        self.editor
            .renames
            .history
            .iter()
            .rev()
            .find(|item| {
                item.applied != redo
                    && &item.plan.root == root
                    && item.plan.files.iter().any(|file| {
                        item.plan.current_path(file, direction) == path
                            && file.source(direction).as_str() == text
                    })
            })
            .map(|item| item.id)
    }

    pub(in crate::app::editor) fn undo_workspace(
        &mut self,
        tab: u64,
        redo: bool,
    ) -> Option<Task<Message>> {
        let buffer = self
            .tabs
            .files
            .iter()
            .find(|t| t.id == tab)?
            .editor
            .as_ref()?;
        let Target::Local(path) = &buffer.target else {
            return None;
        };
        let id = buffer.document.history_group(redo).or_else(|| {
            if buffer.document.can_undo(redo) {
                return None;
            }
            self.rename_history_group(path, &buffer.document.text, redo)
        })?;
        let Some(plan) = self
            .editor
            .renames
            .history
            .iter()
            .find(|i| i.id == id && i.applied != redo)
            .map(|i| i.plan.clone())
        else {
            self.notifications.error(Key::EditorConflict, None);
            return Some(Task::none());
        };
        Some(self.commit_rename(
            id,
            plan,
            if redo {
                Direction::Redo
            } else {
                Direction::Undo
            },
        ))
    }

    pub(in crate::app::editor) fn commit_rename(
        &mut self,
        group: u64,
        plan: Arc<Plan>,
        direction: Direction,
    ) -> Task<Message> {
        let mut plan = plan;
        if direction == Direction::Apply {
            for file in &mut Arc::make_mut(&mut plan).files {
                if file.before != file.saved
                    && self
                        .tabs
                        .files
                        .iter()
                        .filter_map(|tab| tab.editor.as_ref())
                        .any(|buffer| {
                            matches!(&buffer.target, Target::Local(path) if *path == file.path)
                                && buffer.document.saved == file.before
                                && buffer.document.text == file.before
                        })
                {
                    // A completed autosave may advance the baseline while the preview is visible.
                    file.saved = file.before.clone();
                }
            }
        }
        if self.editor.renames.active.is_some()
            || self.files.operations.busy
            || self.editor.pending.is_some()
            || !self.rename_fits(&plan, direction, group)
        {
            self.notifications.error(Key::EditorConflict, None);
            return Task::none();
        }
        self.editor.renames.active = Some(plan.clone());
        for tab in &mut self.tabs.files {
            if let Some(buffer) = &mut tab.editor
                && let Target::Local(path) = &buffer.target
                && plan
                    .files
                    .iter()
                    .any(|file| plan.current_path(file, direction) == path)
            {
                buffer.saving = true;
                buffer.token = 0;
            }
        }
        let work = plan.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || workspace_edits::commit(&work, direction))
                    .await
                    .unwrap_or(Err(editor::Error::Access))
                    .map_err(error)
            },
            move |result| message(Event::Committed(group, plan.clone(), direction, result)),
        )
    }

    pub(in crate::app::editor) fn finish_rename(
        &mut self,
        id: u64,
        plan: Arc<Plan>,
        direction: Direction,
        result: Result<(), Key>,
    ) -> Task<Message> {
        self.editor.renames.active = None;
        let mut changed = Vec::new();
        let mut dirty = Vec::new();
        for tab in &mut self.tabs.files {
            let Some(buffer) = &mut tab.editor else {
                continue;
            };
            let Target::Local(path) = &buffer.target else {
                continue;
            };
            let Some(file) = plan
                .files
                .iter()
                .find(|f| plan.current_path(f, direction) == path)
            else {
                continue;
            };
            if buffer.token == 0 {
                buffer.saving = false;
            }
            if result.is_ok() && direction == Direction::Undo && file.created {
                continue;
            }
            if result.is_ok() && buffer.document.text == *file.source(direction) {
                let undo = (direction != Direction::Apply).then_some(direction == Direction::Redo);
                buffer
                    .document
                    .install_group(id, file.target(direction), undo);
                buffer
                    .content
                    .replace_text_preserving_scroll(&buffer.document.text, |editor| {
                        editor.buffer().scroll().line
                    });
                buffer.error = None;
                tab.temporary = false;
                changed.push(tab.id);
            } else if result.is_err() && buffer.document.dirty() {
                dirty.push(tab.id);
            }
        }
        let created: Vec<_> = plan
            .files
            .iter()
            .filter(|file| file.created && result.is_ok())
            .map(|file| file.path.clone())
            .collect();
        let relocation = plan
            .relocation
            .as_ref()
            .filter(|_| result.is_ok())
            .map(|r| {
                let (from, to) = r.paths(direction);
                (from.to_owned(), to.to_owned())
            });
        if let Err(key) = result {
            self.notifications.error(key, None);
        } else if direction == Direction::Apply {
            let history = &mut self.editor.renames.history;
            history.retain(|item| item.applied);
            history.push_back(History {
                id,
                plan,
                applied: true,
            });
            let bytes = |item: &History| {
                item.plan
                    .files
                    .iter()
                    .map(|f| f.before.len() + f.after.len() + f.saved.len())
                    .sum::<usize>()
            };
            let mut size: usize = history.iter().map(bytes).sum();
            while size > 32 * 1024 * 1024 || history.len() > 100 {
                size -= history.pop_front().as_ref().map_or(0, bytes);
            }
        } else if let Some(item) = self.editor.renames.history.iter_mut().find(|i| i.id == id) {
            item.applied = direction == Direction::Redo;
        }
        let mut tasks: Vec<_> = changed
            .into_iter()
            .map(|tab| self.refresh_saved_editor(tab))
            .collect();
        if !created.is_empty() {
            let mut parents = std::collections::BTreeSet::new();
            for path in created {
                if direction == Direction::Undo {
                    tasks.push(self.reconcile_file_tabs(&path, None));
                }
                if let Some(parent) = path.parent() {
                    parents.insert(parent.to_owned());
                }
            }
            tasks.push(self.refresh_file_paths(parents.into_iter().collect()));
        }
        if let Some((source, destination)) = relocation {
            use crate::infrastructure::file_operations::{Operation, Request};
            let root = self.workspace.directory().cloned();
            if let Some(root) = root {
                tasks.push(self.finish_file_operation(
                    &root,
                    Request {
                        operation: Operation::Move,
                        source: Some(source),
                        destination: Some(destination),
                    },
                    Ok(()),
                ));
            }
        }
        tasks.extend(dirty.into_iter().map(|tab| self.schedule_autosave(tab)));
        if self.editor.pending.is_some() {
            tasks.push(self.flush_editor());
        }
        Task::batch(tasks)
    }
}
