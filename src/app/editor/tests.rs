use super::*;
use crate::ui::theme::iced;
use crate::{
    i18n::{I18n, Language},
    ui::code::Document,
};
use std::rc::Rc;

#[test]
fn loading_keeps_line_endings_and_leaves_offscreen_lines_unshaped() {
    let text = format!(
        "{}{}",
        "é中".repeat(1000),
        "\r\nline\rnext\n\rfinal\n".repeat(500)
    );
    let content = loading::content(&text);
    assert_eq!(content.text(), text);
    assert_eq!(
        content.cursor().position,
        text_editor::Position { line: 0, column: 0 }
    );
    content.with_editor(|editor| {
        assert!(
            editor
                .buffer()
                .lines
                .iter()
                .skip(1)
                .all(|line| line.layout_opt().is_none())
        );
    });
}

fn screen(app: &App) -> iced_test::Simulator<'_, Message, iced::Theme> {
    iced_test::Simulator::with_size(iced::Settings::default(), (1600., 900.), app.view())
}

#[test]
fn a_late_usage_list_at_the_same_caret_cannot_replace_the_latest_command() {
    let mut app = app();
    let tab = app.preview().id;
    let caret = app.editor_buffer().unwrap().content.cursor().position;
    let source =
        semantic_source::Snapshot::Editor(app.editor_buffer().unwrap().document.text.clone());
    let generation = app.generation;
    let reply = |revision| {
        Message::Editor(Event::Definitions(
            generation,
            tab,
            source.clone(),
            definition::Origin::Caret(caret, revision),
            Ok(definition::Locations {
                targets: Vec::new(),
                usages: Some("old".into()),
            }),
        ))
    };
    let first = app.update_editor(Event::Definition);
    drop(first);
    let previous = app.editor.location_search.as_ref().unwrap().cancel.clone();
    assert!(!previous.is_cancelled());
    let revision = app.editor.definition_revision;
    let old = reply(revision);
    let _ = app.update_editor(Event::NavigateTo(definition::Location::Type));
    assert!(previous.is_cancelled());
    let _ = app.update(old);
    assert!(app.editor.usage_symbol.is_none());
    let late = reply(app.editor.definition_revision);
    let active = app.editor.location_search.as_ref().unwrap().cancel.clone();
    let mut ui = screen(&app);
    ui.tap_key(iced::keyboard::key::Named::Escape);
    let escape = ui
        .into_messages()
        .find(|msg| matches!(msg, Message::Editor(Event::DismissDefinitions)))
        .expect("Escape cancels the pending location search");
    let _ = app.update(escape);
    assert!(active.is_cancelled());
    assert!(app.editor.location_search.is_none());
    let _ = app.update(late);
    assert!(app.editor.usage_symbol.is_none());
}

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space(
        "Work".into(),
        vec![PathBuf::from("project"), PathBuf::from("other")],
    );
    app.loaded = true;
    let _ = app.open_file(PathBuf::from("project/file.txt"));
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::new("original\r\n".into(), "txt")));
    app
}

fn edit(app: &mut App, value: &str) {
    let id = app.preview().id;
    let _ = app.update_editor(Event::Action(id, text_editor::Action::SelectAll));
    let _ = app.update_editor(Event::Action(
        id,
        text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(value.into()))),
    ));
}

#[test]
fn editing_cancels_the_previous_completion_before_another_request_starts() {
    let mut app = app();
    let cancellation = tokio_util::sync::CancellationToken::new();
    app.editor.completion_cancel = Some(cancellation.clone());
    edit(&mut app, "changed");
    assert!(cancellation.is_cancelled());
    assert!(app.editor.completion_cancel.is_none());
}

#[tokio::test]
async fn plain_glyph_click_focuses_the_editor_and_types_at_the_pointer_with_or_without_documentation()
 {
    use iced::{Event as Input, keyboard::Modifiers, mouse};
    use iced_test::{
        core::{clipboard, renderer::Headless},
        runtime::{UserInterface, user_interface},
    };
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1600., 900.);
    let text = "/* comment word */\n.card { box-sizing: border-box; }";
    for (line, word, card_visible) in [
        (0, "comment", false),
        (1, "box-sizing", false),
        (1, "box-sizing", true),
    ] {
        let mut app = app();
        let _ = app.open_file(PathBuf::from("project/style.css"));
        let tab = app.preview().id;
        let _ = app.finish_preview(tab, Ok(Document::new(text.to_owned(), "css")));
        let start = text.lines().nth(line).unwrap().find(word).unwrap();
        let point = {
            let mut ui = screen(&app);
            let bounds = ui
                .find(iced::widget::Id::from(format!("text-editor-{tab}")))
                .unwrap()
                .bounds();
            app.editor_buffer().unwrap().content.with_editor(|editor| {
                let run = editor
                    .buffer()
                    .layout_runs()
                    .find(|r| r.line_i == line)
                    .unwrap();
                let glyph = run.glyphs.iter().find(|g| g.start == start + 2).unwrap();
                iced::Point::new(
                    bounds.x + 12. + glyph.x + glyph.w * 0.2,
                    bounds.y + 12. + run.line_top + run.line_height * 0.5,
                )
            })
        };
        let events = [
            Input::Window(iced::window::Event::Focused),
            Input::Keyboard(iced::keyboard::Event::ModifiersChanged(Modifiers::empty())),
            Input::Mouse(mouse::Event::CursorMoved { position: point }),
            Input::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Input::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ];
        let mut cache = user_interface::Cache::default();
        for event in events
            .into_iter()
            .chain(iced_test::simulator::typewrite("Z"))
        {
            let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
            let mut messages = Vec::new();
            ui.update(
                std::slice::from_ref(&event),
                mouse::Cursor::Available(point),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            cache = ui.into_cache();
            assert!(
                !messages
                    .iter()
                    .any(|m| matches!(m, Message::Editor(Event::ClickDefinition(..))))
            );
            for message in messages {
                let _ = app.update(message);
            }
            if matches!(event, Input::Mouse(mouse::Event::CursorMoved { .. })) && card_visible {
                let request = app
                    .editor
                    .documentation
                    .as_mut()
                    .expect("hover from the pointer event");
                assert_eq!(request.symbol.bytes, start..start + word.len());
                request.card = Some(documentation::Card {
                    snippets: Default::default(),
                    title: word.to_owned(),
                    note: None,
                    blocks: vec![documentation::Body::Plain("Box dimensions".to_owned())],
                    color: None,
                });
            }
        }
        let mut expected = text.to_owned();
        expected.insert(text.find(word).unwrap() + 2, 'Z');
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            expected,
            "{word}, card={card_visible}"
        );
        assert_eq!(app.preview().id, tab);
    }
}

#[tokio::test]
#[ignore = "requires the frontend fixture projects and their installed language servers"]
async fn frontend_diagnostics_follow_unsaved_edits_and_clear_after_undo() {
    use crate::infrastructure::language_server::routing;
    use iced::futures::StreamExt;

    async fn check(app: &mut App, message: &str, expected: bool, project: &str) {
        let mut messages = Vec::new();
        for _ in 0..12 {
            if let Some(mut stream) =
                iced_test::runtime::task::into_stream(app.update_editor(Event::RefreshDiagnostics))
            {
                while let Some(action) = stream.next().await {
                    if let iced_test::runtime::Action::Output(message) = action {
                        let _ = app.update(message);
                    }
                }
            }
            if let Some(report) = &app.editor.diagnostics
                && report.matches(app)
                && !report.failed
            {
                messages = report
                    .diagnostics
                    .iter()
                    .map(|d| d.message.clone())
                    .collect();
                if messages.iter().any(|m| m.contains(message)) == expected {
                    if project == "css" && !expected {
                        assert!(messages.is_empty(), "clean nested CSS: {messages:?}");
                    }
                    return;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        }
        panic!("{project}: expected {message:?} present={expected}, got {messages:?}");
    }
    let fixtures = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let packages =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap()).join("packages");
    for (project, provider, file, valid, invalid, expected) in [
        (
            "css",
            "css",
            "src/containers.css",
            "display: grid",
            "display grid",
            "colon expected",
        ),
        (
            "react",
            "typescript",
            "src/App.tsx",
            "displayName=\"Ada\"",
            "displayName={42}",
            "string",
        ),
        (
            "next",
            "typescript",
            "app/page.tsx",
            "href=\"/home\"",
            "href={42}",
            "not assignable",
        ),
        (
            "vue",
            "vue",
            "src/App.vue",
            "displayName=\"Ada\"",
            ":displayName=\"42\"",
            "string",
        ),
        (
            "nuxt",
            "typescript",
            "nuxt.config.ts",
            "'2025-05-15'",
            "true",
            "not assignable",
        ),
        (
            "angular",
            "angular",
            "src/app.html",
            "[rank]=\"1\"",
            "[rank]=\"title\"",
            "number",
        ),
        (
            "svelte",
            "svelte",
            "src/App.svelte",
            "displayName=\"Ada\"",
            "displayName={42}",
            "string",
        ),
        (
            "sveltekit",
            "svelte",
            "src/routes/+page.svelte",
            "data.title",
            "data.missingField",
            "missingField",
        ),
        (
            "astro",
            "astro",
            "index.astro",
            "displayName={person}",
            "displayName={42}",
            "string",
        ),
        (
            "react-native",
            "typescript",
            "styles.ts",
            "paddingHorizontal:",
            "float:",
            "float",
        ),
        (
            "expo",
            "typescript",
            "styles.ts",
            "'600'",
            "'unknownWeight'",
            "unknownWeight",
        ),
        (
            "react-native-unistyles",
            "typescript",
            "styles.ts",
            "theme.colors.primary",
            "theme.colors.missingToken",
            "missingToken",
        ),
        (
            "unistyles-v2",
            "typescript",
            "App.tsx",
            "styles.title",
            "styles.missingStyle",
            "missingStyle",
        ),
    ] {
        let root = fixtures.join(project).canonicalize().unwrap();
        let path = root.join(file);
        let original = std::fs::read_to_string(&path).unwrap();
        assert!(original.contains(valid), "{project} {valid}");
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        app.loaded = true;
        let _ = app.apply_language_packs(
            0,
            root,
            routing::load(vec![(
                packages.join(provider).join("language.json"),
                PathBuf::new(),
                true,
            )])
            .map_err(|_| Key::EditorLanguageUnavailable),
        );
        let _ = app.open_file(path.clone());
        let id = app.preview().id;
        let _ = app.finish_preview(
            id,
            Ok(Document::new(
                original.clone(),
                path.extension().unwrap().to_str().unwrap(),
            )),
        );
        edit(&mut app, &original.replacen(valid, invalid, 1));
        check(&mut app, expected, true, project).await;
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            original
        );
        check(&mut app, expected, false, project).await;
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        eprintln!("Verified {project}: unsaved {expected:?} diagnostic and recovery");
    }
}

#[test]
fn definition_history_restores_unicode_positions_and_discards_the_abandoned_branch() {
    use crate::domain::language::Position;

    let mut app = app();
    let source = app.preview().id;
    let second = PathBuf::from("project/second.css");
    let _ = app.open_file(second.clone());
    let target_tab = app.preview().id;
    let _ = app.finish_preview(target_tab, Ok(Document::new("🌱blue".into(), "css")));
    let _ = app.select_tab(source);
    edit(&mut app, "é🌱 here");
    let source_column = "é🌱".len();
    app.preview_for_request(source)
        .unwrap()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(text_editor::Cursor {
            position: text_editor::Position {
                line: 0,
                column: source_column,
            },
            selection: None,
        });
    let jump = |app: &mut App, character| {
        app.editor.definitions = vec![definition::Definition {
            excerpt: None,
            context: None,
            path: second.clone(),
            range: crate::domain::language::Range {
                start: Position { line: 0, character },
                end: Position { line: 0, character },
            },
        }];
        let _ = app.update_editor(Event::OpenDefinition(0));
    };
    jump(&mut app, 2);
    assert_eq!(app.preview().id, target_tab);
    let cursor = |app: &App| {
        app.editor_buffer()
            .unwrap()
            .content
            .cursor()
            .position
            .column
    };
    assert_eq!(cursor(&app), "🌱".len());
    let _ = app.update_editor(Event::NavigateHistory(false));
    assert_eq!(app.preview().id, source);
    assert_eq!(cursor(&app), source_column);
    let _ = app.update_editor(Event::NavigateHistory(true));
    assert_eq!(app.preview().id, target_tab);
    assert_eq!(cursor(&app), "🌱".len());
    let _ = app.update_editor(Event::NavigateHistory(false));
    jump(&mut app, 3);
    let _ = app.update_editor(Event::NavigateHistory(true));
    assert_eq!(cursor(&app), "🌱b".len());
}

#[tokio::test]
#[ignore = "requires the Vue package, Vue fixture dependencies and compatible language server"]
async fn definition_shortcut_opens_component_from_vue_template() {
    use crate::infrastructure::language_server::routing;
    use iced::keyboard::{Key as KeyboardKey, Modifiers, key};
    let var = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let root = var("IWE_LANGUAGE_PACK_FIXTURES")
        .join("vue")
        .canonicalize()
        .unwrap();
    let profile = var("IWE_LANGUAGE_PACK_SOURCES").join("packages/vue/language.json");
    let source = root.join("src/App.vue");
    let target = root.join("src/UserCard.vue");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(
        0,
        root,
        routing::load(vec![(profile, PathBuf::new(), true)])
            .map_err(|_| Key::EditorLanguageUnavailable),
    );
    for file in [&target, &source] {
        let _ = app.open_file(file.to_owned());
        let id = app.preview().id;
        let text = std::fs::read_to_string(file).unwrap();
        let _ = app.finish_preview(id, Ok(Document::new(text, "vue")));
        if file == &target {
            let buffer = app
                .preview_for_request(id)
                .unwrap()
                .editor
                .as_mut()
                .unwrap();
            buffer.content.move_to(text_editor::Cursor {
                position: text_editor::Position { line: 2, column: 3 },
                selection: None,
            });
        }
    }
    let tab = app.preview().id;
    let buffer = app
        .preview_for_request(tab)
        .unwrap()
        .editor
        .as_mut()
        .unwrap();
    let (line, value) = buffer
        .document
        .text
        .lines()
        .enumerate()
        .find(|(_, value)| value.contains("<UserCard"))
        .unwrap();
    buffer.content.move_to(text_editor::Cursor {
        position: text_editor::Position {
            line,
            column: value.find("<UserCard").unwrap() + 4,
        },
        selection: None,
    });
    let binding = crate::app::shortcuts::key_message(
        &KeyboardKey::Character("b".into()),
        key::Physical::Code(key::Code::KeyB),
        if cfg!(target_os = "macos") {
            Modifiers::LOGO
        } else {
            Modifiers::CTRL
        },
        &app.workspace.preferences.shortcuts,
    )
    .expect("default definition shortcut");
    let mut actions = iced_test::runtime::task::into_stream(app.update(binding)).unwrap();
    let mut locations = None;
    while let Some(action) = iced::futures::StreamExt::next(&mut actions).await {
        if let iced_test::runtime::Action::Output(message) = action {
            if let Message::Editor(Event::SessionResult(_, event)) = &message
                && let Event::Definitions(_, _, _, _, result) = event.as_ref()
            {
                locations = Some(result.clone());
            }
            let _ = app.update(message);
        }
    }
    let actual = app.editor_buffer().map(|buffer| &buffer.target);
    assert!(
        matches!(actual, Some(Target::Local(path)) if path == &target),
        "expected {target:?}, opened {actual:?}, language server returned {locations:?}"
    );
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position,
        text_editor::Position { line: 0, column: 0 }
    );
    assert!(app.editor.definition_target.is_none());

    // Point at the Vue template component with the caret on a different line.
    let _ = app.select_tab(tab);
    let buffer = app
        .preview_for_request(tab)
        .unwrap()
        .editor
        .as_mut()
        .unwrap();
    let first = text_editor::Position { line: 0, column: 0 };
    buffer.content.move_to(text_editor::Cursor {
        position: first,
        selection: None,
    });
    let start = buffer
        .content
        .line(line)
        .unwrap()
        .text
        .find("<UserCard")
        .unwrap()
        + 1;
    let symbol = definition::Symbol {
        line,
        bytes: start..start + "UserCard".len(),
    };
    let gesture = |app: &App, click: bool| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1140., 720.), app.view());
        let bounds = ui
            .find(iced::widget::Id::from(format!("text-editor-{tab}")))
            .unwrap()
            .bounds();
        let buffer = app.editor_buffer().unwrap();
        let point = buffer.content.with_editor(|editor| {
            let run = editor
                .buffer()
                .layout_runs()
                .find(|run| run.line_i == line)
                .unwrap();
            let glyph = run
                .glyphs
                .iter()
                .find(|glyph| glyph.start == start + 2)
                .unwrap();
            iced::Point::new(
                bounds.x + 12. + glyph.x + glyph.w / 2.,
                bounds.y + 12. + run.line_top + run.line_height / 2.,
            )
        });
        ui.point_at(point);
        ui.simulate([iced::Event::Keyboard(
            iced::keyboard::Event::ModifiersChanged(Modifiers::COMMAND),
        )]);
        if click {
            ui.simulate(iced_test::simulator::click());
        }
        ui.into_messages().collect::<Vec<_>>()
    };
    let messages = gesture(&app, false);
    assert!(messages.iter().any(|message| matches!(message, Message::Editor(Event::PointAtDefinition(_, Some(hit))) if hit == &symbol)));
    for message in messages {
        if let Some(mut actions) = iced_test::runtime::task::into_stream(app.update(message)) {
            while let Some(action) = iced::futures::StreamExt::next(&mut actions).await {
                if let iced_test::runtime::Action::Output(message) = action {
                    let _ = app.update(message);
                }
            }
        }
    }
    assert_eq!(app.definition_link(), Some(&symbol));
    assert_eq!(app.preview().id, tab);
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position,
        first
    );
    let messages = gesture(&app, true);
    assert!(messages.iter().any(|message| matches!(message, Message::Editor(Event::ClickDefinition(_, hit)) if hit == &symbol)));
    for message in messages {
        let _ = app.update(message);
    }
    assert!(matches!(&app.editor_buffer().unwrap().target, Target::Local(path) if path == &target));
    assert!(app.definition_link().is_none());
}

#[tokio::test]
async fn environment_definition_hover_requires_a_real_target() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let target = root.join(".env.example");
    let source = root.join(".env");
    std::fs::write(&target, "PORT=8080\n").unwrap();
    let text = "URL=$PORT\nURL2=$ABSENT";
    std::fs::write(&source, text).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Work".into(), vec![root]);
    app.loaded = true;
    let _ = app.open_file(source);
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new(text.into(), "env")));
    for (line, bytes, expected) in [(0, 4..9, true), (1, 5..12, false)] {
        let symbol = definition::Symbol { line, bytes };
        let task = app.update(Message::Editor(Event::PointAtDefinition(
            tab,
            Some(symbol.clone()),
        )));
        let mut actions = iced_test::runtime::task::into_stream(task).unwrap();
        while let Some(action) = iced::futures::StreamExt::next(&mut actions).await {
            if let iced_test::runtime::Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
        assert_eq!(app.definition_link(), expected.then_some(&symbol));
        assert_eq!(app.preview().id, tab);
    }
}

#[test]
fn definition_hover_discards_replies_after_leaving_editing_or_switching_tabs() {
    use definition::{Definition, Origin, Symbol};
    let mut app = app();
    let tab = app.preview().id;
    let symbol = Symbol {
        line: 0,
        bytes: 0..8,
    };
    let point = Message::Editor(Event::PointAtDefinition(tab, Some(symbol.clone())));
    let _ = app.update(point.clone());
    let initial = app.editor.definition_revision;
    let stale = |revision, app: &App| {
        Message::Editor(Event::SessionResult(
            app.editor.session_revision,
            Box::new(Event::Definitions(
                app.generation,
                tab,
                semantic_source::Snapshot::Editor(
                    app.editor_buffer().unwrap().document.text.clone(),
                ),
                Origin::Hover(revision),
                Ok(definition::Locations::definitions(vec![Definition {
                    excerpt: None,
                    context: None,
                    path: PathBuf::from("project/other.txt"),
                    range: crate::domain::language::Range {
                        start: crate::domain::language::Position {
                            line: 0,
                            character: 0,
                        },
                        end: crate::domain::language::Position {
                            line: 0,
                            character: 8,
                        },
                    },
                }])),
            )),
        ))
    };
    let reply = stale(initial, &app);
    let _ = app.update(Message::Editor(Event::PointAtDefinition(tab, None)));
    let _ = app.update(point.clone());
    let _ = app.update(reply);
    assert!(app.definition_link().is_none());
    let _ = app.update(stale(app.editor.definition_revision, &app));
    assert_eq!(app.definition_link(), Some(&symbol));
    let _ = app.update(Message::Editor(Event::Replace(tab, "different".into())));
    assert!(app.definition_link().is_none());
    let _ = app.update(point);
    let reply = stale(app.editor.definition_revision, &app);
    let _ = app.open_file(PathBuf::from("project/second.ts"));
    app.dismiss_stale_definition_hover();
    let _ = app.select_tab(tab);
    let _ = app.update(reply);
    assert!(app.definition_link().is_none());
}

#[test]
fn markdown_renders_a_typed_link_before_saving_and_returns_to_the_editor() {
    use iced::widget::Id;
    const DRAFT: &str = "[Unsaved link](https://example.org/draft)";

    let mut app = app();
    let _ = app.open_file(PathBuf::from("project/notes.md"));
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::new(String::new(), "md")));
    let editor = Id::from(format!("text-editor-{id}"));
    let formatted = Id::new("markdown-preview-pane");

    let mut ui = screen(&app);
    let source = ui.find(editor.clone()).unwrap().bounds();
    assert!(ui.find(formatted.clone()).is_err());
    ui.click(Id::new("markdown-split")).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }

    let mut ui = screen(&app);
    let left = ui.click(editor.clone()).unwrap().bounds();
    let right = ui
        .find(formatted.clone())
        .unwrap()
        .visible_bounds()
        .unwrap();
    let header = ui.find(Id::new("file-tabs-header")).unwrap().bounds();
    assert!(left.x + left.width <= right.x);
    assert!((2. * right.width - header.width).abs() <= 2.);
    ui.typewrite(DRAFT);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.document.text.as_str(), DRAFT);
    assert!(buffer.document.saved.is_empty());
    let cursor = buffer.content.cursor();

    for (next, read_only) in [("markdown-preview", false), ("markdown-source", true)] {
        let mut ui = screen(&app);
        let pane = ui
            .find(formatted.clone())
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert_eq!(ui.find(editor.clone()).is_err(), read_only);
        if read_only {
            assert!((pane.width - header.width).abs() <= 1.);
        }
        let document = ui
            .find(Id::new("markdown-document"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        // The draft contains one link at the start of the document.
        ui.point_at((document.x + 12., document.center_y()));
        ui.simulate(iced_test::simulator::click());
        if read_only {
            ui.typewrite("x");
        }
        ui.click(Id::new(next)).unwrap();
        let mut opened = None;
        for message in ui.into_messages() {
            match message {
                Message::OpenUrl(url) => opened = Some(url),
                action => {
                    let _ = app.update(action);
                }
            }
        }
        assert_eq!(opened.as_deref(), Some("https://example.org/draft"));
    }

    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.content.cursor(), cursor);
    assert_eq!(buffer.document.text.as_str(), DRAFT);
    let mut ui = screen(&app);
    assert!(ui.find(formatted).is_err());
    assert_eq!(ui.click(editor).unwrap().bounds(), source);
    ui.typewrite("!");
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    let buffer = app.editor_buffer().unwrap();
    assert!(buffer.document.text.contains('!'));
    assert!(buffer.document.saved.is_empty());
}

#[test]
fn installed_language_setup_errors_link_to_settings_in_each_locale() {
    use crate::infrastructure::language_server::routing::{Installed, SetupIssue};
    let profile = crate::domain::language::pack::parse(br#"{"schema":1,"id":"vue","version":"1.0.0","routes":[{"languages":{"vue":"vue"},"server":{"program":"vue-language-server"}}]}"#).unwrap();
    for language in [Language::English, Language::Russian, Language::Spanish] {
        for (issue, status, action, query) in [
            (
                SetupIssue::Program("vue-language-server".into()),
                Key::PackProgramMissing,
                Key::EditorConfigureServer,
                "vue-language-server",
            ),
            (
                SetupIssue::Dependency("vue".into()),
                Key::PackDependencyMissing,
                Key::EditorReviewSetup,
                "",
            ),
        ] {
            let mut app = app();
            app.i18n = Rc::new(I18n::new(language));
            app.language_server_settings.query = "old filter".into();
            app.language_server_settings.custom_only = true;
            app.editor.packs = Arc::new(vec![Installed {
                profile: profile.clone(),
                enabled: true,
                executable: PathBuf::new(),
            }]);
            let _ = app.open_file("project/App.vue".into());
            let tab = app.preview().id;
            let _ = app.finish_preview(tab, Ok(Document::new("<template/>".into(), "vue")));
            app.editor.diagnostics = Some(diagnostics::Report {
                navigation: Default::default(),
                hints: None,
                tokens: None,
                generation: app.generation,
                tab,
                text: app.editor_buffer().unwrap().document.text.clone(),
                diagnostics: Vec::new(),
                failed: true,
                issue: Some(issue),
            });
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            assert!(ui.find(app.i18n.text(status)).is_ok());
            if let Some(output) = crate::infrastructure::paths::render_dir() {
                ui.snapshot(&app.theme())
                    .unwrap()
                    .matches_image(
                        PathBuf::from(output)
                            .join(format!("editor-setup-{}-{action:?}", language.code())),
                    )
                    .unwrap();
            }
            ui.click(app.i18n.text(action)).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.settings_tab, crate::app::SettingsTab::LanguageServers);
            assert_eq!(app.language_server_settings.query, query);
            assert!(!app.language_server_settings.custom_only);
        }
    }
}

#[test]
fn dismissed_file_suggestions_stay_hidden_until_the_tab_is_reopened() {
    use crate::domain::store::Catalog;
    use crate::infrastructure::language_server::routing::SetupIssue;
    use iced::widget::Id;
    let mut app = app();
    let package = serde_json::json!({
        "id":"vue", "kind":"language", "name":{"en":"Vue"}, "description":{"en":"Vue templates"},
        "author":"Example", "version":"1.0.0", "minAppVersion":"1.0.0", "platforms":["all"],
        "dependencies":{}, "source":"https://github.com/example/tools", "license":"MIT",
        "url":"https://github.com/example/tools/releases/download/v1/vue.qiwe-language","sha256":"0".repeat(64)
    });
    app.store.catalog = Catalog::parse(
        &serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":[package]})).unwrap(),
    );
    let _ = app.open_file("project/App.vue".into());
    let original = app.preview().id;
    let _ = app.finish_preview(original, Ok(Document::new("<template/>".into(), "vue")));
    app.editor.recommended = vec!["vue".into()];
    app.editor.diagnostics = Some(diagnostics::Report {
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab: original,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: Vec::new(),
        failed: true,
        issue: Some(SetupIssue::Dependency("vue".into())),
    });
    let mut ui = screen(&app);
    ui.click(Id::new("editor-dismiss-language-suggestion"))
        .unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }

    // A later recommendation result must not undo this tab's dismissal.
    app.editor.recommended = vec!["vue".into()];
    let mut ui = screen(&app);
    assert!(ui.find(Id::new("editor-view-package")).is_err());
    assert!(ui.find(Id::new("editor-language-setup-action")).is_ok());
    drop(ui);

    let _ = app.open_file("project/Other.vue".into());
    app.editor.recommended = vec!["vue".into()];
    assert!(screen(&app).find(Id::new("editor-view-package")).is_ok());
    let _ = app.select_tab(original);
    app.editor.recommended = vec!["vue".into()];
    assert!(screen(&app).find(Id::new("editor-view-package")).is_err());
    let _ = app.update(Message::CloseTab(original));
    let _ = app.update(Message::ReopenClosedTab);
    assert_ne!(app.preview().id, original);
    app.editor.recommended = vec!["vue".into()];
    let _ = app.update(Message::Editor(Event::DismissLanguageRecommendation(
        original,
    )));
    assert!(screen(&app).find(Id::new("editor-view-package")).is_ok());
    let reopened = app.preview().id;
    let mut ui = screen(&app);
    ui.click(Id::from(format!("text-editor-{reopened}")))
        .unwrap();
    ui.tap_key(iced::keyboard::Key::Named(
        iced::keyboard::key::Named::Escape,
    ));
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(messages.iter().any(|event|
        matches!(event, Message::Editor(Event::DismissLanguageRecommendation(id)) if *id == reopened)
    ));
    for message in messages {
        let _ = app.update(message);
    }
    assert!(screen(&app).find(Id::new("editor-view-package")).is_err());
}

#[test]
fn project_dependency_action_opens_the_nearest_known_manifest() {
    use crate::domain::workspace::FileEntry;
    use crate::infrastructure::language_server::routing::SetupIssue;
    let mut app = app();
    let _ = app.open_file("project/site/src/App.vue".into());
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new("<template/>".into(), "vue")));
    app.editor.diagnostics = Some(diagnostics::Report {
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: Vec::new(),
        failed: true,
        issue: Some(SetupIssue::Dependency("vue".into())),
    });
    for directory in ["project", "project/site"] {
        app.tree.insert(
            directory.into(),
            vec![FileEntry {
                path: PathBuf::from(directory).join("package.json"),
                name: "package.json".into(),
                directory: false,
            }],
        );
    }
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (650., 400.), app.view());
    assert!(ui.find(app.i18n.text(Key::EditorOpenManifest)).is_err());
    drop(ui);
    app.tree.insert("project/site/src".into(), Vec::new());
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (650., 400.), app.view());
    ui.click(app.i18n.text(Key::EditorOpenManifest)).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(
        app.preview().path.as_deref(),
        Some(std::path::Path::new("project/site/package.json"))
    );
}

#[test]
fn language_package_actions_clear_stale_filters_and_open_the_matching_destination() {
    use crate::domain::store::Kind;
    let mut app = app();
    for (event, expected) in [
        (Event::OpenSuggested("vue".into()), Some("vue")),
        (Event::OpenLanguageStore, None),
    ] {
        app.store.installed_only = true;
        app.store.confirm_remove = true;
        app.store.query = "old filter".into();
        app.store.expanded = Some("other".into());
        let _ = app.update(Message::Editor(event));
        assert_eq!(app.settings_tab, crate::app::SettingsTab::Store);
        assert_eq!(app.store.category, Some(Kind::Language));
        assert!(!app.store.installed_only);
        assert!(!app.store.confirm_remove);
        assert_eq!(app.store.expanded.as_deref(), expected);
        assert_eq!(app.store.query, expected.unwrap_or_default());
    }
}

#[tokio::test]
async fn diagnostics_stop_when_the_last_local_language_document_closes() {
    let mut app = app();
    assert_eq!(app.diagnostics_subscription().units(), 0);
    let path = PathBuf::from("project/source.rs");
    let _ = app.open_file(path.clone());
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new("fn main() {}".into(), "rs")));
    assert_eq!(app.diagnostics_subscription().units(), 1);
    app.editor
        .languages
        .lock()
        .await
        .maintain(
            std::path::Path::new("project"),
            vec![(path, Arc::new("fn main() {}".into()))],
        )
        .await;
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.diagnostics_subscription().units(), 1);

    let cleanup = app.update_editor(Event::RefreshDiagnostics);
    let mut actions = iced_test::runtime::task::into_stream(cleanup).unwrap();
    while let Some(action) = iced::futures::StreamExt::next(&mut actions).await {
        if let iced_test::runtime::Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
    assert_eq!(app.diagnostics_subscription().units(), 0);
    assert!(!app.editor.diagnostics_busy);
}

#[test]
fn diagnostic_responses_release_busy_state_while_editor_actions_are_blocked() {
    for settings in [false, true] {
        let mut app = app();
        if settings {
            app.navigation = crate::app::Navigation::Settings;
        } else {
            app.files.operations.busy = true;
        }
        app.editor.diagnostics_busy = true;
        let report = diagnostics::Report {
            navigation: Default::default(),
            hints: None,
            tokens: None,
            generation: app.generation,
            tab: app.preview().id,
            text: app.editor_buffer().unwrap().document.text.clone(),
            diagnostics: Vec::new(),
            failed: false,
            issue: None,
        };
        let _ = app.update_editor(Event::Diagnostics(report.clone()));
        assert!(!app.editor.diagnostics_busy);
        assert!(app.editor.diagnostics.is_some());

        app.editor.diagnostics = None;
        app.editor.diagnostics_busy = true;
        let _ = app.update_editor(Event::Diagnostics(diagnostics::Report {
            navigation: Default::default(),
            hints: None,
            tokens: None,
            generation: report.generation.wrapping_add(1),
            ..report
        }));
        assert!(!app.editor.diagnostics_busy);
        assert!(app.editor.diagnostics.is_none());

        app.editor.diagnostics_busy = true;
        let _ = app.update_editor(Event::LanguagesMaintained);
        assert!(!app.editor.diagnostics_busy);
    }
}

#[test]
fn problems_panel_distinguishes_pending_clean_and_failed_reports_for_the_current_file() {
    use crate::domain::workspace::FilePanel;
    let mut app = app();
    app.workspace.preferences.interface_animations = false;
    let _ = app.update(Message::SelectFilePanel(FilePanel::Problems));
    assert!(
        screen(&app)
            .find(app.i18n.text(Key::ProblemsSelectFile).as_str())
            .is_ok()
    );
    let _ = app.open_file(PathBuf::from("project/badge.rs"));
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new("fn main() {}\n".into(), "rs")));
    assert!(
        screen(&app)
            .find(app.i18n.text(Key::Loading).as_str())
            .is_ok()
    );
    let mut report = diagnostics::Report {
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: Vec::new(),
        failed: false,
        issue: None,
    };
    let _ = app.update_editor(Event::Diagnostics(report.clone()));
    assert!(
        screen(&app)
            .find(app.i18n.text(Key::ProblemsEmpty).as_str())
            .is_ok()
    );
    report.failed = true;
    let _ = app.update_editor(Event::Diagnostics(report));
    assert!(
        screen(&app)
            .find(app.i18n.text(Key::ProblemsUnavailable).as_str())
            .is_ok()
    );
    edit(&mut app, "pub fn main() {}");
    assert!(
        screen(&app)
            .find(app.i18n.text(Key::ProblemsUnavailable).as_str())
            .is_err()
    );
}

#[test]
fn language_overlays_preserve_editor_widget_state() {
    use crate::domain::language::{Diagnostic, Position, Range};
    use iced::advanced::widget::{Tree, tree};
    fn first_stateful_leaf(tree: &mut Tree) -> &mut Tree {
        if tree.children.is_empty() && tree.tag != tree::Tag::stateless() {
            return tree;
        }
        first_stateful_leaf(tree.children.first_mut().unwrap())
    }
    let mut app = app();
    app.workspace.preferences.line_numbers = false;
    let mut tree = {
        let view = crate::ui::editor::view(&app, app.editor_buffer().unwrap());
        Tree::new(&view)
    };
    let leaf = first_stateful_leaf(&mut tree);
    let tag = leaf.tag;
    // Detect replacement of the allocation that owns focus and drag selection.
    leaf.state = tree::State::new(927_u64);
    app.editor.suggestions = Some(completion::Suggestions {
        resolver: None,
        opened: std::time::Instant::now(),
        revision: 0,
        tab: app.preview().id,
        snapshot: app.editor_buffer().unwrap().document.text.clone(),
        cursor: text_editor::Position { line: 0, column: 0 },
        items: vec![serde_json::json!({"label": "original"})],
        selected: 0,
    });
    for visible in [true, false] {
        if !visible {
            app.editor.suggestions = None;
        }
        app.editor.diagnostics = visible.then(|| diagnostics::Report {
            navigation: Default::default(),
            hints: None,
            tokens: None,
            generation: app.generation,
            tab: app.preview().id,
            text: app.editor_buffer().unwrap().document.text.clone(),
            diagnostics: vec![Diagnostic {
                source: None,
                code: None,
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 1,
                    },
                },
                severity: Some(1),
                message: "Test diagnostic".into(),
            }],
            failed: false,
            issue: None,
        });
        let view = crate::ui::editor::view(&app, app.editor_buffer().unwrap());
        tree.diff(&view);
        let leaf = first_stateful_leaf(&mut tree);
        assert_eq!(leaf.tag, tag);
        assert_eq!(*leaf.state.downcast_ref::<u64>(), 927);
    }
}

#[test]
fn enter_and_tab_accept_the_selected_completion_without_editing_the_buffer() {
    use iced::{
        Event as Input,
        keyboard::{self, Key as KeyboardKey, Modifiers, key},
    };
    let mut app = app();
    let id = app.preview().id;
    app.editor.suggestions = Some(completion::Suggestions {
        resolver: None,
        opened: std::time::Instant::now(),
        revision: 0,
        tab: id,
        snapshot: app.editor_buffer().unwrap().document.text.clone(),
        cursor: text_editor::Position { line: 0, column: 0 },
        items: vec![
            serde_json::json!({"label":"first"}),
            serde_json::json!({"label":"second"}),
        ],
        selected: 1,
    });
    for (named, code) in [
        (key::Named::Tab, key::Code::Tab),
        (key::Named::Enter, key::Code::Enter),
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::from(format!("text-editor-{id}")))
            .unwrap();
        ui.simulate([Input::Keyboard(keyboard::Event::KeyPressed {
            key: KeyboardKey::Named(named),
            modified_key: KeyboardKey::Named(named),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            repeat: false,
            text: None,
        })]);
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, Message::Editor(Event::AcceptCompletion(1))))
        );
        assert!(!messages.iter().any(
        |message| matches!(message, Message::Editor(Event::Action(_, action)) if action.is_edit())
    ));
    }
}

#[test]
fn duplicating_a_line_preserves_endings_and_undoes_in_one_step() {
    for (before, after, line) in [
        ("first\nlast", "first\nfirst\nlast", 0),
        ("first\r\nlast", "first\r\nfirst\r\nlast", 0),
        ("first\r\nlast", "first\r\nlast\r\nlast", 1),
        ("слово", "слово\nслово", 0),
        ("", "\n", 0),
    ] {
        let mut app = app();
        edit(&mut app, before);
        let id = app.preview().id;
        app.preview_for_request(id)
            .unwrap()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(text_editor::Cursor {
                position: text_editor::Position { line, column: 0 },
                selection: None,
            });
        let _ = app.update_editor(Event::DuplicateLine);
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), after);
        assert_eq!(
            app.editor_buffer().unwrap().content.cursor().position.line,
            line + 1
        );
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), before);
    }
}

#[test]
fn formatting_rejects_changed_text_and_undoes_in_one_step() {
    let mut app = app();
    edit(&mut app, "a");
    let id = app.preview().id;
    let report = formatting::Report {
        fixes: false,
        generation: app.generation,
        tab: id,
        snapshot: Arc::new("a".into()),
        edits: Ok(vec![crate::domain::language::TextEdit {
            range: crate::domain::language::Range {
                start: crate::domain::language::Position {
                    line: 0,
                    character: 0,
                },
                end: crate::domain::language::Position {
                    line: 0,
                    character: 1,
                },
            },
            new_text: "formatted".into(),
        }]),
    };
    edit(&mut app, "changed");
    let _ = app.update_editor(Event::DocumentEdits(report.clone()));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "changed"
    );
    edit(&mut app, "a");
    let _ = app.update_editor(Event::DocumentEdits(report));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "formatted"
    );
    let _ = app.update_editor(Event::Undo(id, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), "a");
}

#[test]
fn modified_backspace_deletes_words_and_line_prefixes() {
    use iced::{
        Event as Input,
        keyboard::{self, Key as KeyboardKey, Modifiers, key},
    };
    let mut cases = vec![
        (Modifiers::empty(), "alpha bet"),
        (
            if cfg!(target_os = "macos") {
                Modifiers::ALT
            } else {
                Modifiers::CTRL
            },
            "alpha ",
        ),
    ];
    if cfg!(target_os = "macos") {
        cases.push((Modifiers::COMMAND, ""));
    }
    for (modifiers, expected) in cases {
        let mut app = app();
        edit(&mut app, "alpha beta");
        let id = app.preview().id;
        let messages = {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            ui.click(iced::widget::Id::from(format!("text-editor-{id}")))
                .unwrap();
            ui.simulate([Input::Keyboard(keyboard::Event::KeyPressed {
                key: KeyboardKey::Named(key::Named::Backspace),
                modified_key: KeyboardKey::Named(key::Named::Backspace),
                physical_key: key::Physical::Code(key::Code::Backspace),
                location: keyboard::Location::Standard,
                modifiers,
                repeat: false,
                text: None,
            })]);
            ui.into_messages().collect::<Vec<_>>()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            expected,
            "{modifiers:?}"
        );
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            "alpha beta"
        );
    }
}

#[test]
fn word_selection_uses_arrow_keys_even_with_an_empty_text_payload() {
    use iced::{
        Event as Input,
        keyboard::{self, Key as KeyboardKey, Modifiers, key},
    };
    let mut app = app();
    edit(&mut app, "alpha beta");
    let id = app.preview().id;
    let messages = {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::from(format!("text-editor-{id}")))
            .unwrap();
        ui.simulate([Input::Keyboard(keyboard::Event::KeyPressed {
            key: KeyboardKey::Named(key::Named::ArrowLeft),
            modified_key: KeyboardKey::Named(key::Named::ArrowLeft),
            physical_key: key::Physical::Code(key::Code::ArrowLeft),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::SHIFT
                | if cfg!(target_os = "macos") {
                    Modifiers::ALT
                } else {
                    Modifiers::CTRL
                },
            repeat: false,
            text: Some("".into()),
        })]);
        ui.into_messages().collect::<Vec<_>>()
    };
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(
        app.editor_buffer().unwrap().content.selection().as_deref(),
        Some("beta")
    );
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "alpha beta"
    );
}

#[test]
fn completion_popup_fits_and_insertion_is_one_undo_step() {
    let mut app = app();
    edit(&mut app, "person.gr");
    let id = app.preview().id;
    let buffer = app
        .preview_for_request(id)
        .unwrap()
        .editor
        .as_mut()
        .unwrap();
    buffer.content.move_to(text_editor::Cursor {
        position: text_editor::Position { line: 0, column: 9 },
        selection: None,
    });
    app.editor.suggestions = Some(completion::Suggestions {
        resolver: None,
        opened: std::time::Instant::now() - crate::ui::theme::COMPLETION_APPEAR,
        revision: app.editor.completion_revision,
        tab: id,
        snapshot: Arc::new("person.gr".into()),
        cursor: text_editor::Position { line: 0, column: 9 },
        items: vec![
            serde_json::json!({"label": "greet", "kind": 2, "detail": "() -> str"}),
            serde_json::json!({"label": "group", "kind": 5, "detail": "str"}),
        ],
        selected: 0,
    });
    for appearance in [
        crate::domain::workspace::Appearance::Dark,
        crate::domain::workspace::Appearance::Light,
    ] {
        app.workspace.preferences.appearance = appearance;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let bounds = ui
            .find(iced::widget::Id::from("editor-completion-popup"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(bounds.x >= 0. && bounds.x + bounds.width <= 1080.);
        assert!(bounds.y >= 0. && bounds.y + bounds.height <= 720.);
        if let Some(output) = crate::infrastructure::paths::render_dir() {
            ui.snapshot(&app.theme())
                .unwrap()
                .matches_image(
                    std::path::PathBuf::from(output).join(format!("completion-{appearance:?}")),
                )
                .unwrap();
        }
    }
    let _ = app.update_editor(Event::AcceptCompletion(0));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "person.greet"
    );
    assert_eq!(
        app.editor_buffer()
            .unwrap()
            .content
            .cursor()
            .position
            .column,
        12
    );
    let _ = app.update_editor(Event::Undo(id, false));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "person.gr"
    );
}

#[test]
fn code_editor_scales_wheel_and_trackpad_movement() {
    use iced::{Event as IcedEvent, mouse, widget::Id};

    let app = app();
    let id = app.preview().id;
    for delta in [
        mouse::ScrollDelta::Lines { x: 0., y: -1. },
        mouse::ScrollDelta::Pixels { x: 0., y: -16. },
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::from(format!("text-editor-{id}")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(bounds.center());
        ui.simulate([IcedEvent::Mouse(mouse::Event::WheelScrolled { delta })]);
        assert!(ui.into_messages().any(|message| matches!(
            message,
            Message::Editor(Event::Action(target, text_editor::Action::Scroll { lines: 3 }))
                if target == id
        )));
    }
}

#[test]
fn local_edit_does_not_change_disk_snapshot_and_refresh_cannot_replace_draft() {
    let mut app = app();
    edit(&mut app, "draft\r\n");
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "original\r\n"
    );
    assert!(app.editor_buffer().unwrap().document.dirty());
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("external".into())));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "draft\r\n");
    let _ = app.update_editor(Event::Undo(id, false));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "original\r\n");
}

#[test]
fn failed_saves_require_a_decision_before_close_and_project_switch() {
    let mut app = app();
    edit(&mut app, "draft");
    let id = app.preview().id;
    let _ = app.save_editor(id);
    let token = app.editor_buffer().unwrap().token;
    let _ = app.update_editor(Event::Saved(token, Err(Key::EditorConflict)));
    let _ = app.update(Message::CloseTab(id));
    assert!(app.editor.pending.is_some());
    assert_eq!(app.preview().id, id);
    let _ = app.update_editor(Event::Cancel);
    let _ = app.update(Message::SelectProject(0, 1));
    assert_eq!(app.workspace.selected_project, Some(0));
    assert!(app.editor.pending.is_some());
    let _ = app.update_editor(Event::Cancel);
    let _ = app.update(Message::CloseTab(id));
    let _ = app.update_editor(Event::Discard);
    assert!(app.editor.pending.is_none());
    assert_ne!(app.preview().id, id);
}

#[test]
fn save_completion_keeps_changes_typed_during_save_and_failures_keep_drafts() {
    let mut app = app();
    edit(&mut app, "submitted");
    let id = app.preview().id;
    let _ = app.save_editor(id);
    let token = app.editor_buffer().unwrap().token;
    edit(&mut app, "newer");
    let _ = app.update_editor(Event::Saved(token, Ok(())));
    assert_eq!(
        app.editor_buffer().unwrap().document.saved.as_str(),
        "submitted"
    );
    assert_eq!(app.editor_buffer().unwrap().content.text(), "newer");
    assert!(app.editor_buffer().unwrap().document.dirty());
    let _ = app.save_editor(id);
    let token = app.editor_buffer().unwrap().token;
    let _ = app.update_editor(Event::Saved(token, Err(Key::EditorConflict)));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "newer");
    assert_eq!(
        app.editor_buffer().unwrap().error,
        Some(Key::EditorConflict)
    );
}

#[test]
fn reopening_remote_file_preserves_its_draft_and_original_profile() {
    let mut app = app();
    let _ = app.open_remote_preview(
        "/srv/file.txt".into(),
        "/srv/file.txt".into(),
        ("stage".into(), "Stage".into()),
        Arc::new("server".into()),
        None,
    );
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("server".into())));
    edit(&mut app, "remote draft");
    let _ = app.open_remote_preview(
        "/srv/file.txt".into(),
        "/srv/file.txt".into(),
        ("stage".into(), "Stage".into()),
        Arc::new("external".into()),
        None,
    );
    assert_eq!(app.preview().id, id);
    assert_eq!(app.editor_buffer().unwrap().content.text(), "remote draft");
    assert!(
        matches!(&app.editor_buffer().unwrap().target, Target::Remote { profile, .. } if profile == "stage")
    );
}

#[test]
fn editor_keyboard_input_and_save_work_with_russian_physical_keys() {
    use iced::{
        Event as IcedEvent,
        keyboard::{self, Key as KeyboardKey, Modifiers, key},
        widget::Id,
    };
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let id = app.preview().id;
        let messages = {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            ui.click(Id::from(format!("text-editor-{id}"))).unwrap();
            ui.typewrite("x");
            ui.simulate([IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: KeyboardKey::Character("ы".into()),
                modified_key: KeyboardKey::Character("ы".into()),
                physical_key: key::Physical::Code(key::Code::KeyS),
                location: keyboard::Location::Standard,
                modifiers: Modifiers::COMMAND,
                repeat: false,
                text: None,
            })]);
            ui.into_messages().collect::<Vec<_>>()
        };
        assert!(messages.iter().any(|message| matches!(message, Message::Editor(Event::Action(_, action)) if action.is_edit())));
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, Message::Editor(Event::Save)))
        );
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.editor_buffer().unwrap().document.dirty());
        let token = app.editor_buffer().unwrap().token;
        let _ = app.update_editor(Event::Saved(token, Err(Key::EditorSaveFailed)));
        if let Some(output) = crate::infrastructure::paths::render_dir() {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(PathBuf::from(output).join(format!("editor-buffer-{language:?}")))
                .unwrap();
        }
        let _ = app.update(Message::CloseActiveTab);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(
            ui.find(app.i18n.text(Key::EditorUnsavedTitle))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        ui.click(app.i18n.text(Key::Cancel)).unwrap();
        if let Some(output) = crate::infrastructure::paths::render_dir() {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(PathBuf::from(output).join(format!("editor-{language:?}")))
                .unwrap();
        }
        assert!(
            ui.into_messages()
                .any(|message| matches!(message, Message::Editor(Event::Cancel)))
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn command_chords_do_not_type_in_fields_or_the_code_editor() {
    use iced::{
        Event as IcedEvent,
        keyboard::{self, Key, Modifiers, key},
        widget::{Id, text_input},
    };

    let press = |key: Key, code, text: &str, repeat| {
        IcedEvent::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::COMMAND,
            repeat,
            text: Some(text.into()),
        })
    };
    let chords = [
        press(Key::Character("f".into()), key::Code::KeyF, "f", false),
        press(Key::Character("f".into()), key::Code::KeyF, "f", true),
        press(Key::Character("ж".into()), key::Code::Semicolon, "ж", false),
    ];

    let field = text_input("", "seed").id("field").on_input(|value| value);
    let mut input: iced_test::Simulator<String> = iced_test::Simulator::new(field);
    input.click(Id::from("field")).unwrap();
    // Command is already held when the field receives focus.
    input.simulate(chords.clone());
    input.simulate([press(
        Key::Character("a".into()),
        key::Code::KeyA,
        "a",
        false,
    )]);
    input.typewrite("x");
    assert_eq!(input.into_messages().collect::<Vec<_>>(), ["x"]);

    let app = app();
    let mut editor =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    editor
        .click(Id::from(format!("text-editor-{}", app.preview().id)))
        .unwrap();
    editor.simulate(chords);
    editor.simulate([
        press(Key::Named(key::Named::Tab), key::Code::Tab, "\t", true),
        press(Key::Named(key::Named::Enter), key::Code::Enter, "\r", true),
    ]);
    editor.typewrite("x");
    let edits: Vec<_> = editor
        .into_messages()
        .filter_map(|message| match message {
            Message::Editor(Event::Action(_, text_editor::Action::Edit(edit))) => Some(edit),
            _ => None,
        })
        .collect();
    assert!(matches!(edits.as_slice(), [text_editor::Edit::Insert('x')]));
}

#[test]
fn native_close_preserves_dirty_buffers_and_settings_do_not_save_them() {
    let mut app = app();
    edit(&mut app, "draft");
    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    let _ = app.update_window(super::super::windows::Event::Close(window));
    assert!(app.editor.pending.is_some());
    assert!(app.editor_buffer().unwrap().saving);
    let token = app.editor_buffer().unwrap().token;
    let _ = app.update_editor(Event::Saved(token, Err(Key::EditorSaveFailed)));
    let _ = app.update_editor(Event::Cancel);
    app.navigation = super::super::Navigation::Settings;
    let _ = app.update(Message::Editor(Event::Save));
    assert!(!app.editor_buffer().unwrap().saving);
    assert_eq!(app.editor_buffer().unwrap().content.text(), "draft");
}

#[tokio::test]
async fn save_and_close_writes_the_selected_file_without_saving_other_drafts() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let root = tempfile::tempdir().unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Test".into(), vec![root.path().into()]);
    app.loaded = true;
    let mut ids = Vec::new();
    for name in ["one.txt", "two.txt"] {
        let path = root.path().join(name);
        std::fs::write(&path, "original").unwrap();
        let _ = app.open_file(path);
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::plain("original".into())));
        edit(&mut app, name);
        ids.push(id);
    }
    let mut actions = task::into_stream(app.update(Message::CloseTab(ids[0]))).unwrap();
    while let Some(action) = actions.next().await {
        if let Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
    assert_eq!(
        std::fs::read_to_string(root.path().join("one.txt")).unwrap(),
        "one.txt"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("two.txt")).unwrap(),
        "original"
    );
    assert!(!app.tabs.files.iter().any(|tab| tab.id == ids[0]));
    assert!(app.editor.pending.is_none());
    assert_eq!(app.editor_buffer().unwrap().content.text(), "two.txt");
    assert!(app.editor_buffer().unwrap().document.dirty());
}

#[test]
fn autosave_ignores_old_timers_and_resumes_newer_edits_after_completion() {
    let mut app = app();
    let id = app.preview().id;
    edit(&mut app, "first");
    let old = app.editor_buffer().unwrap().autosave;
    edit(&mut app, "second");
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, old));
    assert!(!app.editor_buffer().unwrap().saving);
    let _ = app.update_editor(Event::Autosave(id, revision));
    let token = app.editor_buffer().unwrap().token;
    assert_eq!(app.editor_buffer().unwrap().snapshot.as_str(), "second");
    edit(&mut app, "third");
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, revision));
    assert_eq!(app.editor_buffer().unwrap().token, token);
    let _ = app.update_editor(Event::Saved(token, Ok(())));
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, revision));
    assert_eq!(app.editor_buffer().unwrap().snapshot.as_str(), "third");
    assert_eq!(
        app.editor_buffer().unwrap().document.saved.as_str(),
        "second"
    );
}

#[test]
fn autosave_errors_stop_retries_even_after_more_typing() {
    let mut app = app();
    let id = app.preview().id;
    edit(&mut app, "draft");
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, revision));
    let token = app.editor_buffer().unwrap().token;
    let _ = app.update_editor(Event::Saved(token, Err(Key::EditorConflict)));
    edit(&mut app, "retained");
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, revision));
    assert!(!app.editor_buffer().unwrap().saving);
    assert_eq!(app.editor_buffer().unwrap().content.text(), "retained");
    assert_eq!(
        app.notifications.items.back().unwrap().message,
        Key::EditorConflict
    );
    let _ = app.update_editor(Event::Save);
    assert!(app.editor_buffer().unwrap().saving);
    assert!(app.editor_buffer().unwrap().error.is_none());
}

#[tokio::test]
async fn autosave_writes_inactive_file_after_delay_and_undo_cancels_changes() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("file.txt");
    std::fs::write(&path, "original").unwrap();
    let mut app = app();
    let _ = app.open_file(path.clone());
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("original".into())));
    edit(&mut app, "saved automatically");
    let timer = app.schedule_autosave(id);
    let _ = app.open_file(root.path().join("other.txt"));
    app.navigation = super::super::Navigation::Settings;
    let mut timer = task::into_stream(timer).unwrap();
    let Action::Output(message) = timer.next().await.unwrap() else {
        panic!("Expected autosave");
    };
    let mut save = task::into_stream(app.update(message)).unwrap();
    let Action::Output(message) = save.next().await.unwrap() else {
        panic!("Expected save result");
    };
    let _ = app.update(message);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "saved automatically"
    );
    assert!(
        !app.tabs
            .files
            .iter()
            .find(|tab| tab.id == id)
            .unwrap()
            .editor
            .as_ref()
            .unwrap()
            .protected()
    );
    app.navigation = super::super::Navigation::Files;
    let _ = app.select_tab(id);
    edit(&mut app, "discard by undo");
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Undo(id, false));
    let _ = app.update_editor(Event::Autosave(id, revision));
    assert!(!app.editor_buffer().unwrap().protected());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "saved automatically"
    );
}

#[test]
fn remote_autosave_waits_for_transfer_without_reporting_a_save_failure() {
    let mut app = app();
    let _ = app.open_remote_preview(
        "/test.txt".into(),
        "/test.txt".into(),
        ("stage".into(), "Stage".into()),
        Arc::new("server".into()),
        None,
    );
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("server".into())));
    edit(&mut app, "draft");
    app.modules.deployment.busy = true;
    let revision = app.editor_buffer().unwrap().autosave;
    let _ = app.update_editor(Event::Autosave(id, revision));
    assert!(!app.editor_buffer().unwrap().saving);
    assert!(app.editor_buffer().unwrap().error.is_none());
    assert_eq!(app.editor_buffer().unwrap().content.text(), "draft");
    app.modules.deployment.busy = false;
    let _ = app.update_editor(Event::Autosave(id, revision));
    // The absent test profile fails validation, proving that the deferred save was attempted.
    assert!(app.editor_buffer().unwrap().error.is_some());
}

#[test]
fn undo_and_redo_keep_visible_code_when_the_caret_is_offscreen() {
    let mut app = app();
    let id = app.preview().id;
    let original = "source line\n".repeat(200);
    let _ = app.finish_preview(id, Ok(Document::plain(original.clone())));
    let _ = app.update_editor(Event::Action(
        id,
        text_editor::Action::Edit(text_editor::Edit::Insert('X')),
    ));
    let top_line = |app: &App| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.find(iced::widget::Id::from(format!("text-editor-{id}")))
            .unwrap();
        app.editor_buffer()
            .unwrap()
            .content
            .with_editor(|editor| editor.buffer().scroll().line)
    };
    assert_eq!(top_line(&app), 0);
    let _ = app.update_editor(Event::Action(id, text_editor::Action::Scroll { lines: 80 }));
    assert_eq!(top_line(&app), 80);

    for (redo, expected) in [
        (false, original.clone()),
        (false, original.clone()),
        (true, format!("X{original}")),
    ] {
        let _ = app.update_editor(Event::Undo(id, redo));
        let buffer = app.editor_buffer().unwrap();
        assert_eq!(buffer.content.text(), expected);
        assert_eq!(buffer.content.cursor().position.line, 0);
        assert_eq!(top_line(&app), 80);
    }
}

#[test]
fn editor_line_numbers_follow_scroll_and_settings_without_a_save_toolbar() {
    use iced::{Theme, widget::Id};
    let mut app = app();
    let id = app.preview().id;
    let text = (1..=200)
        .map(|line| format!("line {line}\n"))
        .collect::<String>();
    let _ = app.finish_preview(id, Ok(Document::plain(text)));
    app.workspace.preferences.line_numbers = true;
    for scrolled in [false, true] {
        if scrolled {
            let _ = app.update_editor(Event::Action(id, text_editor::Action::Scroll { lines: 40 }));
        }
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(
            ui.find(Id::new("editor-line-numbers"))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        assert!(ui.find(app.i18n.text(Key::EditorSave)).is_err());
        let snapshot = ui.snapshot(&Theme::Dark).unwrap();
        if let Some(output) = crate::infrastructure::paths::render_dir() {
            snapshot
                .matches_image(PathBuf::from(output).join(format!("autosave-lines-{scrolled}")))
                .unwrap();
        }
        drop(ui);
        app.editor_buffer().unwrap().content.with_editor(|editor| {
            let lines = editor.buffer().layout_runs().collect::<Vec<_>>();
            assert!(!lines.is_empty());
            assert_eq!(lines[0].line_i, if scrolled { 40 } else { 0 });
            assert!(lines.len() < 100);
            for pair in lines.windows(2) {
                assert_eq!(pair[1].line_i, pair[0].line_i + 1);
                assert!((pair[1].line_top - pair[0].line_top - pair[0].line_height).abs() < 0.1);
            }
        });
    }
    app.workspace.preferences.line_numbers = false;
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    assert!(ui.find(Id::new("editor-line-numbers")).is_err());
}

#[test]
fn large_editor_scrollbar_thumb_can_be_dragged_without_moving_the_caret() {
    use iced::{Event as IcedEvent, mouse, widget::Id};
    let mut app = app();
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("source line\n".repeat(12_000))));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let rail = ui
        .find(Id::new("editor-scrollbar"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    ui.point_at((rail.center_x(), rail.y + 20.));
    ui.simulate([IcedEvent::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    let position = iced::Point::new(rail.center_x(), rail.y + rail.height * 0.5);
    ui.point_at(position);
    ui.simulate([
        IcedEvent::Mouse(mouse::Event::CursorMoved { position }),
        IcedEvent::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(messages.iter().any(|message| matches!(
        message,
        Message::Editor(Event::Action(_, text_editor::Action::Scroll { lines })) if *lines > 5_000
    )));
    for message in messages {
        let _ = app.update(message);
    }
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.content.cursor().position.line, 0);
    assert!(!buffer.document.dirty());
}

#[test]
fn deployment_flushes_local_drafts_before_starting_and_keeps_failed_drafts() {
    use crate::{
        app::modules::deployment_message,
        domain::deployment::{Connection, Mapping, Profile},
        modules::deployment::{Event as DeploymentEvent, Operation},
    };
    for failed in [false, true] {
        for compare in [false, true] {
            let mut app = app();
            let project = std::env::temp_dir().join("iwe-deployment-flush");
            app.workspace.spaces[0].projects[0].directory = project.clone();
            app.tabs.files.clear();
            let path = project.join("file.txt");
            let _ = app.open_file(path.clone());
            let id = app.preview().id;
            let _ = app.finish_preview(id, Ok(Document::plain("original".into())));
            app.workspace.deployment.connections.push(Connection {
                id: "connection".into(),
                ..Default::default()
            });
            app.workspace.spaces[0].deployments.push(Profile {
                id: "profile".into(),
                name: "Server".into(),
                project: project.clone(),
                connection: "connection".into(),
                root: "/srv".into(),
                mappings: vec![Mapping::default()],
                default: true,
                ..Default::default()
            });
            edit(&mut app, "latest draft");
            let event = DeploymentEvent::Run(if compare {
                Operation::Compare(path.clone())
            } else {
                Operation::Upload(path.clone())
            });
            let _ = app.update(deployment_message(event));
            assert!(app.editor.pending.is_some());
            assert!(!app.modules.deployment.busy);
            assert!(app.editor_buffer().unwrap().saving);
            let token = app.editor_buffer().unwrap().token;
            let _ = app.update_editor(Event::Saved(
                token,
                if failed {
                    Err(Key::EditorConflict)
                } else {
                    Ok(())
                },
            ));
            assert_eq!(app.modules.deployment.busy, !failed);
            assert_eq!(app.editor.pending.is_some(), failed);
            if failed {
                assert_eq!(app.editor_buffer().unwrap().content.text(), "latest draft");
            } else {
                assert!(!app.modules.deployment.open);
            }
        }
    }
}

#[test]
fn uploading_folder_flushes_only_local_buffers_in_that_folder() {
    use crate::{
        app::modules::deployment_message,
        modules::deployment::{Event as DeploymentEvent, Operation},
    };
    let mut app = app();
    let local_id = app.preview().id;
    edit(&mut app, "local draft");
    let _ = app.open_remote_preview(
        "/srv/file.txt".into(),
        "/srv/file.txt".into(),
        ("profile".into(), "Server".into()),
        Arc::new("remote".into()),
        None,
    );
    let remote_id = app.preview().id;
    let _ = app.finish_preview(remote_id, Ok(Document::plain("remote".into())));
    edit(&mut app, "remote draft");
    let message = deployment_message(DeploymentEvent::Run(Operation::Upload("project".into())));
    assert!(app.protect_editor(&message));
    assert!(app.editor_pending_tab(local_id));
    assert!(!app.editor_pending_tab(remote_id));
}

#[tokio::test]
async fn file_move_waits_for_saved_edits_and_stops_on_external_conflicts() {
    use crate::{
        app::files::operations,
        infrastructure::file_operations::{Operation, Request},
    };
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};

    for conflicts in [false, true] {
        let project = tempfile::tempdir().unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Test".into(), vec![project.path().into()]);
        app.loaded = true;
        let original = project.path().join("old.txt");
        let renamed = project.path().join("new.txt");
        std::fs::write(&original, "original").unwrap();
        let _ = app.open_file(original.clone());
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::plain("original".into())));
        edit(&mut app, "draft");
        if conflicts {
            std::fs::write(&original, "external").unwrap();
        }
        let request = Request {
            operation: Operation::Move,
            source: Some(original.clone()),
            destination: Some(renamed.clone()),
        };
        let save = app.update(operations::message(operations::Event::Run(request)));
        assert!(app.editor_buffer().unwrap().saving);
        assert!(!renamed.exists());
        let mut actions = task::into_stream(save).unwrap();
        let mut operation = Task::none();
        while let Some(action) = actions.next().await {
            if let Action::Output(message) = action {
                operation = app.update(message);
            }
        }
        if conflicts {
            assert_eq!(std::fs::read_to_string(original).unwrap(), "external");
            assert!(!renamed.exists());
            assert!(!app.files.operations.busy);
            let buffer = app.editor_buffer().unwrap();
            assert!(buffer.document.dirty());
            assert_eq!(buffer.document.text.as_str(), "draft");
        } else {
            let mut actions = task::into_stream(operation).unwrap();
            while let Some(action) = actions.next().await {
                if let Action::Output(message) = action {
                    let _ = app.update(message);
                }
            }
            assert!(!original.exists());
            assert_eq!(std::fs::read_to_string(&renamed).unwrap(), "draft");
            assert!(
                matches!(&app.editor_buffer().unwrap().target, Target::Local(path) if *path == renamed)
            );
        }
    }
}

#[tokio::test]
async fn opening_switching_and_closing_files_selects_only_current_recommendations() {
    use crate::domain::store::Catalog;
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    async fn deliver(app: &mut App, initial: Task<Message>) {
        let mut pending = vec![initial];
        while let Some(next) = pending.pop() {
            if let Some(mut actions) = task::into_stream(next) {
                while let Some(action) = actions.next().await {
                    if let Action::Output(message) = action {
                        pending.push(app.update(message));
                    }
                }
            }
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let go = root.join("main.go");
    let react = root.join("App.js");
    for (path, text) in [(&go, "package main"), (&react, "import React from 'react'")] {
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"react":"18"}}"#,
    )
    .unwrap();
    let packages = [("go",vec!["go.mod"],vec!["go"],vec![]), ("react",vec!["package.json"],vec!["jsx"],vec!["react"])].map(|(id,roots,ext,deps)| serde_json::json!({
        "id": id, "kind":"language", "name":{"en":id}, "description":{"en":id}, "author":"Test","version":"1.0.0","minAppVersion":"1.0.0","platforms":["all"],"dependencies":{},"source":"https://github.com/example/tools","license":"MIT","url":format!("https://github.com/example/tools/releases/download/v1/{id}.qiwe-language"),"sha256":"0".repeat(64),
        "detect":{"rootFiles":roots,"extensions":ext,"requiresPackages":deps}
    }));
    let catalog = serde_json::json!({"schemaVersion":1,"packages":packages});
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Work".into(), vec![root]);
    app.loaded = true;
    app.store.catalog = Catalog::parse(&serde_json::to_vec(&catalog).unwrap());
    for (file, package) in [(&go, "go"), (&react, "react")] {
        let open = app.update(Message::OpenFile(file.clone()));
        deliver(&mut app, open).await;
        assert_eq!(app.editor.recommended, [package]);
    }
    let react_tab = app.preview().id;
    let go_tab = app
        .tabs
        .files
        .iter()
        .find(|tab| tab.path.as_ref() == Some(&go))
        .unwrap()
        .id;
    let previous = app.editor.recommendation_request;
    let switch = app.update(Message::SelectTab(go_tab));
    assert!(app.editor.recommended.is_empty());
    let _ = app.update(Message::Editor(Event::Recommended(
        previous,
        vec!["react".into()],
    )));
    assert!(app.editor.recommended.is_empty());
    deliver(&mut app, switch).await;
    assert_eq!(app.editor.recommended, ["go"]);
    let close = app.update(Message::CloseTab(go_tab));
    deliver(&mut app, close).await;
    assert_eq!(app.editor.recommended, ["react"]);
    let close = app.update(Message::CloseTab(react_tab));
    deliver(&mut app, close).await;
    assert!(app.editor.recommended.is_empty());
}

#[test]
fn passive_language_status_requires_a_current_actionable_setup_failure() {
    use crate::infrastructure::language_server::routing::SetupIssue;
    let mut app = app();
    let _ = app.open_file("project/App.js".into());
    let tab = app.preview().id;
    let _ = app.finish_preview(
        tab,
        Ok(Document::new("import React from 'react'".into(), "js")),
    );
    let mut report = diagnostics::Report {
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: vec![],
        failed: false,
        issue: None,
    };
    for failed in [false, true] {
        report.failed = failed;
        let _ = app.update_editor(Event::Diagnostics(report.clone()));
        assert_eq!(app.language_status(), None);
    }
    report.issue = Some(SetupIssue::Program("typescript-language-server".into()));
    let _ = app.update_editor(Event::Diagnostics(report.clone()));
    let status = Some((Key::PackProgramMissing, Some("typescript-language-server")));
    let _ = app.update(Message::LanguageServerDetected(
        crate::domain::language::Language::Python,
        None,
        true,
    ));
    assert_eq!(app.language_status(), status);
    assert!(!app.editor.diagnostics_busy);
    let _ = app.update(Message::LanguageServerDetected(
        crate::domain::language::Language::TypeScript,
        None,
        true,
    ));
    assert_eq!(app.language_status(), status);
    assert!(app.editor.diagnostics_busy);
    edit(&mut app, "export default {}");
    assert_eq!(app.language_status(), None);
    assert_eq!(
        app.diagnostics_interval(),
        Some(std::time::Duration::from_millis(800))
    );
    let session = app.editor.session_revision;
    let _ = app.reset_project_languages();
    app.editor.diagnostics_busy = true;
    let _ = app.update_editor(Event::SessionResult(
        session,
        Box::new(Event::LanguagesMaintained),
    ));
    assert!(app.editor.diagnostics_busy);
    let _ = app.update_editor(Event::SessionResult(
        session,
        Box::new(Event::Diagnostics(report)),
    ));
    assert!(app.editor.diagnostics.is_none());
}

#[test]
fn failed_diagnostics_back_off_and_detecting_a_program_retries_promptly() {
    let mut app = app();
    let _ = app.open_file("project/source.rs".into());
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new("fn main() {}".into(), "rs")));
    let report = diagnostics::Report {
        navigation: Default::default(),
        hints: None,
        tokens: None,
        generation: app.generation,
        tab,
        text: app.editor_buffer().unwrap().document.text.clone(),
        diagnostics: Vec::new(),
        failed: true,
        issue: None,
    };
    let _ = app.update_editor(Event::Diagnostics(report));
    assert_eq!(app.diagnostics_interval(), Some(Duration::from_secs(30)));
    let _ = app.update(Message::LanguageServerDetected(
        crate::domain::language::Language::Python,
        None,
        true,
    ));
    assert_eq!(app.diagnostics_interval(), Some(Duration::from_secs(30)));
    let _ = app.update(Message::LanguageServerDetected(
        crate::domain::language::Language::Rust,
        None,
        true,
    ));
    assert_eq!(app.diagnostics_interval(), Some(Duration::from_millis(800)));
}

#[test]
fn right_click_preserves_selection_and_shows_grouped_actions() {
    use iced::{mouse, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let id = app.preview().id;
        let _ = app.update_editor(Event::Action(id, text_editor::Action::SelectAll));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::from(format!("text-editor-{id}")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(iced::Point::new(bounds.x + 20., bounds.y + 17.));
        ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.editor_buffer().unwrap().content.selection().is_some());
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(ui.find(app.i18n.text(Key::EditorRefactor)).is_err());
        assert!(
            ui.find(app.i18n.text(Key::GoToLine))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        ui.click(app.i18n.text(Key::EditorNavigate)).unwrap();
        ui.click(app.i18n.text(Key::FileCut)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.editor.menu.is_none());
        assert!(app.editor_buffer().unwrap().document.text.is_empty());
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            "original\r\n"
        );
    }
}

#[test]
fn grouped_editor_actions_share_one_menu_and_keyboard_skips_headings() {
    use iced::keyboard::key::Named;
    use text_editor::Position;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let _ = app.open_file("project/source.rs".into());
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new("let sample = 1;".into(), "rs")));
        let open = menu::Event::Open(
            id,
            iced::Point::new(1075., 710.),
            Some(Position { line: 0, column: 5 }),
        );
        let _ = app.update_editor(Event::Menu(open.clone()));
        fn view(app: &App) -> iced_test::Simulator<'_, Message, iced::Theme> {
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view())
        }
        let mut ui = view(&app);
        let mut bottom = 0.;
        for key in [
            Key::EditorNavigate,
            Key::GoToLine,
            Key::GoToDefinition,
            Key::EditorUsages,
            Key::EditorRefactor,
            Key::EditorRenameLocal,
            Key::FormatCode,
        ] {
            let row = ui
                .find(app.i18n.text(key))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(row.y >= bottom && row.y + row.height <= 720.);
            bottom = row.y + row.height;
        }
        ui.click(app.i18n.text(Key::EditorRefactor)).unwrap();
        assert!(ui.into_messages().next().is_none());
        for key in [Named::ArrowUp, Named::ArrowUp, Named::Enter] {
            let mut ui = view(&app);
            ui.tap_key(key);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
        }
        assert_eq!(app.editor.rename.as_ref().unwrap().symbol, "sample");
        assert!(app.editor.menu.is_none());
        let _ = app.update_editor(Event::Menu(menu::Event::RenameCancel));
        let _ = app.update_editor(Event::Menu(open));
        let mut ui = view(&app);
        ui.click(app.i18n.text(Key::GoToLine)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.line_navigation.is_some());
        assert!(app.editor.menu.is_none());
    }
}

#[test]
fn clicking_git_gutter_shows_original_and_current_lines() {
    use iced::{mouse, widget::Id};
    let mut app = app();
    let tab = app.preview().id;
    let after = app.editor_buffer().unwrap().document.text.clone();
    let before = Arc::new("previous\r\n".to_string());
    let hunks = Arc::new(crate::domain::editor::hunks::compare(&before, &after));
    let report = marks::Event::Compared(app.generation, tab, 0, before, after, hunks);
    let _ = app.update_editor(Event::Marks(report.clone()));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let gutter = ui
        .find(Id::new("editor-line-numbers"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    ui.point_at(iced::Point::new(
        gutter.x + crate::ui::theme::FILE_PANEL_RESIZE_GRAB + 4.,
        gutter.y + 16.,
    ));
    ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.editor_buffer().unwrap().marks.open.is_some());
    let _ = app.update_editor(Event::Marks(report));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    assert!(ui.find("− previous").unwrap().visible_bounds().is_some());
    assert!(ui.find("+ original").unwrap().visible_bounds().is_some());
}

#[test]
fn inline_color_picker_edits_only_the_clicked_literal_and_supports_undo() {
    use color::Event as ColorEvent;
    use iced::widget::Id;

    let mut app = app();
    let id = app.preview().id;
    let original = "value: #417690;\r\nother: #417690;";
    edit(&mut app, original);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1140., 720.), app.view());
    let editor = ui
        .find(Id::from(format!("text-editor-{id}")))
        .unwrap()
        .bounds();
    let marker = app.editor_buffer().unwrap().content.with_editor(|editor| {
        let run = editor.buffer().layout_runs().next().unwrap();
        let right = run
            .glyphs
            .iter()
            .map(|glyph| glyph.x + glyph.w)
            .fold(0., f32::max);
        (right + 9., run.line_top + run.line_height / 2.)
    });
    ui.point_at((editor.x + 12. + marker.0, editor.y + 12. + marker.1));
    ui.simulate(iced_test::simulator::click());
    let opened: Vec<_> = ui.into_messages().collect();
    assert!(
        opened
            .iter()
            .any(|message| matches!(message, Message::Editor(Event::Color(ColorEvent::Open(..)))))
    );
    for message in opened {
        let _ = app.update(message);
    }

    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1140., 720.), app.view());
    let field = Id::new("editor-color-4");
    assert!(ui.find(field).unwrap().visible_bounds().is_some());
    assert!(ui.find(app.i18n.text(Key::EditorColorTitle)).is_err());
    drop(ui);
    let _ = app.update_editor(Event::Color(ColorEvent::Field(4, "#ff".into())));
    assert!(app.color_picker().unwrap().invalid.is_some());
    let _ = app.update_editor(Event::Color(ColorEvent::Field(4, "#cc0011a0".into())));
    let _ = app.update_editor(Event::Color(ColorEvent::Apply));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "value: #cc0011a0;\r\nother: #417690;"
    );
    assert!(app.color_picker().is_none());
    let _ = app.update_editor(Event::Undo(id, false));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        original
    );
}

#[test]
fn an_open_picker_cannot_replace_a_color_in_an_obsolete_snapshot() {
    use color::Event as ColorEvent;
    let mut app = app();
    let id = app.preview().id;
    edit(&mut app, "#527394");
    let _ = app.update_editor(Event::Color(ColorEvent::Open(
        id,
        iced::Point::ORIGIN,
        text_editor::Position { line: 0, column: 0 },
    )));
    assert!(app.color_picker().is_some());
    edit(&mut app, "#abcdef");
    let _ = app.update_editor(Event::Color(ColorEvent::Field(4, "#00ff00".into())));
    let _ = app.update_editor(Event::Color(ColorEvent::Apply));
    assert!(app.color_picker().is_none());
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "#abcdef"
    );
}

#[test]
fn smart_enter_from_keyboard_preserves_crlf_and_restores_the_selection_on_undo() {
    use iced::keyboard::{self, Key, key};
    use text_editor::{Cursor, Position};
    let mut app = app();
    let path = PathBuf::from("project/theme.css");
    let _ = app.open_file(path);
    let id = app.preview().id;
    let before = "/*theme*/\r\n  .é {replace }\r\n";
    let _ = app.finish_preview(id, Ok(Document::new(before.to_owned(), "css")));
    let start = "  .é {".len();
    let selection = Cursor {
        position: Position {
            line: 1,
            column: start,
        },
        selection: Some(Position {
            line: 1,
            column: start + "replace".len(),
        }),
    };
    app.preview_for_request(id)
        .unwrap()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(selection);
    let mut ui = screen(&app);
    ui.click(iced::widget::Id::from(format!("text-editor-{id}")))
        .unwrap();
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Enter),
        modified_key: Key::Named(key::Named::Enter),
        physical_key: key::Physical::Code(key::Code::Enter),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        repeat: false,
        text: Some("\r".into()),
    })]);
    let enter = ui
        .into_messages()
        .find(|message| {
            matches!(
                message,
                Message::Editor(Event::Action(
                    _,
                    text_editor::Action::Edit(text_editor::Edit::Enter)
                ))
            )
        })
        .unwrap();
    let _ = app.update(enter);
    let after = "/*theme*/\r\n  .é {\r\n    \r\n  }\r\n";
    let entered = Cursor {
        position: Position { line: 2, column: 4 },
        selection: None,
    };
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.document.text.as_str(), after);
    assert_eq!(buffer.content.cursor(), entered);
    assert_ne!(buffer.autosave, 0);
    let _ = app.update_editor(Event::Undo(id, false));
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.document.text.as_str(), before);
    assert_eq!(buffer.content.cursor(), selection);
    let _ = app.update_editor(Event::Undo(id, true));
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.document.text.as_str(), after);
    assert_eq!(buffer.content.cursor(), entered);
}

#[tokio::test]
async fn css_variable_marker_navigates_to_its_source_and_can_replace_one_use() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};

    fn set_color(app: &mut App, tab: u64, hex: &str) {
        let _ = app.update_editor_menu(menu::Event::Open(tab, iced::Point::ORIGIN, None));
        assert!(
            app.editor_menu_items(app.editor.menu.as_ref().unwrap())
                .contains(&menu::Action::EditColor)
        );
        let _ = app.update_editor_menu(menu::Event::Choose(menu::Action::EditColor));
        assert!(app.color_picker().is_some());
        let _ = app.update_editor(Event::Color(color::Event::Field(4, hex.into())));
        let _ = app.update_editor(Event::Color(color::Event::Apply));
    }
    let directory = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(directory.path()).unwrap();
    let theme = root.join("theme.css");
    let source = root.join("globals.css");
    let declarations = ":root { --ink: #abc; }";
    let css = "@import './theme.css';\r\na { color: var(--ink, red); background: var(--ink); }";
    std::fs::write(&theme, declarations).unwrap();
    std::fs::write(&source, css).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Style".into(), vec![root]);
    app.loaded = true;
    for (file, text) in [(&theme, declarations), (&source, css)] {
        let _ = app.open_file(file.clone());
        let _ = app.finish_preview(app.preview().id, Ok(Document::new(text.into(), "css")));
    }
    let tab = app.preview().id;
    let mut results = task::into_stream(app.refresh_variable_colors()).expect("CSS color lookup");
    while let Some(action) = results.next().await {
        if let Action::Output(update) = action {
            let _ = app.update(update);
        }
    }
    let marker = &app.variable_markers().unwrap().lines[&1][0];
    assert_eq!(marker.color.css(""), "#aabbcc");
    let column = marker.bytes.start;
    app.preview_for_request(tab)
        .unwrap()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(text_editor::Cursor {
            position: text_editor::Position { line: 1, column },
            selection: None,
        });
    let _ = app.update_editor_menu(menu::Event::Open(tab, iced::Point::ORIGIN, None));
    let menu = app.editor.menu.as_ref().unwrap();
    assert!(
        app.editor_menu_items(menu)
            .contains(&menu::Action::ReplaceColorVariable)
    );
    let _ = app.update_editor_menu(menu::Event::Choose(menu::Action::ReplaceColorVariable));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        css.replacen("var(--ink, red)", "#aabbcc", 1)
    );
    let literal = css.replacen("var(--ink, red)", "#aabbcc", 1);
    set_color(&mut app, tab, "#2468ac");
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        css.replacen("var(--ink, red)", "#2468ac", 1)
    );
    let shared_tab = app
        .tabs
        .files
        .iter()
        .find(|tab| tab.path.as_ref() == Some(&theme))
        .unwrap();
    assert_eq!(
        shared_tab.editor.as_ref().unwrap().document.text.as_str(),
        declarations
    );
    assert!(!shared_tab.editor.as_ref().unwrap().document.dirty());
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), literal);
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), css);
    let symbol = definition::Symbol {
        line: 1,
        bytes: column..column + "--ink".len(),
    };
    let mut results =
        task::into_stream(app.update_editor(Event::ClickDefinition(tab, symbol))).unwrap();
    while let Some(action) = results.next().await {
        if let Action::Output(update) = action {
            let _ = app.update(update);
        }
    }
    assert_eq!(app.preview().path.as_ref(), Some(&theme));
    assert_eq!(
        app.editor_buffer()
            .unwrap()
            .content
            .cursor()
            .position
            .column,
        declarations.find("--ink").unwrap()
    );
    let shared = app.preview().id;
    let buffer = app.preview_mut().editor.as_mut().unwrap();
    buffer.content.move_to(text_editor::Cursor {
        position: text_editor::Position {
            line: 0,
            column: declarations.find("#abc").unwrap(),
        },
        selection: None,
    });
    set_color(&mut app, shared, "#3579bd");
    assert_eq!(app.preview().path.as_ref(), Some(&theme));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        declarations.replace("#abc", "#3579bd")
    );
    let _ = app.select_tab(tab);
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), css);
    let work = app.refresh_variable_colors();
    finish_language_action(&mut app, work).await;
    let markers = &app.variable_markers().unwrap().lines[&1];
    assert_eq!(
        markers
            .iter()
            .map(|marker| marker.color.css(""))
            .collect::<Vec<_>>(),
        ["#3579bd", "#3579bd"]
    );
    assert_eq!(std::fs::read_to_string(theme).unwrap(), declarations);
    assert_eq!(std::fs::read_to_string(source).unwrap(), css);
}

#[tokio::test]
#[ignore = "requires the official React and TypeScript projects and TypeScript language server"]
async fn typescript_actions_keep_edits_and_targets_in_the_owning_project() {
    use crate::domain::shortcuts::Command;
    use crate::infrastructure::language_server::routing;
    use iced::futures::StreamExt;

    async fn dispatch(app: &mut App, message: Message) {
        let Some(mut stream) = iced_test::runtime::task::into_stream(app.update(message)) else {
            return;
        };
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
    }
    fn place(app: &mut App, needle: &str, offset: usize) {
        let tab = app.preview().id;
        let buffer = app
            .preview_for_request(tab)
            .unwrap()
            .editor
            .as_mut()
            .unwrap();
        let text = &buffer.document.text;
        let before = &text[..text.find(needle).unwrap() + offset];
        buffer.content.move_to(text_editor::Cursor {
            position: text_editor::Position {
                line: before.bytes().filter(|c| *c == b'\n').count(),
                column: before.rsplit('\n').next().unwrap().len(),
            },
            selection: None,
        });
    }
    let var = |key| PathBuf::from(std::env::var_os(key).unwrap());
    let root = var("IWE_LANGUAGE_PACK_FIXTURES").canonicalize().unwrap();
    let profile = var("IWE_LANGUAGE_PACK_SOURCES").join("packages/typescript/language.json");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(
        0,
        root.clone(),
        routing::load(vec![(profile, PathBuf::new(), true)])
            .map_err(|_| Key::EditorLanguageUnavailable),
    );
    let open = |app: &mut App, rel: &str| {
        let file = root.join(rel);
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = app.open_file(file.clone());
        let tab = app.preview().id;
        let _ = app.finish_preview(
            tab,
            Ok(Document::new(
                text,
                file.extension().unwrap().to_str().unwrap(),
            )),
        );
        tab
    };
    let tab = open(&mut app, "react/src/Suggestions.tsx");
    place(&mut app, "<UserCa", 7);
    let mut found = None;
    for _ in 0..12 {
        dispatch(&mut app, Message::Editor(Event::Complete(tab))).await;
        found = app
            .editor
            .suggestions
            .as_ref()
            .and_then(|s| s.items.iter().position(|item| item["label"] == "UserCard"));
        if found.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    dispatch(
        &mut app,
        Message::Editor(Event::AcceptCompletion(
            found.expect("React auto-import candidate"),
        )),
    )
    .await;
    let buffer = app.editor_buffer().unwrap();
    assert!(buffer.document.text.contains("import { UserCard } from"));
    assert!(buffer.document.text.contains("<UserCard />"));
    let caret = buffer.content.cursor().position;
    let row = buffer.content.line(caret.line).unwrap();
    assert!(row.text[..caret.column].ends_with("<UserCard"));
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(
        *app.editor_buffer().unwrap().document.text,
        std::fs::read_to_string(root.join("react/src/Suggestions.tsx")).unwrap()
    );
    let source = open(&mut app, "typescript/src/app.ts");
    let target = open(&mut app, "typescript/src/contract.ts");
    for (command, needle, offset, expected) in [
        (
            Command::GoToTypeDefinition,
            "service.format",
            2,
            "interface Formatter",
        ),
        (
            Command::GoToImplementation,
            "service.format",
            10,
            "format(value",
        ),
    ] {
        let _ = app.open_file(root.join("typescript/src/app.ts"));
        assert_eq!(app.preview().id, source);
        place(&mut app, needle, offset);
        dispatch(
            &mut app,
            crate::app::shortcuts::command_message(command).unwrap(),
        )
        .await;
        assert_eq!(app.preview().id, target);
        let buffer = app.editor_buffer().unwrap();
        assert!(
            buffer
                .content
                .line(buffer.content.cursor().position.line)
                .unwrap()
                .text
                .contains(expected)
        );
    }
    let _ = app.open_file(root.join("typescript/src/app.ts"));
    place(
        &mut app,
        "displayName('Ada', 42)",
        "displayName('Ada', ".len(),
    );
    dispatch(
        &mut app,
        crate::app::shortcuts::command_message(Command::ParameterInfo).unwrap(),
    )
    .await;
    let request = app.editor.documentation.as_ref().unwrap();
    let card = request.card.as_ref().unwrap();
    assert_eq!(card.title, "displayName(name: string, age: number): string");
    assert_eq!(card.note, Some(Key::ActiveParameter));
    let Some(documentation::Body::Code { source, .. }) = card.blocks.first() else {
        panic!("expected a code block for the active parameter");
    };
    assert_eq!(source, "age: number");
    let theme = app.theme();
    let heading = card.snippets.spans(&request.language, &card.title, &theme);
    assert!(
        heading
            .iter()
            .any(|span| span.text.as_ref() == "displayName"
                && span.color == Some(crate::ui::theme::syntax::FUNCTION.resolve(&theme)))
    );
}

#[tokio::test]
#[ignore = "requires the Stylelint fixture and installed language server"]
async fn stylelint_file_fixes_use_the_nearest_configuration_and_undo_in_one_step() {
    use crate::infrastructure::language_server::routing;
    use iced::futures::StreamExt;

    let fixture = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap())
        .join("stylelint")
        .canonicalize()
        .unwrap();
    let profile = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/stylelint/language.json");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![fixture.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(
        0,
        fixture.clone(),
        routing::load(vec![(profile, PathBuf::new(), true)])
            .map_err(|_| Key::EditorLanguageUnavailable),
    );
    for (file, bad, good) in [
        ("theme.css", "#aabbcc", "#abc"),
        ("nested/theme.css", "#abc", "#aabbcc"),
    ] {
        let path = fixture.join(file);
        let baseline = std::fs::read_to_string(&path).unwrap();
        let _ = app.open_file(path.clone());
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new(baseline.clone(), "css")));
        let invalid = format!(".a {{ color: {bad}; }}\n.b {{ color: {bad}; }}\n");
        edit(&mut app, &invalid);
        let _ = app.update_editor(Event::Menu(menu::Event::Open(
            id,
            iced::Point::ORIGIN,
            None,
        )));
        let task = app.update_editor(Event::Menu(menu::Event::Choose(menu::Action::FixFile)));
        let mut stream = iced_test::runtime::task::into_stream(task).expect("enabled fix command");
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            invalid.replace(bad, good)
        );
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), invalid);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
    }
}

#[tokio::test]
async fn css_theme_draft_moves_recompute_color_and_rename_retargets_the_editor_jump() {
    use crate::{
        app::files::operations,
        infrastructure::file_operations::{Operation, Request},
    };
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    async fn finish(app: &mut App, task: iced::Task<Message>) {
        let Some(mut stream) = task::into_stream(task) else {
            return;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(update) = action {
                let _ = app.update(update);
            }
        }
    }
    async fn color(app: &mut App) -> Option<String> {
        let work = app.refresh_variable_colors();
        finish(app, work).await;
        app.variable_markers()?
            .lines
            .values()
            .flatten()
            .next()
            .map(|m| m.color.css(""))
    }
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let theme = root.join("theme.css");
    let renamed = root.join("palette.css");
    let globals = root.join("globals.css");
    let source = "@import './theme.css';\na { outline: 2px solid var(--ui); }";
    let original = ":root { --ui:var(--brand); --brand: red; }";
    let draft = "/* 🎨 */\r\n:root {\r\n  --ui:var(--brand);\r\n  --brand: #abc;\r\n}";
    std::fs::write(&theme, original).unwrap();
    std::fs::write(&globals, source).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("theme".into(), vec![root]);
    app.loaded = true;
    let mut tabs = Vec::new();
    for (path, text) in [(&theme, original), (&globals, source)] {
        let _ = app.open_file(path.clone());
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new(text.into(), "css")));
        app.preview_for_request(id).unwrap().temporary = false;
        tabs.push(id);
    }
    assert_eq!(color(&mut app).await.as_deref(), Some("#ff0000"));
    let _ = app.select_tab(tabs[0]);
    edit(&mut app, draft);
    assert_eq!(std::fs::read_to_string(&theme).unwrap(), original);
    let _ = app.select_tab(tabs[1]);
    assert_eq!(color(&mut app).await.as_deref(), Some("#aabbcc"));
    let _ = app.select_tab(tabs[0]);
    edit(
        &mut app,
        &format!("{draft}\n[data-theme='dark'] {{ --brand: blue; }}"),
    );
    let _ = app.select_tab(tabs[1]);
    assert_eq!(color(&mut app).await, None);
    let _ = app.select_tab(tabs[0]);
    let alias_line = draft.lines().nth(2).unwrap();
    let column = alias_line.find("--brand").unwrap();
    let click = app.update_editor(Event::ClickDefinition(
        tabs[0],
        definition::Symbol {
            line: 2,
            bytes: column..column + 7,
        },
    ));
    finish(&mut app, click).await;
    assert_eq!(app.editor.definitions.len(), 2);
    assert!(app.editor.definitions.iter().all(|item| item.path == theme));
    assert_eq!(app.editor.definitions[0].context.as_deref(), Some(":root"));
    assert!(
        app.editor.definitions[1]
            .context
            .as_deref()
            .unwrap()
            .contains("data-theme")
    );
    let _ = app.update_editor(Event::StepDefinition(true));
    let chosen = app.editor.definition_selected;
    let dark_line = app.editor.definitions[chosen].range.start.line as usize;
    let _ = app.update_editor(Event::OpenDefinition(chosen));
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position.line,
        dark_line
    );
    let _ = app.select_tab(tabs[0]);
    let _ = app.update_editor(Event::Undo(tabs[0], false));
    let save = app.update_editor(Event::Save);
    finish(&mut app, save).await;
    assert_eq!(std::fs::read_to_string(&theme).unwrap(), draft);
    let request = operations::message(operations::Event::Run(Request {
        operation: Operation::Move,
        source: Some(theme.clone()),
        destination: Some(renamed.clone()),
    }));
    let move_file = app.update(request);
    finish(&mut app, move_file).await;
    assert_eq!(std::fs::read_to_string(&renamed).unwrap(), draft);
    let _ = app.select_tab(tabs[1]);
    assert_eq!(color(&mut app).await, None);
    edit(&mut app, &source.replace("./theme.css", "./palette.css"));
    assert_eq!(color(&mut app).await.as_deref(), Some("#aabbcc"));
    let bytes = app.variable_markers().unwrap().lines[&1][0].bytes.clone();
    let jump = app.update_editor(Event::ClickDefinition(
        tabs[1],
        definition::Symbol { line: 1, bytes },
    ));
    finish(&mut app, jump).await;
    assert_eq!(app.preview().path.as_ref(), Some(&renamed));
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position,
        text_editor::Position { line: 2, column: 2 }
    );
}

/// Deliver the requested language operation without running deferred editor autosaves.
async fn finish_language_action(app: &mut App, work: Task<Message>) {
    use iced::futures::StreamExt;
    let Some(mut actions) = iced_test::runtime::task::into_stream(work) else {
        return;
    };
    while let Some(action) = actions.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
}

fn project_tools_app(project: &str, profile: &str) -> (App, PathBuf) {
    use crate::infrastructure::language_server::routing;
    let root = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap())
        .join(project)
        .canonicalize()
        .unwrap();
    let descriptor = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages")
        .join(profile)
        .join("language.json");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let profiles = routing::load(vec![(descriptor, PathBuf::new(), true)]).unwrap();
    let _ = app.apply_language_packs(0, root.clone(), Ok(profiles));
    (app, root)
}

#[tokio::test]
#[ignore = "requires the official Sass and Stylus fixtures, their servers, dprint and the Malva plugin"]
async fn sass_and_stylus_report_syntax_errors_clear_them_and_format_drafts() {
    for (project, file, declaration, invalid, message) in [
        (
            "sass",
            "Check.sass",
            "color: blue",
            "color: (",
            ") expected",
        ),
        (
            "stylus",
            "Check.styl",
            "color blue",
            "color (",
            "expected \")\"",
        ),
    ] {
        let (mut app, root) = project_tools_app(project, project);
        let path = root.join(file);
        let baseline = std::fs::read_to_string(&path).unwrap();
        let _ = app.open_file(path.clone());
        let tab = app.preview().id;
        let _ = app.finish_preview(
            tab,
            Ok(Document::new(
                baseline.clone(),
                path.extension().unwrap().to_str().unwrap(),
            )),
        );
        let invalid = baseline.replace(declaration, invalid);
        for (draft, expect_error) in [(&invalid, true), (&baseline, false)] {
            edit(&mut app, draft);
            let snapshot = app.editor_buffer().unwrap().document.text.clone();
            let check = async {
                loop {
                    let refresh = app.update_editor(Event::RefreshDiagnostics);
                    finish_language_action(&mut app, refresh).await;
                    if let Some(report) = &app.editor.diagnostics
                        && !report.failed
                        && report.text == snapshot
                        && report
                            .diagnostics
                            .iter()
                            .any(|d| d.message.contains(message))
                            == expect_error
                    {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(12), check)
                .await
                .unwrap_or_else(|_| {
                    panic!(
                        "{project} diagnostic expected {expect_error}; busy={}, report={:?}",
                        app.editor.diagnostics_busy, app.editor.diagnostics
                    )
                });
        }
        let unformatted = baseline
            .lines()
            .map(|line| {
                let spaces = line.len() - line.trim_start_matches(' ').len();
                format!("{}{}\n", " ".repeat(spaces * 2), &line[spaces..])
            })
            .collect::<String>();
        edit(&mut app, &unformatted);
        let action = app.update_editor(Event::Format);
        finish_language_action(&mut app, action).await;
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            baseline,
            "{project} formatting"
        );
        let _ = app.update_editor(Event::Undo(tab, false));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            unformatted
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
    }
}

#[tokio::test]
#[ignore = "requires the ESLint fixture, ESLint and its language server"]
async fn eslint_file_fixes_use_the_nearest_configuration_and_keep_unfixable_problems() {
    let (mut app, root) = project_tools_app("eslint", "eslint");
    for (file, bad, good) in [("app.js", "", ";"), ("nested/app.js", ";", "")] {
        let path = root.join(file);
        let baseline = std::fs::read_to_string(&path).unwrap();
        let _ = app.open_file(path.clone());
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new(baseline.clone(), "js")));
        let source =
            |semi| format!("export const a = 1{semi}\nexport const b = 2{semi}\ndebugger{good}\n");
        edit(&mut app, &source(bad));
        for _ in 0..2 {
            let _ = app.update_editor(Event::Menu(menu::Event::Open(
                id,
                iced::Point::ORIGIN,
                None,
            )));
            let work = app.update_editor(Event::Menu(menu::Event::Choose(menu::Action::FixFile)));
            finish_language_action(&mut app, work).await;
            assert_eq!(
                app.editor_buffer().unwrap().document.text.as_str(),
                source(good)
            );
        }
        let work = app.update_editor(Event::RefreshDiagnostics);
        finish_language_action(&mut app, work).await;
        let report = app.editor.diagnostics.as_ref().unwrap();
        assert!(!report.failed);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("debugger"))
        );
        let _ = app.update_editor(Event::Undo(id, false));
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            source(bad)
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), baseline);
    }
}

#[tokio::test]
#[ignore = "requires the Vite fixture and TypeScript language server"]
async fn missing_server_and_restarted_service_use_the_same_unsaved_snapshot() {
    use crate::{
        domain::language::Language as CodeLanguage, infrastructure::language_server::routing,
    };
    let (mut app, root) = project_tools_app("vite-aliases", "typescript");
    let path = root.join("entry.ts");
    let baseline = std::fs::read_to_string(&path).unwrap();
    let _ = app.open_file(path.clone());
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new(baseline.clone(), "ts")));
    let source = format!("{baseline}const draftNumber: number = 'draft';\n");
    edit(&mut app, &source);
    let caret = app.editor_buffer().unwrap().content.cursor();
    let missing = root.join("absent-language-server");
    assert!(!missing.exists());
    app.workspace
        .preferences
        .language_servers
        .insert("typescript".into(), missing.display().to_string());
    let work = app.update_editor(Event::RefreshDiagnostics);
    finish_language_action(&mut app, work).await;
    assert_eq!(
        app.language_status(),
        Some((Key::PackProgramMissing, Some("typescript-language-server")))
    );
    let assert_draft = |app: &App| {
        let buffer = app.editor_buffer().unwrap();
        assert!(buffer.document.dirty());
        assert_eq!(buffer.document.text.as_str(), source);
        assert_eq!(buffer.content.cursor(), caret);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
    };
    assert_draft(&app);
    let server = root.join("node_modules/.bin").join(if cfg!(windows) {
        "typescript-language-server.cmd"
    } else {
        "typescript-language-server"
    });
    assert!(server.is_file());
    #[cfg(unix)]
    let tracker = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let server = {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let wrapper = tracker.path().join("tracked-language-server");
        symlink(&server, tracker.path().join("server")).unwrap();
        std::fs::write(
            &wrapper,
            r#"#!/bin/sh
tracker=${0%/*}
echo "$$" > "$tracker/pid"
exec "$tracker/server" "$@"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
        wrapper
    };
    app.workspace
        .preferences
        .language_servers
        .insert("typescript".into(), server.display().to_string());
    let detect = app.update(Message::DetectLanguageServer(CodeLanguage::TypeScript));
    let mut detection = iced_test::runtime::task::into_stream(detect).expect("executable check");
    use iced::futures::StreamExt;
    while let Some(action) = detection.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            assert!(matches!(
                &message,
                Message::LanguageServerDetected(_, _, true)
            ));
            let retry = app.update(message);
            finish_language_action(&mut app, retry).await;
        }
    }
    async fn await_draft_diagnostics(app: &mut App) {
        for _ in 0..24 {
            if app.editor.diagnostics.as_ref().is_some_and(|r| {
                r.diagnostics
                    .iter()
                    .any(|d| d.message.contains("not assignable"))
            }) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let work = app.update_editor(Event::RefreshDiagnostics);
            finish_language_action(app, work).await;
        }
        let report = app
            .editor
            .diagnostics
            .as_ref()
            .expect("diagnostics completed for the draft");
        assert!(!report.failed, "{:?}", report.issue);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("not assignable")),
            "{:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("@only/token"))
        );
        assert!(report.diagnostics.iter().all(
            |d| !d.message.contains("@shared/token") && !d.message.contains("@collision/token")
        ));
        assert!(app.language_status().is_none());
    }
    await_draft_diagnostics(&mut app).await;
    #[cfg(unix)]
    {
        let pid = std::fs::read_to_string(tracker.path().join("pid")).unwrap();
        let pid: u32 = pid
            .trim()
            .parse()
            .expect("isolated TypeScript child process");
        assert!(
            std::process::Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
        // A definition request reaches the process even when it published diagnostics before exiting.
        let work = app.update_editor(Event::Definition);
        finish_language_action(&mut app, work).await;
        assert_draft(&app);
        for _ in 0..24 {
            let work = app.update_editor(Event::RefreshDiagnostics);
            finish_language_action(&mut app, work).await;
            let active = std::fs::read_to_string(tracker.path().join("pid")).unwrap();
            if active
                .trim()
                .parse::<u32>()
                .ok()
                .is_some_and(|value| value != pid)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let restarted = std::fs::read_to_string(tracker.path().join("pid")).unwrap();
        assert_ne!(restarted.trim().parse::<u32>().unwrap(), pid);
        await_draft_diagnostics(&mut app).await;
        assert_draft(&app);
    }
    let descriptor = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/typescript/language.json");
    let previous = app.editor.session_cancel.clone();
    let work = app.apply_language_packs(
        app.editor.pack_request,
        root,
        Ok(routing::load(vec![(descriptor, PathBuf::new(), true)]).unwrap()),
    );
    finish_language_action(&mut app, work).await;
    assert!(previous.is_cancelled());
    assert_draft(&app);
    await_draft_diagnostics(&mut app).await;
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        baseline
    );
}

#[tokio::test]
async fn css_definition_uses_the_recorded_shortcut_and_modifier_click_after_remapping() {
    use crate::{
        app::{SettingsTab, shortcuts},
        domain::shortcuts::Command,
    };
    use iced::{
        keyboard::{self, Modifiers, key},
        widget::Id,
    };
    let directory = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(directory.path()).unwrap();
    let theme = root.join("theme.css");
    let source = root.join("globals.css");
    let declarations = ":root { --brand: #369; --ui-primary: var(--brand); }";
    let css = "@import './theme.css';\na { outline-color: var(--ui-primary); }";
    std::fs::write(&theme, declarations).unwrap();
    std::fs::write(&source, css).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Style".into(), vec![root]);
    app.loaded = true;
    for (path, content) in [(&theme, declarations), (&source, css)] {
        let _ = app.open_file(path.clone());
        let _ = app.finish_preview(app.preview().id, Ok(Document::new(content.into(), "css")));
    }
    let tab = app.preview().id;
    let offset = css.lines().nth(1).unwrap().find("--ui-primary").unwrap() + 4;
    let keypress = |ch: &str, code| keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(ch.into()),
        modified_key: keyboard::Key::Character(ch.into()),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        repeat: false,
        text: None,
    };
    let binding = |app: &App, event| {
        let mut ui = screen(app);
        ui.click(Id::from(format!("text-editor-{tab}"))).unwrap();
        ui.simulate([iced::Event::Keyboard(event)]);
        ui.into_messages()
            .find(|message| matches!(message, Message::Editor(Event::Definition)))
    };
    let assert_target = |app: &App| {
        assert_eq!(app.preview().path.as_ref(), Some(&theme));
        assert_eq!(
            app.editor_buffer().unwrap().content.cursor().position,
            text_editor::Position {
                line: 0,
                column: declarations.find("--ui-primary").unwrap()
            }
        );
    };
    let place = |app: &mut App, column| {
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(text_editor::Cursor {
                position: text_editor::Position { line: 1, column },
                selection: None,
            });
    };
    place(&mut app, offset);
    let default =
        binding(&app, keypress("b", key::Code::KeyB)).expect("default definition shortcut");
    let work = app.update(default);
    finish_language_action(&mut app, work).await;
    assert_target(&app);
    let _ = app.update_editor(Event::NavigateHistory(false));
    let settings = iced::window::Id::unique();
    app.windows.settings = Some(settings);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update(Message::Shortcut(shortcuts::Event::Record(
        Command::GoToDefinition,
    )));
    let _ = app.update(Message::Shortcut(shortcuts::Event::Key(
        settings,
        keypress("k", key::Code::KeyK),
        iced::event::Status::Ignored,
    )));
    assert_eq!(
        app.workspace
            .preferences
            .shortcuts
            .binding(Command::GoToDefinition)
            .key,
        "K"
    );
    app.windows.settings = None;
    assert!(binding(&app, keypress("b", key::Code::KeyB)).is_none());
    let custom =
        binding(&app, keypress("k", key::Code::KeyK)).expect("recorded definition shortcut");
    let work = app.update(custom);
    finish_language_action(&mut app, work).await;
    assert_target(&app);
    let _ = app.update_editor(Event::NavigateHistory(false));
    place(&mut app, 0);
    let mut ui = screen(&app);
    let bounds = ui
        .find(Id::from(format!("text-editor-{tab}")))
        .unwrap()
        .bounds();
    let point = app.editor_buffer().unwrap().content.with_editor(|editor| {
        let run = editor
            .buffer()
            .layout_runs()
            .find(|run| run.line_i == 1)
            .unwrap();
        let glyph = run
            .glyphs
            .iter()
            .find(|glyph| glyph.start == offset)
            .unwrap();
        iced::Point::new(
            bounds.x + 12. + glyph.x + glyph.w / 2.,
            bounds.y + 12. + run.line_top + run.line_height / 2.,
        )
    });
    ui.point_at(point);
    ui.simulate([iced::Event::Keyboard(keyboard::Event::ModifiersChanged(
        Modifiers::COMMAND,
    ))]);
    ui.simulate(iced_test::simulator::click());
    let click = ui.into_messages().find(|message| matches!(message, Message::Editor(Event::ClickDefinition(_, symbol)) if symbol.line == 1 && symbol.bytes.contains(&offset))).expect("system modifier click on the CSS name");
    let work = app.update(click);
    finish_language_action(&mut app, work).await;
    assert_target(&app);
}

#[tokio::test]
async fn setup_notice_changes_preserve_editor_focus_for_russian_undo_and_redo_after_enter() {
    use crate::infrastructure::language_server::routing::SetupIssue;
    use iced::{
        keyboard::{self, Modifiers, key},
        mouse,
    };
    use iced_test::{
        core::{clipboard, renderer::Headless},
        runtime::{UserInterface, user_interface},
    };
    let mut app = app();
    let before = ".card {}";
    let after = ".card {\n  \n}";
    let _ = app.open_file(PathBuf::from("project/styles.css"));
    let tab = app.preview().id;
    let _ = app.finish_preview(tab, Ok(Document::new(before.into(), "css")));
    let missing = |app: &mut App| {
        let report = diagnostics::Report {
            navigation: Default::default(),
            hints: None,
            tokens: None,
            generation: app.generation,
            tab,
            text: app.editor_buffer().unwrap().document.text.clone(),
            diagnostics: vec![],
            failed: true,
            issue: Some(SetupIssue::Program("vscode-css-language-server".into())),
        };
        let _ = app.update_editor(Event::Diagnostics(report));
        assert!(app.language_status().is_some());
    };
    missing(&mut app);
    let point = screen(&app)
        .find(iced::widget::Id::from(format!("text-editor-{tab}")))
        .unwrap()
        .bounds()
        .center();
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let mut input = |app: &mut App, event| {
        let mut ui = UserInterface::build(
            app.view(),
            iced::Size::new(1600., 900.),
            std::mem::take(&mut cache),
            &mut renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            &[event],
            mouse::Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        cache = ui.into_cache();
        for message in messages {
            let _ = app.update(message);
        }
    };
    input(&mut app, iced::Event::Window(iced::window::Event::Focused));
    input(
        &mut app,
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::empty())),
    );
    input(
        &mut app,
        iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
    );
    for event in iced_test::simulator::click() {
        input(&mut app, event);
    }
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(text_editor::Cursor {
            position: text_editor::Position { line: 0, column: 7 },
            selection: None,
        });
    let press = |key: keyboard::Key, physical, modifiers| {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: key::Physical::Code(physical),
            location: keyboard::Location::Standard,
            modifiers,
            repeat: false,
            text: None,
        })
    };
    input(
        &mut app,
        press(
            keyboard::Key::Named(key::Named::Enter),
            key::Code::Enter,
            Modifiers::empty(),
        ),
    );
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), after);
    assert!(app.language_status().is_none());
    input(
        &mut app,
        press(
            keyboard::Key::Character("я".into()),
            key::Code::KeyZ,
            Modifiers::COMMAND,
        ),
    );
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), before);
    missing(&mut app);
    input(
        &mut app,
        press(
            keyboard::Key::Character("Я".into()),
            key::Code::KeyZ,
            Modifiers::COMMAND | Modifiers::SHIFT,
        ),
    );
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), after);
}
