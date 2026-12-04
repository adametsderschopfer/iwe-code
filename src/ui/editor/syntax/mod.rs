//! Paint cached colors and request only the lines reached by the editor viewport.

pub(super) mod deprecated;
#[cfg(test)]
mod tests;
mod worker;

use crate::ui::{code::structure::Roles, theme::Tone};
use iced::{
    Subscription,
    futures::{Stream, StreamExt},
};
use std::{
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};
use tokio::sync::watch;
use worker::Prepared;

const BLOCK: usize = 16;
type Span = (Range<usize>, Tone);

#[derive(Debug, Clone)]
pub(crate) enum Update {
    Lines(Arc<Prepared>),
    Structure(Arc<Structure>),
}

#[derive(Debug)]
pub(crate) struct Structure {
    text: Arc<String>,
    language: String,
    roles: Roles,
}

fn structure((tab, settings): &(u64, Settings)) -> impl Stream<Item = (u64, Update)> + use<> {
    let tab = *tab;
    let text = settings.text.clone();
    let language = settings.language.clone();
    iced::futures::stream::once(async move {
        static PARSER: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let permit = PARSER.acquire().await.ok()?;
        let cancel = tokio_util::sync::CancellationToken::new();
        let _guard = cancel.clone().drop_guard();
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let roles = Roles::parse_until(&language, &text, || cancel.is_cancelled());
            Structure {
                text,
                language,
                roles,
            }
        })
        .await
        .ok()?;
        Some((tab, Update::Structure(Arc::new(result))))
    })
    .filter_map(iced::futures::future::ready)
}

#[derive(Debug, Clone)]
pub(crate) struct Cache {
    prepared: Option<Arc<Prepared>>,
    structure: Option<Arc<Structure>>,
    demand: watch::Sender<usize>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            prepared: None,
            structure: None,
            demand: watch::channel(0).0,
        }
    }
}

impl Cache {
    pub(crate) fn accept(
        &mut self,
        update: Update,
        text: &Arc<String>,
        path: Option<&std::path::Path>,
    ) {
        match update {
            Update::Structure(snapshot)
                if Arc::ptr_eq(&snapshot.text, text)
                    && path.is_some_and(|path| {
                        crate::ui::code::syntax_for(path) == snapshot.language
                    }) =>
            {
                self.structure = Some(snapshot);
            }
            Update::Lines(prepared)
                if prepared.matches(text, path)
                    && self.prepared.as_ref().is_none_or(|previous| {
                        !previous.matches(text, path)
                            || previous.blocks.len() < prepared.blocks.len()
                    }) =>
            {
                self.prepared = Some(prepared);
                self.structure = self.structure.take().filter(|s| Arc::ptr_eq(&s.text, text));
            }
            _ => {}
        }
    }

    pub(crate) fn settings(&self, text: &Arc<String>, language: String) -> Settings {
        Settings {
            text: Arc::clone(text),
            language,
            cache: self.clone(),
            tokens: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Settings {
    text: Arc<String>,
    language: String,
    cache: Cache,
    tokens: Option<Arc<crate::domain::language::semantic::Tokens>>,
}

impl PartialEq for Settings {
    fn eq(&self, rhs: &Self) -> bool {
        Arc::ptr_eq(&self.text, &rhs.text)
            && self.tokens.as_ref().map(Arc::as_ptr) == rhs.tokens.as_ref().map(Arc::as_ptr)
            && self.language == rhs.language
            && self.structure().map(Arc::as_ptr) == rhs.structure().map(Arc::as_ptr)
            && self.cache.demand.same_channel(&rhs.cache.demand)
            && self.cache.prepared.as_ref().map(Arc::as_ptr)
                == rhs.cache.prepared.as_ref().map(Arc::as_ptr)
    }
}

// Completed blocks update the renderer without restarting its worker.
impl Hash for Settings {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.text).hash(state);
        self.language.hash(state);
    }
}

impl Settings {
    pub(super) fn with_semantics(
        mut self,
        tokens: Option<Arc<crate::domain::language::semantic::Tokens>>,
    ) -> Self {
        self.tokens = tokens;
        self
    }

    fn structure(&self) -> Option<&Arc<Structure>> {
        self.cache
            .structure
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.text, &self.text) && s.language == self.language)
    }

    pub(crate) fn subscription(self, tab: u64) -> Subscription<(u64, Update)> {
        let lines = Subscription::run_with((tab, self.clone()), worker::stream)
            .map(|(tab, lines)| (tab, Update::Lines(lines)));
        if self.structure().is_none() && Roles::supports(&self.language) {
            Subscription::batch([lines, Subscription::run_with((tab, self), structure)])
        } else {
            lines
        }
    }

    fn reusable(&self) -> usize {
        self.cache
            .prepared
            .as_ref()
            .map_or(0, |p| p.reusable(&self.text, &self.language))
    }
}

pub(super) struct Highlighter {
    settings: Settings,
    blocks: usize,
    line: usize,
    requested: usize,
    composed: Vec<Span>,
}

impl iced::advanced::text::Highlighter for Highlighter {
    type Settings = Settings;
    type Highlight = Tone;
    type Iterator<'a> = std::iter::Cloned<std::slice::Iter<'a, Span>>;

    fn new(settings: &Settings) -> Self {
        Self {
            settings: settings.clone(),
            blocks: settings.reusable(),
            line: 0,
            requested: 0,
            composed: Vec::new(),
        }
    }

    fn update(&mut self, settings: &Settings) {
        let blocks = settings.reusable();
        let common = match (&self.settings.cache.prepared, &settings.cache.prepared) {
            (Some(old), Some(new))
                if self
                    .settings
                    .cache
                    .demand
                    .same_channel(&settings.cache.demand) =>
            {
                let count = self.blocks.min(blocks);
                if count == 0 || Arc::ptr_eq(&old.blocks[count - 1], &new.blocks[count - 1]) {
                    count
                } else {
                    old.blocks
                        .iter()
                        .zip(&new.blocks)
                        .take(count)
                        .take_while(|(a, b)| Arc::ptr_eq(a, b))
                        .count()
                }
            }
            _ => 0,
        };
        let same_document = Arc::ptr_eq(&self.settings.text, &settings.text)
            && self.settings.tokens.as_ref().map(Arc::as_ptr)
                == settings.tokens.as_ref().map(Arc::as_ptr)
            && self.settings.structure().map(Arc::as_ptr) == settings.structure().map(Arc::as_ptr);
        self.line = if same_document {
            self.line.min(common * BLOCK)
        } else {
            0
        };
        self.requested = 0;
        self.blocks = blocks;
        self.settings = settings.clone();
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
    }
    fn current_line(&self) -> usize {
        self.line
    }

    fn highlight_line(&mut self, _: &str) -> Self::Iterator<'_> {
        let line = self.line;
        self.line += 1;
        let block = line / BLOCK;
        if block >= self.blocks && line >= self.requested {
            self.requested = (block + 1) * BLOCK;
            self.settings.cache.demand.send_replace(self.requested);
        }
        let prepared = self.settings.cache.prepared.as_ref();
        let lexical = prepared
            .filter(|_| block < self.blocks)
            .and_then(|p| p.blocks[block].lines.get(line % BLOCK))
            .map_or(&[][..], |spans| spans.as_slice());
        let structural = self
            .settings
            .structure()
            .map_or(&[][..], |s| s.roles.line(line));
        let semantic = self
            .settings
            .tokens
            .as_ref()
            .map_or(&[][..], |s| s.line(line));
        if structural.is_empty() && semantic.is_empty() {
            lexical.iter().cloned()
        } else {
            self.composed = crate::ui::code::structure::compose(lexical, structural);
            if !semantic.is_empty() {
                let upper: Vec<_> = semantic
                    .iter()
                    .map(|(range, role)| (range.clone(), crate::ui::theme::syntax::semantic(*role)))
                    .collect();
                self.composed = crate::ui::code::structure::compose(&self.composed, &upper);
            }
            self.composed.iter().cloned()
        }
    }
}
