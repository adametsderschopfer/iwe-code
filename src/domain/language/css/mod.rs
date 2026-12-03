//! Read CSS tokens and source positions without interpreting selectors against a DOM.

use super::{Position, Range};
use crate::domain::editor::colors::{self, Rgba};
use cssparser::{Delimiter, ParseError, Parser, ParserInput, SourceLocation, Token};
use std::ops::Range as Bytes;

#[derive(Debug)]
pub(crate) struct Declaration {
    pub name: String,
    pub range: Range,
    pub bytes: Bytes<usize>,
    pub value: String,
    pub context: String,
    pub dependencies: Vec<String>,
    pub important: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Variable {
    pub expression: Bytes<usize>,
    pub name: String,
    pub bytes: Bytes<usize>,
    pub fallback: Option<String>,
    pub context: String,
}

#[derive(Debug)]
pub(crate) struct Link {
    pub path: String,
    pub bytes: Bytes<usize>,
    pub import: bool,
    pub conditional: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Sheet {
    pub declarations: Vec<Declaration>,
    pub variables: Vec<Variable>,
    pub links: Vec<Link>,
    pub registered: Vec<String>,
    pub incomplete: bool,
}

fn position(source: SourceLocation) -> Position {
    Position {
        line: source.line,
        character: source.column - 1,
    }
}

fn rest<'i>(input: &mut Parser<'i, '_>) -> &'i str {
    let start = input.position();
    while input.next().is_ok() {}
    input.slice_from(start).trim()
}

pub(crate) fn variable_value(text: &str) -> Option<(String, Option<String>)> {
    let mut source = ParserInput::new(text);
    let mut parser = Parser::new(&mut source);
    parser.expect_function_matching("var").ok()?;
    let result = parser
        .parse_nested_block(|body| {
            let name = body.expect_ident_cloned()?.to_string();
            if !name.starts_with("--") {
                return Err(body.new_custom_error::<(), ()>(()));
            }
            let fallback = body
                .try_parse(Parser::expect_comma)
                .ok()
                .map(|()| rest(body).to_owned());
            Ok((name, fallback))
        })
        .ok()?;
    parser.expect_exhausted().ok()?;
    Some(result)
}

pub(crate) fn literal_color(text: &str) -> Option<Rgba> {
    if text.eq_ignore_ascii_case("transparent") {
        return Some(Rgba([0; 4]));
    }
    if let Ok((r, g, b)) = cssparser::color::parse_named_color(text) {
        return Some(Rgba([r, g, b, 255]));
    }
    colors::literals(text)
        .find(|(range, _)| *range == (0..text.len()))
        .map(|(_, color)| color)
}

impl Sheet {
    pub(crate) fn parse(text: &str) -> Self {
        let mut sheet = Self::default();
        let mut source = ParserInput::new(text);
        sheet.scan(&mut Parser::new(&mut source), "", 0, true);
        sheet
    }

    fn scan(&mut self, input: &mut Parser<'_, '_>, context: &str, depth: usize, rules: bool) {
        if depth >= 64 {
            self.incomplete = true;
            return;
        }
        let mut statement_start = input.position();
        let mut first = true;
        loop {
            if self.declarations.len() + self.variables.len() + self.links.len() >= 8192 {
                self.incomplete = true;
                return;
            }
            input.skip_whitespace();
            let start = input.position();
            if first {
                statement_start = start;
            }
            let start_position = position(input.current_source_location());
            let Ok(token) = input.next().cloned() else {
                break;
            };
            let end = input.position();
            let bytes = start.byte_index()..end.byte_index();
            match token {
                Token::Ident(name)
                    if rules && first && !context.is_empty() && name.starts_with("--") =>
                {
                    let range = Range {
                        start: start_position,
                        end: position(input.current_source_location()),
                    };
                    if input.try_parse(Parser::expect_colon).is_ok() {
                        let value: Result<_, ParseError<'_, ()>> =
                            input.parse_until_before(Delimiter::Semicolon, |body| {
                                let start = body.position();
                                let first_var = self.variables.len();
                                self.scan(body, context, depth + 1, false);
                                let dependencies = self.variables[first_var..]
                                    .iter()
                                    .map(|var| var.name.clone())
                                    .collect();
                                Ok((body.slice_from(start).trim().to_owned(), dependencies))
                            });
                        if let Ok((mut value, dependencies)) = value {
                            let important =
                                value.rsplit_once('!').and_then(|(prefix, priority)| {
                                    let mut source = ParserInput::new(priority);
                                    let mut parser = Parser::new(&mut source);
                                    parser.expect_ident_matching("important").ok()?;
                                    parser.expect_exhausted().ok()?;
                                    Some(prefix.trim_end().len())
                                });
                            if let Some(end) = important {
                                value.truncate(end);
                            }
                            self.declarations.push(Declaration {
                                name: name.to_string(),
                                range,
                                bytes,
                                value,
                                context: context.to_owned(),
                                dependencies,
                                important: important.is_some(),
                            });
                        }
                    }
                }
                Token::AtKeyword(name) if rules && first && name.eq_ignore_ascii_case("import") => {
                    let _: Result<_, ParseError<'_, ()>> =
                        input.parse_until_before(Delimiter::Semicolon, |body| {
                            body.skip_whitespace();
                            let start = body.position();
                            let path = body.expect_url_or_string()?.to_string();
                            let end = body.position();
                            let conditional = !body.is_exhausted();
                            rest(body);
                            self.links.push(Link {
                                path,
                                bytes: start.byte_index()..end.byte_index(),
                                import: true,
                                conditional,
                            });
                            Ok(())
                        });
                }
                Token::AtKeyword(name)
                    if rules && first && name.eq_ignore_ascii_case("property") =>
                {
                    if let Ok(property) = input.try_parse(Parser::expect_ident_cloned) {
                        self.registered.push(property.to_string());
                    }
                }
                Token::UnquotedUrl(path) => self.links.push(Link {
                    path: path.to_string(),
                    bytes,
                    import: false,
                    conditional: false,
                }),
                Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                    let result: Result<_, ParseError<'_, ()>> = input
                        .parse_nested_block(|body| Ok(body.expect_string_cloned()?.to_string()));
                    if let Ok(path) = result {
                        self.links.push(Link {
                            path,
                            bytes: start.byte_index()..input.position().byte_index(),
                            import: false,
                            conditional: false,
                        });
                    }
                }
                Token::Function(name) if name.eq_ignore_ascii_case("var") => {
                    let variable: Result<_, ParseError<'_, ()>> =
                        input.parse_nested_block(|body| {
                            body.skip_whitespace();
                            let start = body.position();
                            let name = body.expect_ident_cloned()?;
                            if !name.starts_with("--") {
                                return Err(body.new_custom_error::<(), ()>(()));
                            }
                            let bytes = start.byte_index()..body.position().byte_index();
                            let fallback = if body.try_parse(Parser::expect_comma).is_ok() {
                                let start = body.position();
                                self.scan(body, context, depth + 1, false);
                                Some(body.slice_from(start).trim().to_owned())
                            } else {
                                None
                            };
                            Ok(Variable {
                                expression: bytes.clone(),
                                name: name.to_string(),
                                bytes,
                                fallback,
                                context: context.to_owned(),
                            })
                        });
                    if let Ok(mut variable) = variable {
                        variable.expression = start.byte_index()..input.position().byte_index();
                        self.variables.push(variable);
                    }
                }
                Token::CurlyBracketBlock if rules => {
                    let selector = input.slice(statement_start..start).trim();
                    let context = if context.is_empty() {
                        selector.to_owned()
                    } else {
                        format!("{context} {{ {selector}")
                    };
                    if context.len() <= 4096 {
                        let _: Result<_, ParseError<'_, ()>> = input.parse_nested_block(|body| {
                            self.scan(body, &context, depth + 1, true);
                            Ok(())
                        });
                    } else {
                        self.incomplete = true;
                    }
                    first = true;
                    statement_start = input.position();
                    continue;
                }
                Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => {
                    let _: Result<_, ParseError<'_, ()>> = input.parse_nested_block(|body| {
                        self.scan(body, context, depth + 1, false);
                        Ok(())
                    });
                }
                Token::Semicolon => {
                    first = true;
                    statement_start = end;
                    continue;
                }
                _ => {}
            }
            first = false;
        }
    }
}

#[cfg(test)]
mod tests;
