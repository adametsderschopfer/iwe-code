use super::*;
use crate::{
    i18n::{I18n, Language},
    ui::{code::Document, theme::iced},
};
use iced::{
    futures::StreamExt,
    keyboard::{self, Modifiers, key},
    widget::{Id, text_editor},
};
use std::rc::Rc;

fn project() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("style.css");
    let text = "a:focus-visible::before { box-sizing: border-box;\nmargin:auto;\noverflow:auto;\noutline:3px solid var(--ui-primary);\nmargin:future-token;\n}\n@media screen {}\n:root { --ui-primary:#3366ff; }";
    std::fs::write(&source, text).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Work".into(), vec![root]);
    app.loaded = true;
    let _ = app.open_file(source);
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::new(text.into(), "css")));
    (temp, app)
}

async fn finish(app: &mut App, message: Message) {
    let Some(mut actions) = iced_test::runtime::task::into_stream(app.update(message)) else {
        return;
    };
    while let Some(action) = actions.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
}

#[test]
fn rejects_responses_after_the_pointer_left_the_document() {
    let (_dir, mut app) = project();
    let tab = app.preview().id;
    let symbol = Symbol {
        line: 0,
        bytes: 12..22,
    };
    let _ = app.update(Event::Point(tab, Some(symbol)).message());
    let revision = app.editor.documentation.as_ref().unwrap().revision;
    let _ = app.update(Event::Point(tab, None).message());
    let _ = app.update(
        Event::Received(
            revision,
            Ok(Content {
                title: "late".into(),
                note: None,
                blocks: vec![],
                color: None,
            }),
        )
        .message(),
    );
    assert!(app.editor.documentation.is_none());
}

#[test]
fn hover_preserves_the_current_token_during_diagnostics_scrolling_and_tab_changes() {
    use crate::domain::language::{Diagnostic, Range};
    let (project, mut app) = project();
    let tab = app.preview().id;
    let text = format!("a {{ margin: auto; }}\n{}", ".filler {}\n".repeat(120));
    let _ = app.update(Message::Editor(super::super::Event::Replace(tab, text)));
    let content = |title: &str| {
        Ok(Content {
            title: title.into(),
            note: None,
            color: None,
            blocks: vec![Block::Plain(title.into())],
        })
    };
    let _ = app.update(
        Event::Point(
            tab,
            Some(Symbol {
                line: 0,
                bytes: 4..10,
            }),
        )
        .message(),
    );
    let previous = app.editor.documentation.as_ref().unwrap().revision;
    let _ = app.update(
        Event::Point(
            tab,
            Some(Symbol {
                line: 0,
                bytes: 12..16,
            }),
        )
        .message(),
    );
    let current = app.editor.documentation.as_ref().unwrap().revision;
    let _ = app.update(Event::Received(previous, content("stale property")).message());
    assert!(app.editor.documentation.as_ref().unwrap().card.is_none());
    let _ = app.update(Event::Received(current, content("current value")).message());
    app.editor.diagnostics = Some(super::super::diagnostics::Report {
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: vec![Diagnostic {
            range: Range {
                start: Position {
                    line: 0,
                    character: 12,
                },
                end: Position {
                    line: 0,
                    character: 16,
                },
            },
            message: "Overlapping diagnostic".into(),
            severity: Some(2),
        }],
        failed: false,
        issue: None,
    });
    fn screen(app: &App) -> iced_test::Simulator<'_, Message, iced::Theme> {
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
    }
    assert!(screen(&app).find("Overlapping diagnostic").is_ok());
    let _ = app.update(Message::Editor(super::super::Event::Action(
        tab,
        text_editor::Action::Scroll { lines: 80 },
    )));
    assert!(screen(&app).find(Id::from("editor-documentation")).is_err());
    let second = project.path().join("second.css");
    let _ = app.open_file(second);
    let _ = app.update(Event::Received(current, content("stale document")).message());
    assert!(app.editor.documentation.is_none());
}

#[test]
fn scrolling_at_the_edges_of_a_pointer_card_keeps_the_document_and_its_anchor_in_place() {
    use iced::{Point, mouse};
    let (_project, mut app) = project();
    let tab = app.preview().id;
    let source = format!("a {{ margin: auto; }}\n{}", ".another {}\n".repeat(100));
    let _ = app.update(Message::Editor(super::super::Event::Replace(tab, source)));
    let _ = app.update(
        Event::Point(
            tab,
            Some(Symbol {
                line: 0,
                bytes: 4..10,
            }),
        )
        .message(),
    );
    let revision = app.editor.documentation.as_ref().unwrap().revision;
    let _ = app.update(
        Event::Received(
            revision,
            Ok(Content {
                title: "margin".into(),
                note: None,
                color: None,
                blocks: (0..40)
                    .map(|i| Block::Plain(format!("Example line {i}")))
                    .collect(),
            }),
        )
        .message(),
    );
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
    let editor = ui
        .find(Id::from(format!("text-editor-{tab}")))
        .unwrap()
        .bounds();
    let anchor = app.editor_buffer().unwrap().content.with_editor(|source| {
        let run = source.buffer().layout_runs().next().unwrap();
        let glyph = run.glyphs.iter().find(|g| g.start == 5).unwrap();
        Point::new(
            editor.x + 12. + glyph.x + glyph.w / 2.,
            editor.y + 12. + run.line_top + run.line_height / 2.,
        )
    });
    let card = ui.find(Id::from("editor-documentation")).unwrap().bounds();
    let move_to = |p| iced::Event::Mouse(mouse::Event::CursorMoved { position: p });
    let wheel = |y| {
        iced::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0., y },
        })
    };
    ui.point_at(anchor);
    ui.simulate([move_to(anchor)]);
    ui.point_at(card.center());
    ui.simulate([move_to(card.center()), wheel(2.)]);
    let snapshots = tempfile::tempdir().unwrap();
    let start = snapshots.path().join("before-scroll");
    assert!(
        ui.snapshot(&app.theme())
            .unwrap()
            .matches_hash(&start)
            .unwrap()
    );
    assert_eq!(ui.simulate([wheel(-4.)]), [iced::event::Status::Captured]);
    assert!(
        !ui.snapshot(&app.theme())
            .unwrap()
            .matches_hash(&start)
            .unwrap()
    );
    assert_eq!(
        ui.find(Id::from("editor-documentation")).unwrap().bounds(),
        card
    );
    ui.simulate([wheel(-100.), wheel(-100.)]);
    for message in ui.into_messages() {
        assert!(!matches!(
            message,
            Message::Editor(super::super::Event::Action(
                _,
                text_editor::Action::Scroll { .. }
            ))
        ));
        let _ = app.update(message);
    }
    assert_eq!(
        app.editor
            .documentation
            .as_ref()
            .and_then(|r| r.card.as_ref())
            .unwrap()
            .title,
        "margin"
    );
}

#[test]
fn code_examples_keep_their_whitespace_and_use_the_current_syntax_palette() {
    use crate::ui::{code::snippets::Snippets, theme::syntax};
    let snippets = Snippets::default();
    let code = "export const label = \"вход\";\r\n\treturn label;";
    for theme in [iced::Theme::Light, iced::Theme::Dark] {
        let spans = snippets.spans("typescript", code, &theme);
        let rendered: String = spans.iter().map(|s| s.text.as_ref()).collect();
        assert_eq!(rendered, code);
        assert!(
            spans
                .iter()
                .any(|s| s.color == Some(syntax::KEYWORD.resolve(&theme)))
        );
        assert!(
            spans
                .iter()
                .any(|s| s.color == Some(syntax::STRING.resolve(&theme)))
        );
        let unknown = snippets.spans("unknown-syntax", code, &theme);
        assert_eq!(unknown[0].text, code);
        assert!(unknown[0].color.is_none());
    }
}

#[test]
fn a_short_card_above_a_symbol_touches_the_hovered_line() {
    let (_project, mut app) = project();
    let tab = app.preview().id;
    let source = ".sample {}\n".repeat(120);
    let _ = app.update(Message::Editor(super::super::Event::Replace(tab, source)));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
    let editor = ui
        .find(Id::from(format!("text-editor-{tab}")))
        .unwrap()
        .bounds();
    let (line, top) = app.editor_buffer().unwrap().content.with_editor(|e| {
        let run = e
            .buffer()
            .layout_runs()
            .find(|r| r.line_top > editor.height * 0.78 && !r.glyphs.is_empty())
            .unwrap();
        (run.line_i, editor.y + 12. + run.line_top)
    });
    drop(ui);
    let _ = app.update(Event::Point(tab, Some(Symbol { line, bytes: 1..7 })).message());
    let revision = app.editor.documentation.as_ref().unwrap().revision;
    let _ = app.update(
        Event::Received(
            revision,
            Ok(Content {
                title: "sample".into(),
                note: None,
                color: None,
                blocks: vec![Block::Plain("A short example".into())],
            }),
        )
        .message(),
    );
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
    let popup = ui.find(Id::from("editor-documentation")).unwrap().bounds();
    assert!(
        (popup.y + popup.height - top).abs() < 1.,
        "{popup:?}; hovered line starts at {top}"
    );
}

#[tokio::test]
#[ignore = "requires vscode-css-language-server"]
async fn css_hover_and_quick_documentation_use_the_real_server() {
    let (_dir, mut app) = project();
    let tab = app.preview().id;
    finish(
        &mut app,
        Message::Editor(super::super::Event::RefreshDiagnostics),
    )
    .await;
    assert!(
        app.editor
            .diagnostics
            .as_ref()
            .is_some_and(|report| !report.failed)
    );
    let pointer = |app: &App, needle: &str, offset: usize| {
        let mut window =
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
        let bounds = window
            .find(Id::from(format!("text-editor-{tab}")))
            .unwrap()
            .bounds();
        let buffer = app.editor_buffer().unwrap();
        let point = buffer.content.with_editor(|editor| {
            let run = editor
                .buffer()
                .layout_runs()
                .find(|run| run.text.contains(needle))
                .unwrap();
            let byte = run.text.find(needle).unwrap() + offset;
            let glyph = run.glyphs.iter().find(|g| g.start == byte).unwrap();
            iced::Point::new(
                bounds.x + 12. + glyph.x + glyph.w / 2.,
                bounds.y + 12. + run.line_top + run.line_height / 2.,
            )
        });
        window.point_at(point);
        window.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: point,
        })]);
        window
            .into_messages()
            .find(|m| {
                matches!(
                    m,
                    Message::Editor(super::super::Event::Documentation(Event::Point(_, Some(_))))
                )
            })
            .unwrap()
    };
    let m = pointer(&app, "border-box", 1);
    finish(&mut app, m).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|r| r.card.as_ref())
        .unwrap();
    assert_eq!(card.note, Some(Key::CssBorderBox));
    assert_eq!(card.title, "box-sizing: border-box");
    assert!(
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
            .find(Id::from("editor-documentation"))
            .is_ok()
    );
    for (needle, offset, title) in [
        ("margin:auto", 8, "margin: auto"),
        ("overflow:auto", 10, "overflow: auto"),
        ("@media", 2, "@media"),
        (":focus-visible", 4, ":focus-visible"),
        ("::before", 4, "::before"),
        ("outline:", 2, "outline"),
        ("var(", 1, "outline: var"),
        ("solid", 2, "outline"),
        ("future-token", 3, "margin"),
        ("--ui-primary", 4, "--ui-primary"),
        ("3px", 1, "outline"),
    ] {
        let _ = app.update(Event::Close.message());
        let m = pointer(&app, needle, offset);
        finish(&mut app, m).await;
        let card = app
            .editor
            .documentation
            .as_ref()
            .and_then(|r| r.card.as_ref())
            .unwrap_or_else(|| panic!("expected documentation for {needle}"));
        if needle == "var(" {
            assert!(card.title.starts_with(title), "{}", card.title);
            assert_eq!(card.note, Some(Key::CssVariableFunction));
        } else if needle == "solid" {
            assert!(matches!(card.title.as_str(), "outline" | "outline: solid"));
            assert!(!card.blocks.is_empty());
        } else {
            assert_eq!(card.title, title, "{needle}");
        }
        if needle == "future-token" {
            let buffer = app.editor_buffer().unwrap();
            assert!(buffer.document.text.contains("margin:future-token;"));
            assert!(!buffer.document.dirty());
        }
        if title == "--ui-primary" {
            assert_eq!(card.color.as_deref(), Some("#3366ff"));
        }
        if needle == "margin:auto" {
            assert_eq!(card.note, Some(Key::CssMarginAuto));
        }
        if needle == "overflow:auto" {
            assert_ne!(card.note, Some(Key::CssMarginAuto));
            assert!(!card.blocks.is_empty());
        }
    }
    let _ = app.update(Event::Close.message());
    let buffer = app
        .preview_for_request(tab)
        .unwrap()
        .editor
        .as_mut()
        .unwrap();
    let col = buffer.document.text.find("box-sizing").unwrap() + 3;
    let pos = text_editor::Position {
        line: 0,
        column: col,
    };
    buffer.content.move_to(text_editor::Cursor {
        position: pos,
        selection: None,
    });
    let shortcut = crate::app::shortcuts::key_message(
        &keyboard::Key::Character("q".into()),
        key::Physical::Code(key::Code::KeyQ),
        Modifiers::CTRL,
        &app.workspace.preferences.shortcuts,
    )
    .unwrap();
    finish(&mut app, shortcut).await;
    let request = app.editor.documentation.as_ref().unwrap();
    assert!(request.keyboard);
    let card = request.card.as_ref().unwrap();
    assert_eq!(card.title, "box-sizing");
    let style = markdown::Style::from(app.theme().native());
    let link = card
        .blocks
        .iter()
        .find_map(|body| {
            let Body::Markdown(items) = body else {
                return None;
            };
            items.iter().find_map(|item| {
                let markdown::Item::Paragraph(text) = item else {
                    return None;
                };
                text.spans(style).iter().find_map(|span| {
                    span.link
                        .as_ref()
                        .filter(|url| {
                            url.contains("developer.mozilla.org") && url.contains("box-sizing")
                        })
                        .cloned()
                })
            })
        })
        .expect("the property card contains a clickable MDN reference");
    let mut open =
        iced_test::runtime::task::into_stream(app.update(Event::Link(link.clone()).message()))
            .unwrap();
    assert!(
        matches!(open.next().await, Some(iced_test::runtime::Action::Output(Message::OpenUrl(url))) if url == link)
    );
    for (named, code) in [
        (key::Named::PageDown, key::Code::PageDown),
        (key::Named::PageUp, key::Code::PageUp),
        (key::Named::Escape, key::Code::Escape),
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
        ui.click(Id::from(format!("text-editor-{tab}"))).unwrap();
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            repeat: false,
            text: None,
        })]);
        let message = ui
            .into_messages()
            .find(|m| {
                matches!(
                    (named, m),
                    (
                        key::Named::PageDown,
                        Message::Editor(super::super::Event::Documentation(Event::Scroll(true)))
                    ) | (
                        key::Named::PageUp,
                        Message::Editor(super::super::Event::Documentation(Event::Scroll(false)))
                    ) | (
                        key::Named::Escape,
                        Message::Editor(super::super::Event::Documentation(Event::Close))
                    )
                )
            })
            .expect("focused editor accepts documentation controls");
        let _ = app.update(message);
    }
    assert!(app.editor.documentation.is_none());
    assert_eq!(app.editor_buffer().unwrap().content.cursor().position, pos);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view());
    ui.click(Id::from(format!("text-editor-{tab}"))).unwrap();
    ui.typewrite("x");
    let typed = ui
        .into_messages()
        .find(|message| {
            matches!(
                message,
                Message::Editor(super::super::Event::Action(
                    _,
                    text_editor::Action::Edit(text_editor::Edit::Insert('x'))
                ))
            )
        })
        .unwrap();
    let _ = app.update(typed);
    assert!(
        app.editor_buffer()
            .unwrap()
            .document
            .text
            .contains("boxx-sizing")
    );
}

#[test]
fn signature_uses_active_overload_and_utf16_parameter_bounds() {
    let value = serde_json::json!({"activeSignature":1,"activeParameter":0,"signatures":[{"label":"different()"},{
        "label":"f(🌳, age: number)","activeParameter":1,"parameters":[{"label":"🌳"},{"label":[6,17],"documentation":"User age"}]
    }]});
    let content = super::signature_content(&value).unwrap();
    assert_eq!(content.title, "f(🌳, age: number)");
    assert!(
        matches!(&content.blocks[0],crate::domain::language::hover::Block::Code {source,..} if source=="age: number")
    );
    assert!(super::signature_content(&serde_json::json!({"signatures":[]})).is_none());
}
