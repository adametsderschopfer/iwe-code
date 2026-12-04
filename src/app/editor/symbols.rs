//! Search symbols in the active file or its project and keep navigation tied to the source.
use super::{App, Message, Target};
use crate::{
    app::search_everywhere::{Dialog, Event, Row, Scope},
    domain::{
        language::{
            Position,
            symbols::{self, Symbol},
        },
        search,
    },
    i18n::Key,
    infrastructure::language_server::service::Query,
};
use iced::Task;
use std::{io, path::PathBuf, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

pub(crate) struct Lookup {
    id: u64,
    generation: u64,
    session: u64,
    tab: u64,
    path: PathBuf,
    text: Arc<String>,
    project_query: Option<String>,
    result: Option<Result<Vec<Symbol>, Key>>,
    cancel: CancellationToken,
    locating: Option<u64>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Lookup {
    pub(in crate::app) fn cancel_selection(&mut self) {
        self.locating = None;
    }
    pub(in crate::app) fn matches(&self, app: &App) -> bool {
        self.generation == app.generation
            && self.session == app.editor.session_revision
            && self.tab == app.preview().id
            && app.editor_buffer().is_some_and(|b| {
                matches!(&b.target, Target::Local(path) if path == &self.path)
                    && Arc::ptr_eq(&self.text, &b.document.text)
            })
    }

    pub(crate) fn hint(&self) -> Key {
        match &self.result {
            None => Key::Loading,
            Some(Err(key)) => *key,
            Some(Ok(_)) => Key::SearchNoSymbols,
        }
    }
}

fn filter(dialog: &mut Dialog) {
    dialog.rows.clear();
    dialog.selection = 0;
    let Some(Ok(entries)) = dialog
        .symbols
        .as_ref()
        .and_then(|lookup| lookup.result.as_ref())
    else {
        return;
    };
    if dialog.scope == Scope::ProjectSymbols || dialog.query.is_empty() {
        dialog.rows.extend(entries.iter().cloned().map(Row::Symbol));
    } else {
        let mut ranked: Vec<_> = entries
            .iter()
            .filter_map(|symbol| {
                search::score(&dialog.query, &symbol.name).map(|score| (score, symbol))
            })
            .collect();
        ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        dialog.rows.extend(
            ranked
                .into_iter()
                .map(|(_, symbol)| Row::Symbol(symbol.clone())),
        );
    }
}

impl App {
    pub(in crate::app) fn locate_project_symbol(&mut self, mut symbol: Symbol) -> Task<Message> {
        let Some(pending) = self
            .search_everywhere
            .dialog
            .as_ref()
            .and_then(|d| d.symbols.as_ref())
        else {
            return Task::none();
        };
        if !pending.matches(self) {
            return self.refresh_symbol_rows();
        }
        let cancel = pending.cancel.clone();
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        self.search_everywhere.request = self.search_everywhere.request.wrapping_add(1);
        let id = self.search_everywhere.request;
        if let Some(pending) = self
            .search_everywhere
            .dialog
            .as_mut()
            .and_then(|d| d.symbols.as_mut())
        {
            pending.locating = Some(id);
        }
        let service = self.editor.languages.clone();
        Task::perform(
            async move {
                let mut service = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return symbol,
                    guard = service.lock() => guard,
                };
                if let Some(range) = service.symbol_selection(&root, &symbol, cancel).await {
                    symbol.range = range;
                }
                symbol
            },
            move |symbol| Message::SearchEverywhere(Event::Located(id, symbol)),
        )
    }

    pub(in crate::app) fn open_located_symbol(&mut self, id: u64, symbol: Symbol) -> Task<Message> {
        let Some(dialog) = self.search_everywhere.dialog.as_ref() else {
            return Task::none();
        };
        if !dialog
            .symbols
            .as_ref()
            .is_some_and(|p| p.locating == Some(id) && p.matches(self))
            || !matches!(dialog.rows.get(dialog.selection), Some(Row::Symbol(selected))
                if selected.path == symbol.path && selected.name == symbol.name)
        {
            return Task::none();
        }
        self.search_everywhere.dialog = None;
        self.jump_to_symbol(symbol.path, symbol.range.start)
    }

    pub(in crate::app) fn receive_search_symbols(
        &mut self,
        id: u64,
        result: Result<Vec<Symbol>, Key>,
    ) -> Task<Message> {
        let Some(pending) = self
            .search_everywhere
            .dialog
            .as_ref()
            .and_then(|d| d.symbols.as_ref())
        else {
            return Task::none();
        };
        if pending.id != id {
            return Task::none();
        }
        let current = pending.matches(self);
        let dialog = self
            .search_everywhere
            .dialog
            .as_mut()
            .expect("Existing search dialog");
        if current {
            if let Some(lookup) = &mut dialog.symbols {
                lookup.result = Some(result);
            }
            filter(dialog);
            Task::none()
        } else {
            dialog.symbols = None;
            self.refresh_symbol_rows()
        }
    }

    pub(in crate::app) fn refresh_symbol_rows(&mut self) -> Task<Message> {
        let Some(dialog) = &self.search_everywhere.dialog else {
            return Task::none();
        };
        let project_query =
            (dialog.scope == Scope::ProjectSymbols).then(|| dialog.query.trim().to_owned());
        let reusable = dialog
            .symbols
            .as_ref()
            .is_some_and(|lookup| lookup.matches(self) && lookup.project_query == project_query);
        let dialog = self
            .search_everywhere
            .dialog
            .as_mut()
            .expect("Existing search dialog");
        if reusable {
            filter(dialog);
            return Task::none();
        }
        dialog.rows.clear();
        dialog.selection = 0;
        dialog.symbols = None;
        if project_query.as_ref().is_some_and(String::is_empty) {
            return Task::none();
        }
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        let Target::Local(path) = &buffer.target else {
            return Task::none();
        };
        if !self.handles_language_file(path) {
            return Task::none();
        }
        let path = path.clone();
        let text = buffer.document.text.clone();
        let cancel = CancellationToken::new();
        self.search_everywhere.request = self.search_everywhere.request.wrapping_add(1);
        let id = self.search_everywhere.request;
        let lookup = Lookup {
            id,
            generation: self.generation,
            session: self.editor.session_revision,
            tab: self.preview().id,
            path: path.clone(),
            text: text.clone(),
            project_query: project_query.clone(),
            result: None,
            cancel: cancel.clone(),
            locating: None,
        };
        self.search_everywhere
            .dialog
            .as_mut()
            .expect("Existing search dialog")
            .symbols = Some(lookup);
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        let service = self.editor.languages.clone();
        Task::perform(
            async move {
                if project_query.is_some() {
                    tokio::select! {
                        () = cancel.cancelled() => return Err(Key::EditorLanguageUnavailable),
                        () = tokio::time::sleep(Duration::from_millis(120)) => {}
                    }
                }
                let mut service = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(Key::EditorLanguageUnavailable),
                    guard = service.lock() => guard,
                };
                service.configure(&configured);
                service.maintain(&root, buffers).await;
                let retry_until = tokio::time::Instant::now() + Duration::from_secs(1);
                for attempt in 0..3 {
                    let query = match project_query.as_ref() {
                        Some(q) => Query::WorkspaceSymbols(q, cancel.clone()),
                        None => Query::Cancellable("textDocument/documentSymbol", cancel.clone()),
                    };
                    match service
                        .request(
                            &root,
                            &path,
                            &text,
                            Position {
                                line: 0,
                                character: 0,
                            },
                            query,
                        )
                        .await
                    {
                        Ok(values) => {
                            return Ok(symbols::read(
                                &values,
                                project_query.is_none().then_some(path.as_path()),
                            ));
                        }
                        Err(e)
                            if e.kind() == io::ErrorKind::WouldBlock
                                && attempt < 2
                                && tokio::time::Instant::now() < retry_until =>
                        {
                            tokio::select! {
                                () = cancel.cancelled() => return Err(Key::EditorLanguageUnavailable),
                                () = tokio::time::sleep(Duration::from_millis(150)) => {}
                            }
                        }
                        Err(error) => return Err(super::language_error(error)),
                    }
                }
                Err(Key::EditorLanguageUnavailable)
            },
            move |found| Message::SearchEverywhere(Event::Symbols(id, found)),
        )
    }
}
