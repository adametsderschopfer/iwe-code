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

#[tokio::test]
#[ignore = "requires rust-analyzer and the official Rust language profile"]
async fn editor_expands_a_workspace_macro_with_the_installed_rust_package() {
    use crate::{app::editor::menu, infrastructure::language_server::routing};
    use std::path::PathBuf;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='expand'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    let file = root.join("src/lib.rs");
    let source =
        "macro_rules! twice { ($n:expr) => { $n + $n }; }\npub fn value() -> u32 { twice!(21) }\n";
    std::fs::write(&file, source).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Macros".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.open_file(file);
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new(source.into(), "rs")));
    assert!(!app.can_expand_macro());
    let profile = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/rust/language.json");
    let adapter = std::env::current_exe().unwrap();
    let packs = routing::load(vec![(profile.clone(), adapter.clone(), true)]).unwrap();
    let _ = app.apply_language_packs(0, root.clone(), Ok(packs));
    assert!(
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
            .find(Id::from(format!("text-editor-{tab}")))
            .is_ok()
    );
    let open_menu = |app: &mut App, line: usize, column: usize| {
        let _ = app.update(menu::message(menu::Event::Open(
            tab,
            iced::Point::ORIGIN,
            Some(text_editor::Position { line, column }),
        )));
    };
    open_menu(
        &mut app,
        1,
        source.lines().nth(1).unwrap().find("twice").unwrap() + 2,
    );
    assert!(
        app.editor_menu_items(app.editor.menu.as_ref().unwrap())
            .contains(&menu::Action::ExpandMacro)
    );
    finish(
        &mut app,
        menu::message(menu::Event::Choose(menu::Action::ExpandMacro)),
    )
    .await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|r| r.card.as_ref())
        .unwrap();
    assert!(card.title.contains("twice"), "{}", card.title);
    assert!(
        matches!(&card.blocks[..], [Body::Code { language, source }] if language == "rust" && source.replace(' ', "").contains("21+21"))
    );
    assert!(
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
            .find(Id::from("editor-documentation"))
            .is_ok()
    );
    open_menu(&mut app, 1, 8);
    finish(
        &mut app,
        menu::message(menu::Event::Choose(menu::Action::ExpandMacro)),
    )
    .await;
    assert!(app.editor.documentation.is_none());
    let packs = routing::load(vec![(profile, adapter, false)]).unwrap();
    let _ = app.apply_language_packs(0, root, Ok(packs));
    assert!(!app.can_expand_macro());
}

#[tokio::test]
#[ignore = "uses the official TypeScript, Rust, Go, and PHP profiles and their language servers"]
async fn editor_completes_and_documents_a_project_symbol_in_each_language() {
    use crate::{app::editor, infrastructure::language_server::routing};
    use std::path::PathBuf;
    let packs = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    for (package, file, manifest, config, source, prefix, expected) in [
        (
            "typescript",
            "badge.ts",
            "tsconfig.json",
            "{}",
            "/** Returns the badge label. */\nfunction badgeLabel(): string { return 'ok'; }\nconst result = badgeLa;\n",
            "badgeLa",
            "badgeLabel",
        ),
        (
            "typescript",
            "badge.js",
            "jsconfig.json",
            "{\"compilerOptions\":{\"checkJs\":true}}",
            "/** Returns the badge label. */\nfunction badgeLabel() { return 'ok'; }\nconst result = badgeLa;\n",
            "badgeLa",
            "badgeLabel",
        ),
        (
            "rust",
            "src/lib.rs",
            "Cargo.toml",
            "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n",
            "/// Returns the badge label.\nfn badge_label() -> u32 { 1 }\npub fn demo() { let _ = badge_la; }\n",
            "badge_la",
            "badge_label",
        ),
        (
            "go",
            "badge.go",
            "go.mod",
            "module example.test/badges\n\ngo 1.23.0\n",
            "package badges\n// BadgeLabel returns the badge label.\nfunc BadgeLabel() string { return \"ok\" }\nfunc Demo() { _ = BadgeLa }\n",
            "BadgeLa",
            "BadgeLabel",
        ),
        (
            "php",
            "Badge.php",
            "composer.json",
            "{\"name\":\"example/badges\"}",
            "<?php\nclass Badge {\n/** Returns the badge label. */\npublic function badgeLabel(): string { return 'ok'; }\npublic function demo() { return $this->badgeLa(); }\n}\n",
            "badgeLa",
            "badgeLabel",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(root.join(manifest), config).unwrap();
        std::fs::write(&path, source).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Symbols".into(), vec![root.clone()]);
        app.loaded = true;
        let profiles = routing::load(vec![(
            packs.join("packages").join(package).join("language.json"),
            std::env::current_exe().unwrap(),
            true,
        )])
        .unwrap();
        let _ = app.apply_language_packs(0, root, Ok(profiles));
        let _ = app.open_file(path.clone());
        let tab = app.preview().id;
        let _ = app.finish_preview(
            tab,
            Ok(Document::new(
                source.into(),
                path.extension().unwrap().to_str().unwrap(),
            )),
        );
        let at = source.rfind(prefix).unwrap();
        let position = |byte: usize| text_editor::Position {
            line: source[..byte].bytes().filter(|b| *b == b'\n').count(),
            column: source[..byte].rsplit('\n').next().unwrap().len(),
        };
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(text_editor::Cursor {
                position: position(at + prefix.len()),
                selection: None,
            });
        let index = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                finish(&mut app, Message::Editor(editor::Event::Complete(tab))).await;
                if let Some(index) = app.editor.suggestions.as_ref().and_then(|s| {
                    s.items.iter().position(|it| {
                        it["label"].as_str().is_some_and(|v| {
                            v == expected
                                || v.strip_prefix(expected)
                                    .is_some_and(|suffix| suffix.starts_with('('))
                        })
                    })
                }) {
                    break index;
                }
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{file}: project completion missing"));
        assert!(
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
                .find(Id::from("editor-completion-popup"))
                .is_ok()
        );
        finish(
            &mut app,
            Message::Editor(editor::Event::AcceptCompletion(index)),
        )
        .await;
        assert!(
            app.editor_buffer().unwrap().document.text[at..].starts_with(expected),
            "{file}"
        );
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(text_editor::Cursor {
                position: position(at + 2),
                selection: None,
            });
        finish(&mut app, Event::AtCaret.message()).await;
        let card = app
            .editor
            .documentation
            .as_ref()
            .and_then(|r| r.card.as_ref())
            .unwrap_or_else(|| panic!("{file}: no documentation"));
        let body = card
            .blocks
            .iter()
            .map(|part| match part {
                Body::Plain(s) | Body::Code { source: s, .. } => s.clone(),
                Body::Markdown(items) => format!("{items:?}"),
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            body.to_lowercase().contains("badge label"),
            "{file}: {body}"
        );
        assert!(
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 720.), app.view())
                .find(Id::from("editor-documentation"))
                .is_ok()
        );
        let _ = app.update(Event::Close.message());
        let _ = app.update(Message::Editor(editor::Event::Undo(tab, false)));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            source,
            "{file}"
        );
    }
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
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: vec![Diagnostic {
            source: Some("fixture".into()),
            code: Some(crate::domain::language::DiagnosticCode::Number(123)),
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
    assert!(screen(&app).find("fixture [123]").is_ok());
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
    assert!(
        matches!(content.blocks.last(),Some(crate::domain::language::hover::Block::Code {source,..}) if source=="different()")
    );
    assert!(super::signature_content(&serde_json::json!({"signatures":[]})).is_none());
}

#[tokio::test]
#[ignore = "requires the official TypeScript profile and TypeScript Language Server"]
async fn parameter_card_tracks_comma_and_cursor_motion_with_unsaved_arguments() {
    use crate::{app::editor, infrastructure::language_server::routing};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = root.join("badge.ts");
    let source = "function badge(first: number, second?: string) {}\nbadge(1);\n";
    std::fs::write(root.join("tsconfig.json"), "{}").unwrap();
    std::fs::write(&path, source).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Parameters".into(), vec![root.clone()]);
    app.loaded = true;
    let profile = std::path::PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/typescript/language.json");
    let packs = routing::load(vec![(profile, std::env::current_exe().unwrap(), true)]).unwrap();
    let _ = app.apply_language_packs(0, root, Ok(packs));
    let _ = app.open_file(path);
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new(source.into(), "ts")));
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(text_editor::Cursor {
            position: text_editor::Position { line: 1, column: 7 },
            selection: None,
        });
    fn active(app: &App) -> &str {
        let request = app.editor.documentation.as_ref().unwrap();
        let card = request.card.as_ref().unwrap();
        assert_eq!(card.note, Some(Key::ActiveParameter));
        match &card.blocks[0] {
            Body::Code { source, .. } => source,
            _ => panic!("missing active parameter"),
        }
    }
    finish(&mut app, Event::Signature.message()).await;
    assert!(active(&app).contains("first"));
    finish(
        &mut app,
        Message::Editor(editor::Event::Action(
            tab,
            text_editor::Action::Edit(text_editor::Edit::Insert(',')),
        )),
    )
    .await;
    assert!(active(&app).contains("second"));
    finish(
        &mut app,
        Message::Editor(editor::Event::Action(
            tab,
            text_editor::Action::Move(text_editor::Motion::Left),
        )),
    )
    .await;
    assert!(active(&app).contains("first"));
    let revision = app.editor.documentation.as_ref().unwrap().revision;
    finish(
        &mut app,
        Message::Editor(editor::Event::Action(
            tab,
            text_editor::Action::Scroll { lines: 1 },
        )),
    )
    .await;
    assert_eq!(
        app.editor.documentation.as_ref().unwrap().revision,
        revision
    );
    let notices = app.notifications.items.len();
    finish(
        &mut app,
        Message::Editor(editor::Event::Action(
            tab,
            text_editor::Action::Move(text_editor::Motion::End),
        )),
    )
    .await;
    assert!(app.editor.documentation.is_none());
    assert_eq!(app.notifications.items.len(), notices);
}
