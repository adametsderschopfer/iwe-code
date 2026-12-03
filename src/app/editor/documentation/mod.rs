//! Request documentation for the current symbol and ignore superseded pointer positions.

use super::{App, definition::Symbol};
use crate::{
    app::Message,
    domain::language::{
        Position,
        hover::{self, Block},
    },
    i18n::Key,
    infrastructure::language_server::service::Query,
};
use iced::{Task, widget::markdown};
use serde_json::Value;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    AtCaret,
    Signature,
    Point(u64, Option<Symbol>),
    Received(u64, Result<Content, Key>),
    Scroll(bool),
    Close,
    Link(String),
}

impl Event {
    pub(crate) fn message(self) -> Message {
        Message::Editor(super::Event::Documentation(self))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Content {
    title: String,
    note: Option<Key>,
    blocks: Vec<Block>,
    color: Option<String>,
}

pub(crate) struct Card {
    pub title: String,
    pub note: Option<Key>,
    pub blocks: Vec<Body>,
    pub color: Option<String>,
    pub snippets: crate::ui::code::snippets::Snippets,
}

pub(crate) enum Body {
    Plain(String),
    Markdown(Vec<markdown::Item>),
    Code { language: String, source: String },
}

pub(crate) struct Request {
    tab: u64,
    generation: u64,
    session: u64,
    snapshot: super::semantic_source::Snapshot,
    pub symbol: Symbol,
    pub language: String,
    revision: u64,
    pub keyboard: bool,
    token: CancellationToken,
    pub card: Option<Card>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

impl App {
    pub(in crate::app) fn dismiss_stale_documentation(&mut self) {
        if self.editor.documentation.as_ref().is_some_and(|request| {
            request.tab != self.preview().id
                || request.generation != self.generation
                || request.session != self.editor.session_revision
                || self.navigation == crate::app::Navigation::Settings
                || self.editor.menu.is_some()
                || self.editor.suggestions.is_some()
                || !self.editor.definitions.is_empty()
                || !request.snapshot.matches(self)
        }) {
            self.editor.documentation = None;
        }
    }

    pub(super) fn update_documentation(&mut self, event: Event) -> Task<Message> {
        self.dismiss_stale_documentation();
        match event {
            Event::AtCaret | Event::Signature => {
                let signature = matches!(event, Event::Signature);
                let Some((source, path)) = super::semantic_source::Snapshot::current(self) else {
                    return Task::none();
                };
                let Some(pos) = source.caret(self) else {
                    return Task::none();
                };
                let Some(line) = source.line(self, pos.line) else {
                    return Task::none();
                };
                let bytes = if signature {
                    let anchor = if let Some((start, _)) = line[..pos.column].char_indices().last()
                    {
                        start..pos.column
                    } else {
                        0..line.chars().next().map_or(0, char::len_utf8)
                    };
                    Some(anchor)
                } else {
                    hover::word(&line, pos.column, hover::is_stylesheet(&path))
                };
                let Some(bytes) = bytes else {
                    self.editor.documentation = None;
                    self.notifications.success(Key::NoDocumentation, None);
                    return Task::none();
                };
                let caret = signature.then(|| Position {
                    line: pos.line as u32,
                    character: line[..pos.column].encode_utf16().count() as u32,
                });
                self.request_documentation(
                    Symbol {
                        line: pos.line,
                        bytes,
                    },
                    true,
                    caret,
                )
            }
            Event::Point(tab, symbol) if tab == self.preview().id => {
                if self
                    .editor
                    .documentation
                    .as_ref()
                    .is_some_and(|r| r.keyboard)
                {
                    return Task::none();
                }
                self.clear_definition_hover();
                if let Some(symbol) = symbol {
                    if self
                        .editor
                        .documentation
                        .as_ref()
                        .is_some_and(|r| r.symbol == symbol)
                    {
                        return Task::none();
                    }
                    self.request_documentation(symbol, false, None)
                } else {
                    self.editor.documentation = None;
                    Task::none()
                }
            }
            Event::Received(revision, content) => {
                let Some(request) = self
                    .editor
                    .documentation
                    .as_mut()
                    .filter(|r| r.revision == revision)
                else {
                    return Task::none();
                };
                match content {
                    Ok(content) => {
                        request.card = Some(Card {
                            title: content.title,
                            note: content.note,
                            blocks: content
                                .blocks
                                .into_iter()
                                .map(|value| match value {
                                    Block::Plain(text) => Body::Plain(text),
                                    Block::Markdown(text) => {
                                        Body::Markdown(markdown::parse(&text).collect())
                                    }
                                    Block::Code { language, source } => {
                                        Body::Code { language, source }
                                    }
                                })
                                .collect(),
                            color: content.color,
                            snippets: Default::default(),
                        });
                    }
                    Err(key) if request.keyboard => {
                        self.editor.documentation = None;
                        if matches!(key, Key::NoDocumentation | Key::NoParameterInfo) {
                            self.notifications.success(key, None);
                        } else {
                            self.notifications.error(key, None);
                        }
                    }
                    Err(_) => {}
                }
                Task::none()
            }
            Event::Scroll(down) => iced::widget::operation::scroll_by(
                "documentation-scroll",
                iced::widget::operation::AbsoluteOffset {
                    x: 0.,
                    y: if down { 160. } else { -160. },
                },
            ),
            Event::Link(link)
                if url::Url::parse(&link)
                    .is_ok_and(|url| matches!(url.scheme(), "http" | "https")) =>
            {
                Task::done(Message::OpenUrl(link))
            }
            Event::Close => {
                self.editor.documentation = None;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn request_documentation(
        &mut self,
        symbol: Symbol,
        keyboard: bool,
        signature: Option<Position>,
    ) -> Task<Message> {
        let Some((snapshot, path)) = super::semantic_source::Snapshot::current(self) else {
            return Task::none();
        };
        if !self.handles_language_file(&path) {
            return Task::none();
        }
        let Some(root) = self.workspace.directory().map(ToOwned::to_owned) else {
            return Task::none();
        };
        let Some(line) = snapshot.line(self, symbol.line) else {
            return Task::none();
        };
        let Some(name) = line.get(symbol.bytes.clone()) else {
            return Task::none();
        };
        let css_marker = line[..symbol.bytes.start].ends_with([':', '@']);
        let function = line[symbol.bytes.end..].starts_with('(');
        let name = name.to_owned();
        let column = line[..symbol.bytes.start].encode_utf16().count() as u32;
        let start = Position {
            line: symbol.line as u32,
            character: column,
        };
        let end = Position {
            character: column + name.encode_utf16().count() as u32,
            ..start
        };
        let inside = Position {
            character: column
                + name
                    .chars()
                    .next()
                    .filter(|ch| ch.len_utf8() < name.len())
                    .map_or(0, |ch| ch.len_utf16() as u32),
            ..start
        };
        let css = hover::is_stylesheet(&path);
        let token = CancellationToken::new();
        self.editor.documentation_revision += 1;
        let revision = self.editor.documentation_revision;
        self.editor.documentation = Some(Request {
            tab: self.preview().id,
            generation: self.generation,
            session: self.editor.session_revision,
            snapshot: snapshot.clone(),
            symbol,
            language: crate::ui::code::syntax_for(&path),
            revision,
            keyboard,
            token: token.clone(),
            card: None,
        });
        let service = Arc::clone(&self.editor.languages);
        let buffers = self.language_buffers();
        let configured = self.workspace.preferences.language_servers.clone();
        Task::future(async move {
            if !keyboard {
                tokio::select! {
                    () = token.cancelled() => return Err(Key::NoDocumentation),
                    () = tokio::time::sleep(std::time::Duration::from_millis(320)) => {}
                }
            }
            let data = snapshot.load(&path).await?;
            let inside = snapshot
                .absolute_position(&data, inside)
                .ok_or(Key::NoDocumentation)?;
            let signature = signature.and_then(|p| snapshot.absolute_position(&data, p));
            let snapshot = data;
            let mut server = tokio::select! {
                () = token.cancelled() => return Err(Key::NoDocumentation),
                service = service.lock() => service
            };
            server.configure(&configured);
            server.maintain(&root, buffers).await;
            let query = |method| Query::Cancellable(method, token.clone());
            if let Some(position) = signature {
                let value = server
                    .request(
                        &root,
                        &path,
                        &snapshot,
                        position,
                        query("textDocument/signatureHelp"),
                    )
                    .await
                    .map_err(|_| Key::NoParameterInfo)?;
                return signature_content(&value).ok_or(Key::NoParameterInfo);
            }
            if css && name.starts_with("--") {
                let v = server
                    .request(&root, &path, &snapshot, inside, query("qiwe/cssVariable"))
                    .await
                    .unwrap_or_default();
                if let Some(sources) = v["sources"].as_array().filter(|s| !s.is_empty()) {
                    return Ok(Content {
                        title: name,
                        note: None,
                        blocks: sources
                            .iter()
                            .take(32)
                            .filter_map(|s| s.as_str().map(|s| Block::Plain(s.to_owned())))
                            .collect(),
                        color: v["color"].as_str().map(str::to_owned),
                    });
                }
            }
            let response = server
                .request(&root, &path, &snapshot, inside, query("textDocument/hover"))
                .await;
            let missing = match &response {
                Err(err) if err.kind() != std::io::ErrorKind::Unsupported => {
                    Key::EditorLanguageUnavailable
                }
                _ => Key::NoDocumentation,
            };
            let referred = response.unwrap_or_default();
            let property = css.then(|| hover::property(&referred, &snapshot)).flatten();
            let check_keyword = css && (css_marker || property.is_some_and(|p| p != name));
            let completions = if check_keyword && !token.is_cancelled() {
                server
                    .request(
                        &root,
                        &path,
                        &snapshot,
                        end,
                        query("textDocument/completion"),
                    )
                    .await
                    .unwrap_or_default()
            } else {
                Value::Null
            };
            let matched = hover::keyword(&completions, &name);
            let note = match (property, name.as_str()) {
                (Some("box-sizing"), "border-box") => Some(Key::CssBorderBox),
                (Some("box-sizing"), "content-box") => Some(Key::CssContentBox),
                (
                    Some(
                        "margin" | "margin-left" | "margin-right" | "margin-top" | "margin-bottom"
                        | "margin-inline" | "margin-block",
                    ),
                    "auto",
                ) => Some(Key::CssMarginAuto),
                (Some(_), "var") if function => Some(Key::CssVariableFunction),
                _ => None,
            };
            let label = matched.map(|(label, _)| label).unwrap_or(&name);
            let contextual = matched.is_some() || note.is_some();
            let title = match property {
                Some(p) if p != name && contextual => format!("{p}: {label}"),
                Some(p) => p.to_owned(),
                None => label.to_owned(),
            };
            let mut blocks = matched
                .map(|(_, doc)| hover::blocks(doc))
                .unwrap_or_default();
            blocks.extend(hover::blocks(&referred["contents"]));
            (!blocks.is_empty() || note.is_some())
                .then_some(Content {
                    title,
                    note,
                    blocks,
                    color: None,
                })
                .ok_or(missing)
        })
        .map(move |content| Event::Received(revision, content).message())
    }
}

fn signature_content(value: &Value) -> Option<Content> {
    let signatures = value["signatures"].as_array()?;
    let signature = signatures
        .get(value["activeSignature"].as_u64().unwrap_or(0) as usize)
        .or_else(|| signatures.first())?;
    let title = signature["label"].as_str()?.to_owned();
    let index = signature["activeParameter"]
        .as_u64()
        .or_else(|| value["activeParameter"].as_u64())
        .unwrap_or(0) as usize;
    let mut blocks = Vec::new();
    let parameter = signature["parameters"].get(index);
    if let Some(parameter) = parameter {
        let name = match &parameter["label"] {
            Value::Array(pair) if pair.len() == 2 => {
                let units = title.encode_utf16().collect::<Vec<_>>();
                let from = usize::try_from(pair[0].as_u64()?).ok()?;
                let to = usize::try_from(pair[1].as_u64()?).ok()?;
                String::from_utf16(units.get(from..to)?).ok()
            }
            label => label.as_str().map(str::to_owned),
        };
        if let Some(name) = name {
            blocks.push(Block::Code {
                language: String::new(),
                source: name,
            });
        }
        blocks.extend(hover::blocks(&parameter["documentation"]));
    }
    blocks.extend(hover::blocks(&signature["documentation"]));
    Some(Content {
        title,
        note: parameter.map(|_| Key::ActiveParameter),
        blocks,
        color: None,
    })
}

#[cfg(test)]
mod tests;
