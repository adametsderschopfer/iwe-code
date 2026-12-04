//! Coordinate theme installation and workspace appearance preferences.

use super::{App, Message};
use crate::{
    domain::{
        theme::{self, BUILTIN_ID, DARCULA_ID, Definition, ISLANDS_ID},
        workspace::Appearance,
    },
    i18n::Key,
    infrastructure::themes::{self, Error},
    ui::theme::{InstalledTheme, Theme},
};
use iced::Task;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Loaded(Vec<Definition>),
    Import,
    Imported(Result<Option<Box<Definition>>, Error>),
    Select(String),
    PreviewLanguage(PreviewLanguage),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PreviewLanguage {
    #[default]
    Rust,
    Php,
    Go,
    TypeScript,
    JavaScript,
}

impl PreviewLanguage {
    pub(crate) fn for_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "php" | "phtml" => Self::Php,
            "go" => Self::Go,
            "ts" | "cts" | "mts" | "tsx" => Self::TypeScript,
            "js" | "cjs" | "mjs" | "jsx" => Self::JavaScript,
            _ => return None,
        })
    }
}

#[derive(Default)]
pub(crate) struct State {
    installed: BTreeMap<String, InstalledTheme>,
    pub(crate) preview_language: Option<PreviewLanguage>,
    pub(crate) snippets: crate::ui::code::snippets::Snippets,
    pub(crate) ready: bool,
    pub(crate) importing: bool,
    pub(crate) error: Option<Key>,
}

impl State {
    fn add(&mut self, definition: Definition) {
        self.installed.insert(
            definition.id.clone(),
            InstalledTheme::from_definition(definition),
        );
    }

    pub(crate) fn active(&self, id: Option<&str>, appearance: Appearance) -> Theme {
        match id {
            Some(ISLANDS_ID) => Theme::islands(appearance),
            Some(DARCULA_ID) => Theme::darcula(appearance),
            _ => id.and_then(|id| self.installed.get(id)).map_or_else(
                || Theme::builtin(appearance),
                |theme| theme.variant(appearance),
            ),
        }
    }

    pub(crate) fn choices(&self) -> impl Iterator<Item = (&str, &str)> {
        self.installed
            .iter()
            .map(|(id, theme)| (id.as_str(), theme.label.as_str()))
    }
}

impl App {
    pub(super) fn update_themes(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::PreviewLanguage(language) => self.themes.preview_language = Some(language),
            Event::Loaded(definitions) => {
                self.themes.installed.clear();
                for definition in definitions {
                    self.themes.add(definition);
                }
                self.themes.ready = true;
            }
            Event::Import if self.loaded && self.themes.ready && !self.themes.importing => {
                self.themes.importing = true;
                self.themes.error = None;
                return Task::perform(
                    themes::pick_and_install(
                        self.i18n.text(Key::ThemeImport),
                        self.i18n.text(Key::ThemeFile),
                    ),
                    |result| {
                        Message::Themes(Event::Imported(result.map(|theme| theme.map(Box::new))))
                    },
                );
            }
            Event::Imported(result) => {
                self.themes.importing = false;
                match result {
                    Ok(Some(definition)) => {
                        self.workspace.preferences.theme = Some(definition.id.clone());
                        self.themes.add(*definition);
                        return self.save();
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.themes.error = Some(match error {
                            Error::Read => Key::ThemeReadFailed,
                            Error::Invalid => Key::ThemeInvalid,
                            Error::TooMany => Key::ThemeLimit,
                            Error::Conflict => Key::ThemeConflict,
                            Error::Save => Key::ThemeSaveFailed,
                        });
                    }
                }
            }
            Event::Select(id) if !self.themes.importing => {
                let selected = if id == BUILTIN_ID {
                    None
                } else if theme::is_bundled(&id) || self.themes.installed.contains_key(&id) {
                    Some(id)
                } else {
                    return Task::none();
                };
                self.themes.error = None;
                self.workspace.preferences.theme = selected;
                return self.save();
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
