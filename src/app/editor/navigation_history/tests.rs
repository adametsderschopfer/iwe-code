use super::*;
use crate::{
    app::editor::Event,
    i18n::{I18n, Language},
};
use iced::futures::StreamExt;
use std::rc::Rc;

fn excerpt_text(excerpt: &crate::app::editor::definition::Excerpt) -> String {
    excerpt
        .colors
        .iter()
        .map(|(part, _)| part.as_str())
        .collect()
}

fn window_key(
    window: iced::window::Id,
    name: &str,
    code: iced::keyboard::key::Code,
    modifiers: iced::keyboard::Modifiers,
) -> Message {
    use iced::keyboard;
    let key = keyboard::Key::Character(name.into());
    Message::Shortcut(crate::app::shortcuts::Event::Key(
        window,
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            repeat: false,
            text: None,
        },
        iced::event::Status::Ignored,
    ))
}

async fn shortcut(app: &mut App, back: bool) {
    use iced::keyboard::{self, Key as KeyboardKey, key};
    let tab = app.preview().id;
    let (label, code) = if back {
        ("[", key::Code::BracketLeft)
    } else {
        ("b", key::Code::KeyB)
    };
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::from(format!("text-editor-{tab}")))
        .unwrap();
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: KeyboardKey::Character(label.into()),
        modified_key: KeyboardKey::Character(label.into()),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::COMMAND,
        repeat: false,
        text: None,
    })]);
    let command = ui
        .into_messages()
        .find(|msg| {
            matches!(
                (back, msg),
                (true, Message::Editor(Event::NavigateHistory(false)))
                    | (false, Message::Editor(Event::Definition))
            )
        })
        .expect("focused editor recognized the shortcut");
    let task = app.update(command);
    finish_reads(app, task).await;
}

fn point(app: &mut App, marker: &str, offset: usize) {
    let buffer = app.preview_mut().editor.as_mut().expect("editable fixture");
    let text = &buffer.document.text;
    let start = text
        .find(marker)
        .unwrap_or_else(|| panic!("missing {marker}"));
    let prefix = &text[..start + offset];
    buffer.content.move_to(text_editor::Cursor {
        position: text_editor::Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count(),
            column: prefix.rsplit('\n').next().unwrap().len(),
        },
        selection: None,
    });
}

#[tokio::test]
#[ignore = "requires prepared frontend fixtures, their language servers and the framework adapter"]
async fn frontend_keyboard_definitions_return_to_each_caller_and_reject_missing_symbols() {
    use crate::{i18n::Key, infrastructure::language_server::routing};
    use iced::keyboard::{self, Key as KeyboardKey, key};

    let get = |key| PathBuf::from(std::env::var_os(key).expect(key));
    let fixtures = get("IWE_LANGUAGE_PACK_FIXTURES");
    let sources = get("IWE_LANGUAGE_PACK_SOURCES");
    let packs = sources.join("packages");
    let adapter = get("IWE_LANGUAGE_ADAPTER");
    #[derive(serde::Deserialize)]
    struct Scenario {
        project: String,
        method: String,
        provider: Option<String>,
        file: String,
        marker: Option<String>,
        offset: Option<usize>,
        target: Option<String>,
        #[serde(rename = "targetLine")]
        target_line: Option<u32>,
    }
    let mut scenarios = Vec::<Scenario>::new();
    for name in ["scenarios.json", "analysis.json"] {
        let data = std::fs::read(sources.join("tests").join(name)).unwrap();
        scenarios.extend(serde_json::from_slice::<Vec<Scenario>>(&data).unwrap());
    }
    for (project, marker, missing) in [
        ("css", "var(--card-gap)", "var(--absent-gap)"),
        ("typescript", "'@/badges'", "'@/absent'"),
        (
            "typescript",
            "options: BadgeOptions",
            "options: MissingOptions",
        ),
        (
            "typescript",
            "createBadge(options)",
            "missingBadge(options)",
        ),
        ("typescript", "labelBadge(badge)", "missingLabel(badge)"),
        ("react", "<UserCard", "<UnknownCard"),
        ("next", "\"/home\"", "\"/absent-page\""),
        ("next", "\"/archive/new\"", "\"/absent-page\""),
        ("vue", "@select", "@missingEvent"),
        ("nuxt", "useGreeting()", "useAbsentFeature()"),
        ("angular", "[rank]", "[missingInput]"),
        ("svelte", "bind:value", "bind:missingValue"),
        ("sveltekit", "/people/ada", "/absent/path"),
        ("astro", "displayName={person}", "missingProp={person}"),
        ("react-native", "styles.title", "styles.missing"),
        ("expo", "styles.heading", "styles.missing"),
        ("react-native-unistyles", "styles.card", "styles.missing"),
        ("unistyles-v2", "styles.title", "styles.missing"),
    ] {
        let case = scenarios
            .iter()
            .find(|case| {
                case.project == project
                    && case.method == "definition"
                    && case.marker.as_deref() == Some(marker)
            })
            .unwrap_or_else(|| panic!("missing definition fixture for {project} {marker}"));
        let offset = case.offset.unwrap();
        let profile = case.provider.as_deref().unwrap_or(if project == "react" {
            "typescript"
        } else {
            project
        });
        let root = fixtures.join(project).canonicalize().unwrap();
        let source = root.join(&case.file);
        let target = root.join(case.target.as_ref().unwrap());
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        app.loaded = true;
        let _ = app.apply_language_packs(
            0,
            root,
            routing::load(vec![(
                packs.join(profile).join("language.json"),
                adapter.clone(),
                true,
            )])
            .map_err(|_| Key::EditorLanguageUnavailable),
        );
        let task = app.open_file(source.clone());
        finish_reads(&mut app, task).await;
        if project == "react-native-unistyles" {
            let tab = app.preview().id;
            let before = app.editor_buffer().unwrap().document.text.clone();
            let incomplete = before.replacen("'small'", "'sma'", 1);
            let _ = app.update_editor(Event::Action(tab, text_editor::Action::SelectAll));
            let _ = app.update_editor(Event::Action(
                tab,
                text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
                    incomplete,
                ))),
            ));
            point(&mut app, "'sma'", 4);
            let task = app.update_editor(Event::Complete(tab));
            finish_reads(&mut app, task).await;
            let index = app
                .editor
                .suggestions
                .as_ref()
                .unwrap()
                .items
                .iter()
                .position(|i| i["label"] == "small")
                .expect("Unistyles size variant");
            let task = app.update_editor(Event::AcceptCompletion(index));
            finish_reads(&mut app, task).await;
            assert_eq!(&app.editor_buffer().unwrap().document.text, &before);
        }
        point(&mut app, marker, offset);
        let origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        if project == "react-native-unistyles" {
            assert_eq!(app.preview().path.as_ref(), Some(&target));
            point(&mut app, "theme.colors.surface", 14);
            let token_origin = app.current_location().unwrap().position;
            shortcut(&mut app, false).await;
            let choices = &app.editor.definitions;
            assert_eq!(choices.len(), 2, "light and dark declarations");
            let declaration_lines: Vec<_> = choices.iter().map(|d| d.range.start.line).collect();
            assert!(
                choices
                    .iter()
                    .all(|choice| choice.path == target.with_file_name("theme.ts"))
            );
            for (named, code) in [
                (key::Named::ArrowDown, key::Code::ArrowDown),
                (key::Named::Enter, key::Code::Enter),
            ] {
                let mut ui = iced_test::Simulator::with_size(
                    iced::Settings::default(),
                    (1080., 720.),
                    app.view(),
                );
                ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: KeyboardKey::Named(named),
                    modified_key: KeyboardKey::Named(named),
                    physical_key: key::Physical::Code(code),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::empty(),
                    repeat: false,
                    text: None,
                })]);
                let command = ui
                    .into_messages()
                    .find(|m| {
                        matches!(
                            m,
                            Message::Editor(Event::StepDefinition(true) | Event::OpenDefinition(1))
                        )
                    })
                    .expect("theme chooser handles keyboard selection");
                let task = app.update(command);
                finish_reads(&mut app, task).await;
            }
            let buffer = app.editor_buffer().unwrap();
            assert!(
                buffer
                    .content
                    .line(buffer.content.cursor().position.line)
                    .unwrap()
                    .text
                    .contains("dark:")
            );
            let theme = buffer.document.text.clone();
            let theme_file = target.with_file_name("theme.ts");
            let tab = app.preview().id;
            let draft = format!(
                "/* unsaved theme */\n{}",
                theme.replace("#161719", "#202428")
            );
            let _ = app.update_editor(Event::Action(tab, text_editor::Action::SelectAll));
            let _ = app.update_editor(Event::Action(
                tab,
                text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(draft))),
            ));
            shortcut(&mut app, true).await;
            assert_eq!(app.current_location().unwrap().position, token_origin);
            shortcut(&mut app, false).await;
            assert_eq!(
                app.editor
                    .definitions
                    .iter()
                    .map(|d| d.range.start.line)
                    .collect::<Vec<_>>(),
                declaration_lines
                    .into_iter()
                    .map(|line| line + 1)
                    .collect::<Vec<_>>(),
                "both definitions follow the unsaved theme"
            );
            assert_eq!(std::fs::read_to_string(theme_file).unwrap(), theme.as_str());
            let _ = app.update_editor(Event::DismissDefinitions);
        }
        assert_eq!(
            app.preview().path.as_ref(),
            Some(&target),
            "{project} {marker}, choices: {:?}",
            app.editor.definitions
        );
        if let Some(line) = case.target_line {
            assert_eq!(
                app.current_location().unwrap().position.line,
                line,
                "{marker}"
            );
        }
        shortcut(&mut app, true).await;
        assert_eq!(app.preview().path.as_ref(), Some(&source), "{project}");
        assert_eq!(
            app.current_location().unwrap().position,
            origin,
            "{project}"
        );

        let tab = app.preview().id;
        let original = app.editor_buffer().unwrap().document.text.clone();
        let changed = original.replacen(marker, missing, 1);
        let _ = app.update_editor(Event::Action(tab, text_editor::Action::SelectAll));
        let _ = app.update_editor(Event::Action(
            tab,
            text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(changed))),
        ));
        point(&mut app, missing, offset);
        let missing_origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        if source == target {
            assert_eq!(app.current_location().unwrap().position, missing_origin);
        }
        assert_eq!(
            app.preview().path.as_ref(),
            Some(&source),
            "{project} {missing}"
        );
        assert!(
            app.editor.definitions.iter().all(|d| d.path != target),
            "{project} {missing}"
        );
        let _ = app.update_editor(Event::Undo(tab, false));
        assert_eq!(&app.editor_buffer().unwrap().document.text, &original);
        assert_eq!(std::fs::read_to_string(source).unwrap(), original.as_str());
        eprintln!("Verified {project}: {marker}, Back and {missing}");
    }
}

#[tokio::test]
#[ignore = "requires the Python and Svelte project fixtures, Pyright and the Svelte language server"]
async fn declaration_shortcut_finds_python_class_and_svelte_component_uses() {
    use crate::infrastructure::language_server::routing;
    let sources = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let projects = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    for (project, file, symbol, caller, used_name) in [
        ("python", "src/card.py", "Card", "src/app.py", "Card"),
        // The Svelte server uses the script tag as the component declaration.
        (
            "svelte",
            "src/UserCard.svelte",
            "script",
            "src/App.svelte",
            "UserCard",
        ),
        (
            "svelte",
            "src/UserCard.svelte",
            "displayName",
            "src/UserCard.svelte",
            "displayName",
        ),
    ] {
        let root = projects.join(project).canonicalize().unwrap();
        let source = root.join(file);
        let caller = root.join(caller);
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        app.loaded = true;
        let profiles = routing::load(vec![(
            sources.join("packages").join(project).join("language.json"),
            PathBuf::new(),
            true,
        )])
        .unwrap();
        let _ = app.apply_language_packs(0, root, Ok(profiles));
        let task = app.open_file(source.clone());
        finish_reads(&mut app, task).await;
        point(&mut app, symbol, 1);
        shortcut(&mut app, false).await;
        assert_eq!(
            app.editor.usage_symbol.as_deref(),
            Some(symbol),
            "{project}"
        );
        assert_eq!(app.preview().path.as_ref(), Some(&source));
        assert!(
            app.editor.definitions.iter().any(|item| {
                item.path == caller
                    && item.excerpt.as_ref().is_some_and(|excerpt| {
                        excerpt_text(excerpt).get(excerpt.highlight.clone()) == Some(used_name)
                    })
            }),
            "{project}: {:?}",
            app.editor.definitions
        );
    }
}

async fn finish_reads(app: &mut App, first: Task<Message>) {
    let mut tasks = vec![first];
    while let Some(task) = tasks.pop() {
        let Some(mut stream) = iced_test::runtime::task::into_stream(task) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message) = action
                && matches!(
                    message,
                    Message::FileLoaded(..)
                        | Message::FilePrepared(..)
                        | Message::FileFacts(..)
                        | Message::ImageLoaded(..)
                        | Message::EditorFileRead(..)
                        | Message::Editor(
                            Event::DefinitionPage(..)
                                | Event::SessionResult(..)
                                | Event::Documentation(..)
                        )
                )
            {
                tasks.push(app.update(message));
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires the official TypeScript pack and typescript-language-server"]
async fn definition_shortcut_on_declaration_lists_import_jsx_and_reexport() {
    use crate::{i18n::Key, infrastructure::language_server::routing};
    use iced::keyboard::{self, key};

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let feature = root.join("feature");
    std::fs::create_dir(&feature).unwrap();
    std::fs::write(root.join("tsconfig.json"),
        r#"{"compilerOptions":{"jsx":"preserve","module":"esnext","moduleResolution":"bundler","baseUrl":".","paths":{"@feature":["feature"]}}}"#).unwrap();
    let declaration = feature.join("login.tsx");
    let barrel = feature.join("index.ts");
    let page = root.join("page.tsx");
    std::fs::write(&declaration, "export const Login = () => <header />;\nexport class Solo {}\nnew Solo();\nexport class Unused {}\n").unwrap();
    std::fs::write(&barrel, "export { Login } from './login';\n").unwrap();
    std::fs::write(
        &page,
        "import { Login } from '@feature';\nexport const Page = () => <Login />;\n",
    )
    .unwrap();
    std::fs::write(
        root.join("unrelated.ts"),
        "export const Login = 'other';\nconsole.log(Login);\n",
    )
    .unwrap();
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let profiles = routing::load(vec![(
        packages.join("packages/typescript/language.json"),
        PathBuf::new(),
        true,
    )])
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(0, root, Ok(profiles));
    let task = app.open_file(page.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "<Login", 3);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&declaration));
    let origin = app.current_location().unwrap().position;
    point(&mut app, "const Login", 9);
    let name = app.current_location().unwrap().position;
    shortcut(&mut app, false).await;
    assert_eq!(app.editor.usage_symbol.as_deref(), Some("Login"));
    assert_eq!(app.current_location().unwrap().position, name);
    let import = app.editor.definitions[1].excerpt.as_ref().unwrap();
    for source_part in ["import", "@feature"] {
        assert!(
            import
                .colors
                .iter()
                .any(|(part, tone)| part.contains(source_part)
                    && *tone != crate::ui::theme::syntax::TEXT),
            "missing syntax color for {source_part} in {:?}",
            import.colors
        );
    }
    let rows: Vec<_> = app
        .editor
        .definitions
        .iter()
        .map(|result| {
            let excerpt = result.excerpt.as_ref().unwrap();
            let text = excerpt_text(excerpt);
            assert_eq!(&text[excerpt.highlight.clone()], "Login");
            (&result.path, result.range.start.line, text)
        })
        .collect();
    assert_eq!(
        rows,
        [
            (&barrel, 0, "export { Login } from './login';".to_owned()),
            (&page, 0, "import { Login } from '@feature';".to_owned()),
            (&page, 1, "export const Page = () => <Login />;".to_owned()),
        ]
    );
    for (named, code) in [
        (key::Named::ArrowDown, key::Code::ArrowDown),
        (key::Named::ArrowDown, key::Code::ArrowDown),
        (key::Named::Enter, key::Code::Enter),
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            repeat: false,
            text: None,
        })]);
        let event = ui
            .into_messages()
            .find(|event| {
                matches!(
                    event,
                    Message::Editor(Event::StepDefinition(true) | Event::OpenDefinition(2))
                )
            })
            .unwrap();
        let task = app.update(event);
        finish_reads(&mut app, task).await;
    }
    assert_eq!(app.preview().path.as_ref(), Some(&page));
    assert_eq!(app.current_location().unwrap().position.line, 1);
    shortcut(&mut app, true).await;
    assert_eq!(app.preview().path.as_ref(), Some(&declaration));
    assert_eq!(app.current_location().unwrap().position, name);
    assert_eq!(origin.line, name.line);
    point(&mut app, "class Solo", 8);
    shortcut(&mut app, false).await;
    assert_eq!(app.editor.usage_symbol.as_deref(), Some("Solo"));
    assert_eq!(app.editor.definitions.len(), 1);
    assert_eq!(app.editor.definitions[0].range.start.line, 2);
    let _ = app.update_editor(Event::DismissDefinitions);
    point(&mut app, "class Unused", 8);
    shortcut(&mut app, false).await;
    assert!(app.editor.definitions.is_empty());
    assert_eq!(
        app.notifications.items.back().unwrap().message,
        Key::EditorNoUsages
    );
}

#[tokio::test]
async fn asset_shortcut_opens_files_and_restores_the_callers_caret() {
    use iced::keyboard::{Modifiers, key::Code};
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let page = root.join("page.tsx");
    let photo = root.join("photo.png");
    let font = root.join("font.woff2");
    let guide = root.join("guide.md");
    let logo = root.join("public/logo.svg");
    std::fs::create_dir(root.join("public")).unwrap();
    image::RgbaImage::new(2, 3).save(&photo).unwrap();
    std::fs::write(&font, b"wOF2\0\0").unwrap();
    std::fs::write(&guide, "# Guide\n").unwrap();
    std::fs::write(
        &logo,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="3"><path d="M0 0"/></svg>"#,
    )
    .unwrap();
    std::fs::write(
        &page,
        concat!(
            "import photo from './photo.png';\n",
            "import './font.woff2';\n",
            "const logo = <img src=\"/logo.svg\"/>;\n",
            "const guide = <a href=\"./guide.md\">Guide</a>;\n",
            "const missing = <img src=\"/absent.svg\"/>;\n",
        ),
    )
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Work".into(), vec![root]);
    app.workspace.preferences.markdown_view_mode = MarkdownViewMode::Preview;
    app.loaded = true;
    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    let task = app.open_file(page.clone());
    finish_reads(&mut app, task).await;
    let page_tab = app.preview().id;
    for (marker, target) in [
        ("./photo.png", &photo),
        ("/logo.svg", &logo),
        ("./font.woff2", &font),
        ("./guide.md", &guide),
    ] {
        point(&mut app, marker, 3);
        let origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        assert_eq!(app.preview().path.as_ref(), Some(target));
        if target == &font {
            assert_eq!(app.preview().error, Some(Failure::Binary));
        } else if target == &guide {
            assert_eq!(app.markdown_view_mode(), Some(MarkdownViewMode::Preview));
        } else {
            assert!(app.preview().image.is_some());
        }
        let svg_caret = if target == &logo {
            let task = app.update(Message::ToggleSvgSource(app.preview().id));
            finish_reads(&mut app, task).await;
            point(&mut app, "<path", 4);
            let caret = app.current_location().unwrap().position;
            let task = app.update(Message::ToggleSvgSource(app.preview().id));
            finish_reads(&mut app, task).await;
            Some(caret)
        } else {
            None
        };
        let back = window_key(window, "[", Code::BracketLeft, Modifiers::COMMAND);
        let task = app.update(back.clone());
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().id, page_tab);
        assert_eq!(app.current_location().unwrap().position, origin);
        let forward = window_key(window, "]", Code::BracketRight, Modifiers::COMMAND);
        let task = app.update(forward);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(target));
        if let Some(caret) = svg_caret {
            assert!(app.preview().image.is_some());
            let task = app.update(Message::ToggleSvgSource(app.preview().id));
            finish_reads(&mut app, task).await;
            assert_eq!(app.current_location().unwrap().position, caret);
        }
        let task = app.update(back);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().id, page_tab);
        assert_eq!(app.current_location().unwrap().position, origin);
    }
    point(&mut app, "/absent.svg", 3);
    let origin = app.current_location().unwrap().position;
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().id, page_tab);
    assert_eq!(app.current_location().unwrap().position, origin);
}

#[tokio::test]
async fn jump_outside_project_to_second_page_then_image_and_restore_both_positions() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let source = root.join("app.ts");
    std::fs::write(&source, "externalType\n").unwrap();
    let target = store.path().canonicalize().unwrap().join("external.d.ts");
    std::fs::write(
        &target,
        format!(
            "{}\t🌱export type Leaf = string;\n{}",
            "// type\n".repeat(4096),
            "// another type declaration\n".repeat(20480)
        ),
    )
    .unwrap();
    let image = root.join("leaf.png");
    image::RgbaImage::new(1, 1).save(&image).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Work".into(), vec![root]);
    app.loaded = true;
    let first = app.open_file(source.clone());
    finish_reads(&mut app, first).await;
    let start_id = app.preview().id;
    let location = Position {
        line: 4096,
        character: 3,
    };
    let definition = |path, position| Definition {
        excerpt: None,
        path,
        range: crate::domain::language::Range {
            start: position,
            end: position,
        },
        context: None,
    };
    let jump = app.jump_to_definition(definition(target.clone(), location));
    finish_reads(&mut app, jump).await;
    assert_eq!(app.preview().path.as_ref(), Some(&target));
    assert_eq!(app.current_location().unwrap().position, location);
    let target_id = app.preview().id;
    let page = app.preview().document.as_ref().unwrap().page.unwrap();
    assert_eq!(page.cursor.line, 4097);
    app.preview_mut().scroll_x = 50.;
    let jump = app.jump_to_definition(definition(
        image.clone(),
        Position {
            line: 0,
            character: 0,
        },
    ));
    finish_reads(&mut app, jump).await;
    assert!(app.preview().image.is_some());
    let image_id = app.preview().id;
    let back = app.navigate_history(false);
    finish_reads(&mut app, back).await;
    assert_eq!(app.preview().id, target_id);
    assert_eq!(app.current_location().unwrap().position, location);
    assert_eq!(app.preview().scroll_x, 50.);
    let back = app.navigate_history(false);
    finish_reads(&mut app, back).await;
    assert_eq!(app.preview().id, start_id);
    let forward = app.navigate_history(true);
    finish_reads(&mut app, forward).await;
    assert_eq!(app.preview().id, target_id);
    assert_eq!(app.current_location().unwrap().position, location);
    let forward = app.navigate_history(true);
    finish_reads(&mut app, forward).await;
    assert_eq!(app.preview().id, image_id);
}

#[tokio::test]
#[ignore = "requires the Next.js fixture, its dependencies and typescript-language-server"]
async fn next_script_opens_package_documentation_dom_declaration_and_history() {
    use crate::{app::editor::documentation, i18n::Key, infrastructure::language_server::routing};

    let fixture = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let root = fixture.join("next").canonicalize().unwrap();
    let sources = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(
        0,
        root.clone(),
        routing::load(vec![(
            sources.join("packages/typescript/language.json"),
            PathBuf::new(),
            true,
        )])
        .map_err(|_| Key::EditorLanguageUnavailable),
    );
    let task = app.open_file(root.join("components/Resources.tsx"));
    finish_reads(&mut app, task).await;
    fn point(app: &mut App, word: &str) {
        let buffer = app.preview_mut().editor.as_mut().unwrap();
        let (line, text) = buffer
            .document
            .text
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains(word))
            .unwrap();
        let column = text.find(word).unwrap() + usize::from(word.len() > 1);
        buffer.content.move_to(text_editor::Cursor {
            position: text_editor::Position { line, column },
            selection: None,
        });
    }
    point(&mut app, "next/script");
    let origin = app.current_location().unwrap().position;
    for (word, destination) in [
        ("next/script", "next/script.d.ts"),
        ("./dist/client/script", "dist/client/script.d.ts"),
    ] {
        point(&mut app, word);
        let task = app.update_editor(Event::Definition);
        finish_reads(&mut app, task).await;
        assert!(
            app.preview().path.as_ref().unwrap().ends_with(destination),
            "expected {destination}, opened {:?}",
            app.preview().path
        );
    }
    point(&mut app, "Props = ScriptProps");
    let task = app.update_editor(Event::Documentation(documentation::Event::AtCaret));
    finish_reads(&mut app, task).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|request| request.card.as_ref())
        .expect("documentation in external declaration");
    assert_eq!(card.title, "Props");
    let mut rendered = String::new();
    for body in &card.blocks {
        match body {
            documentation::Body::Plain(text) | documentation::Body::Code { source: text, .. } => {
                rendered.push_str(text)
            }
            documentation::Body::Markdown(items) => {
                for item in items {
                    match item {
                        iced::widget::markdown::Item::CodeBlock { code, .. } => {
                            rendered.push_str(code)
                        }
                        iced::widget::markdown::Item::Paragraph(text) => {
                            for span in text.spans(iced::Theme::Dark.into()).iter() {
                                rendered.push_str(&span.text);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    assert!(rendered.to_lowercase().contains("deprecated"), "{rendered}");
    assert!(rendered.contains("ScriptProps"), "{rendered}");
    let _ = app.update_editor(Event::Documentation(documentation::Event::Close));
    point(&mut app, "HTMLScriptElement");
    let task = app.update_editor(Event::Definition);
    finish_reads(&mut app, task).await;
    if !app.editor.definitions.is_empty() {
        let index = app
            .editor
            .definitions
            .iter()
            .position(|location| location.path.ends_with("lib.dom.d.ts"))
            .expect("DOM declaration in the chooser");
        let task = app.update_editor(Event::OpenDefinition(index));
        finish_reads(&mut app, task).await;
    }
    assert!(
        app.preview()
            .path
            .as_ref()
            .unwrap()
            .ends_with("lib.dom.d.ts"),
        "opened {:?}",
        app.preview().path
    );
    let position = app.current_location().unwrap().position;
    assert!(position.line > 4096);
    let document = app.preview().document.as_ref().unwrap();
    let row = document
        .paged_line_index(position.line as usize + 1)
        .unwrap();
    assert!(document.source_lines[row].contains("HTMLScriptElement"));
    use crate::ui::code::selection::{Action, Lane, Position as Point};
    let byte = document.source_lines[row].rfind("HTMLElement").unwrap() + 2;
    let id = app.preview().id;
    let _ = app.update(Message::CodeSelection(
        id,
        Action::Start(Lane::Unified, Point { row, byte }),
    ));
    let _ = app.update(Message::CodeSelection(id, Action::End));
    let inheritance = app.current_location().unwrap().position;
    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    let task = app.update(window_key(
        window,
        "q",
        iced::keyboard::key::Code::KeyQ,
        iced::keyboard::Modifiers::CTRL,
    ));
    finish_reads(&mut app, task).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|request| request.card.as_ref())
        .expect("documentation from the clicked symbol on a page");
    assert_eq!(card.title, "HTMLElement");
    let _ = app.update_editor(Event::Documentation(documentation::Event::Close));
    let task = app.update(window_key(
        window,
        "b",
        iced::keyboard::key::Code::KeyB,
        iced::keyboard::Modifiers::COMMAND,
    ));
    finish_reads(&mut app, task).await;
    if !app.editor.definitions.is_empty() {
        let index = app
            .editor
            .definitions
            .iter()
            .position(|d| {
                d.path.ends_with("lib.dom.d.ts") && d.range.start.line != inheritance.line
            })
            .unwrap();
        let task = app.update_editor(Event::OpenDefinition(index));
        finish_reads(&mut app, task).await;
    }
    let nested = app.current_location().unwrap().position;
    assert_ne!(nested.line, inheritance.line);
    let page = app.preview().document.as_ref().unwrap();
    let nested_row = page.paged_line_index(nested.line as usize + 1).unwrap();
    assert!(page.source_lines[nested_row].contains("HTMLElement"));
    let back = app.navigate_history(false);
    finish_reads(&mut app, back).await;
    assert_eq!(app.current_location().unwrap().position, inheritance);
    let forward = app.navigate_history(true);
    finish_reads(&mut app, forward).await;
    assert_eq!(app.current_location().unwrap().position, nested);
    for _ in 0..4 {
        let task = app.navigate_history(false);
        finish_reads(&mut app, task).await;
    }
    assert!(
        app.preview()
            .path
            .as_ref()
            .unwrap()
            .ends_with("components/Resources.tsx")
    );
    assert_eq!(app.current_location().unwrap().position, origin);
}

#[tokio::test]
#[ignore = "requires the prepared two-version pnpm workspace and TypeScript Language Server"]
async fn pnpm_workspace_opens_the_dependency_installed_for_each_importer() {
    use crate::{i18n::Key, infrastructure::language_server::routing};

    let fixture = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let root = fixture.join("pnpm-versions").canonicalize().unwrap();
    let sources = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(
        0,
        root.clone(),
        routing::load(vec![(
            sources.join("packages/typescript/language.json"),
            PathBuf::new(),
            true,
        )])
        .map_err(|_| Key::EditorLanguageUnavailable),
    );
    let mut resolved = Vec::new();
    for (name, version) in [("first", "14.2.31"), ("second", "15.3.1")] {
        let dir = root.join("apps").join(name);
        let package = dir.join("node_modules/next");
        assert!(
            std::fs::symlink_metadata(&package)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let installed: serde_json::Value =
            serde_json::from_slice(&std::fs::read(package.join("package.json")).unwrap()).unwrap();
        assert_eq!(installed["version"], version);
        let app_path = dir.join("App.tsx");
        let task = app.open_file(app_path.clone());
        finish_reads(&mut app, task).await;
        let editor = app.preview_mut().editor.as_mut().unwrap();
        let import = editor.document.text.find("next/script").unwrap() + 2;
        editor.content.move_to(text_editor::Cursor {
            position: text_editor::Position {
                line: 0,
                column: import,
            },
            selection: None,
        });
        let origin = app.current_location().unwrap().position;
        let expected = package.join("script.d.ts").canonicalize().unwrap();
        for _ in 0..15 {
            let task = app.update_editor(Event::Definition);
            finish_reads(&mut app, task).await;
            if app
                .preview()
                .path
                .as_deref()
                .and_then(|f| f.canonicalize().ok())
                .as_ref()
                == Some(&expected)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert_eq!(
            app.preview().path.as_ref().unwrap().canonicalize().unwrap(),
            expected
        );
        assert!(app.preview().file_facts.dependency);
        assert!(expected.components().any(|p| p.as_os_str() == ".pnpm"));
        resolved.push(expected);
        let task = app.navigate_history(false);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&app_path));
        assert_eq!(app.current_location().unwrap().position, origin);
    }
    assert_ne!(resolved[0], resolved[1]);
}

#[tokio::test]
async fn source_status_exposes_independent_labels_in_the_active_tab() {
    use crate::domain::changes::Worktree;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let package = root.join("node_modules/pkg/entry.d.ts");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    std::fs::write(&package, "// @generated\nexport type Tone = string;").unwrap();
    let original = std::fs::metadata(&package).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&package, readonly).unwrap();
    let authored = root.join("local.ts");
    std::fs::write(&authored, "export const tone = 'quiet';").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let mut git = Worktree::default();
    git.ignored.insert(root.join("node_modules"));
    git.ignored.insert(authored.clone());
    app.changes.status = std::sync::Arc::new(git);
    for (path, label) in [
        (
            &package,
            "Dependency · Generated file · Ignored by Git · Read-only file",
        ),
        (&authored, "Ignored by Git"),
    ] {
        let task = app.open_file(path.clone());
        finish_reads(&mut app, task).await;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 850.), app.view());
        assert!(ui.find(label).is_ok(), "missing {label}");
    }
    std::fs::set_permissions(&package, original).unwrap();
}
