//! Prepare project import changes before the file moves.

use crate::{
    app::{
        App, Message,
        editor::menu::workspace,
        files::operations::{self, Event, message},
    },
    domain::language::Position,
    i18n::Key,
    infrastructure::{
        editor::workspace_edits, file_operations::Request, language_server::service::Query,
    },
};
use iced::Task;
use std::{io, path::PathBuf, sync::Arc, time::SystemTime};

impl App {
    pub(in crate::app) fn request_move_imports(
        &mut self,
        root: PathBuf,
        from: PathBuf,
        to: PathBuf,
        request: Request,
    ) -> Task<Message> {
        self.files.operations.busy = true;
        let generation = self.generation;
        let repositories = self.file_operation_repositories();
        let operation_root = root.clone();
        let languages = self.editor.languages.clone();
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        let snapshots = self.workspace_edit_buffers();
        let prepare = async move {
            let metadata = tokio::fs::symlink_metadata(&from)
                .await
                .map_err(|_| Key::FileMissing)?;
            if !metadata.is_file() || metadata.len() > crate::domain::editor::LIMIT as u64 {
                return Ok(None);
            }
            let text = match snapshots.get(&from) {
                Some((text, _)) => text.clone(),
                None => {
                    let root = root.clone();
                    let path = from.clone();
                    match tokio::task::spawn_blocking(move || workspace_edits::read(&root, &path))
                        .await
                    {
                        Ok(Ok(text)) => Arc::new(text),
                        _ => return Ok(None),
                    }
                }
            };
            let target = url::Url::from_file_path(&to).map_err(|_| Key::FileInvalidName)?;
            let mut service = languages.lock().await;
            service.configure(&configured);
            service.maintain(&root, buffers).await;
            let start = SystemTime::now();
            let result = service
                .request(
                    &root,
                    &from,
                    &text,
                    Position {
                        line: 0,
                        character: 0,
                    },
                    Query::MoveFile(&target),
                )
                .await;
            drop(service);
            let edit = match result {
                Ok(edit)
                    if edit.is_null()
                        || edit["changes"].as_object().is_some_and(|v| v.is_empty())
                        || edit["documentChanges"]
                            .as_array()
                            .is_some_and(|v| v.is_empty()) =>
                {
                    return Ok(None);
                }
                Ok(edit) => edit,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Unsupported | io::ErrorKind::NotFound
                    ) =>
                {
                    return Ok(None);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    return Err(Key::EditorRenamePending);
                }
                Err(_) => return Err(Key::FileImportsUnavailable),
            };
            tokio::task::spawn_blocking(move || {
                workspace_edits::prepare_file_move(&root, &snapshots, &edit, start, &from, &to)
            })
            .await
            .map_err(|_| Key::EditorRenameFailed)?
            .map(|v| Some(Arc::new(v)))
            .map_err(workspace::error)
        };
        Task::perform(
            async move {
                match prepare.await {
                    Ok(None) => operations::execute(operation_root, repositories, request).await,
                    Ok(Some(plan)) => Event::Imports(generation, Ok(plan)),
                    Err(key) => Event::Imports(generation, Err(key)),
                }
            },
            message,
        )
    }
}
