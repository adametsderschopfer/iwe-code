use super::*;
use serde_json::json;

#[test]
fn resolves_unicode_symbols_at_character_boundaries() {
    assert_eq!(symbol_at("let имя = 2", 6, false), Some("имя"));
    assert_eq!(symbol_at("x + y", 2, false), None);
    assert_eq!(symbol_at("имя", 1, false), None);
    assert_eq!(
        symbol_at("var(--ui-primary)", 12, true),
        Some("--ui-primary")
    );
    assert_eq!(
        symbol_at("styles['button-primary']", 15, false),
        Some("button-primary")
    );
    assert_eq!(symbol_at("left-right", 8, false), Some("right"));
}

#[test]
fn rename_validates_every_file_before_changing_the_buffer() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.py");
    std::fs::write(&path, "x = 1").unwrap();
    let uri = url::Url::from_file_path(&path).unwrap().to_string();
    let change = json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"newText":"count"});
    let local = json!({"changes":{uri.clone():[change.clone()]}});
    let prepare = |changes: &serde_json::Value| {
        workspace_edits::prepare(root.path(), &Default::default(), changes, "x")
    };
    assert_eq!(
        prepare(&local).unwrap().files[0].after.as_str(),
        "count = 1"
    );
    let external = json!({"changes":{uri:[change.clone()],"file:///other":[change]}});
    assert_eq!(
        prepare(&external).unwrap_err(),
        crate::infrastructure::editor::Error::Access
    );
}

#[tokio::test]
#[ignore = "requires an installed Pyright language server"]
async fn live_symbol_references_and_rename_use_the_python_server() {
    use crate::infrastructure::language_server::service::{Query, Service};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = root.join("example.py");
    let text = "def sample():\n    count = 1\n    return count + count\n";
    std::fs::write(&path, text).unwrap();
    let mut service = Service::default();
    let pos = language::Position {
        line: 1,
        character: 6,
    };
    let usages = service
        .request(&root, &path, text, pos, "textDocument/references")
        .await
        .unwrap();
    let locations = usages.as_array().unwrap();
    assert_eq!(
        locations
            .iter()
            .filter(|location| location["range"]["start"]["line"] == 2)
            .count(),
        2
    );
    let edits = service
        .request(&root, &path, text, pos, Query::Rename("amount"))
        .await
        .unwrap();
    assert_eq!(
        workspace_edits::prepare(&root, &Default::default(), &edits, "count")
            .unwrap()
            .files[0]
            .after
            .as_str(),
        text.replace("count", "amount")
    );
}

#[tokio::test]
#[ignore = "requires the prepared CSS Modules fixture and TypeScript language server"]
async fn css_module_rename_preview_updates_both_files_and_undoes_the_group() {
    use crate::{
        app::editor::{Event as EditorEvent, menu},
        i18n::{I18n, Language},
        infrastructure::language_server::{routing, service::Service},
    };
    use iced::futures::StreamExt;
    use std::{fs, path::PathBuf, rc::Rc};
    let source =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap()).join("css-modules");
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    for file in [
        "Button.tsx",
        "Button.module.css",
        "Other.module.css",
        "package.json",
        "tsconfig.json",
    ] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        source.join("node_modules").canonicalize().unwrap(),
        root.join("node_modules"),
    )
    .unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(
        source.join("node_modules").canonicalize().unwrap(),
        root.join("node_modules"),
    )
    .unwrap();

    let profiles = Arc::new(
        routing::load(vec![(
            packages.join("packages/css-modules/language.json"),
            PathBuf::new(),
            true,
        )])
        .unwrap(),
    );
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("rename".to_owned(), vec![root.clone()]);
    app.loaded = true;
    app.editor.packs = profiles.clone();
    app.editor.languages = Arc::new(tokio::sync::Mutex::new(Service::with_packs(profiles, None)));
    let ts = root.join("Button.tsx");
    let css = root.join("Button.module.css");
    let original = fs::read_to_string(&ts).unwrap();
    let styles = fs::read_to_string(&css).unwrap();
    let unrelated = fs::read_to_string(root.join("Other.module.css")).unwrap();
    let _ = app.open_file(ts.clone());
    let tab = app.preview().id;
    let _ = app.finish_preview(
        tab,
        Ok(crate::ui::code::Document::new(original.clone(), "tsx")),
    );
    let completions = app
        .editor
        .languages
        .lock()
        .await
        .request(
            &root,
            &ts,
            &original,
            crate::domain::language::Position {
                line: 2,
                character: original.lines().nth(2).unwrap().find("button").unwrap() as u32,
            },
            "textDocument/completion",
        )
        .await
        .unwrap();
    let items = completions
        .as_array()
        .or_else(|| completions["items"].as_array())
        .unwrap();
    assert!(items.iter().any(|item| item["label"] == "button"));
    assert!(items.iter().all(|item| item["label"] != "other"));
    let _ = app.update_editor(EditorEvent::Menu(menu::Event::Open(
        tab,
        iced::Point::ORIGIN,
        Some(Position {
            line: 2,
            column: 31,
        }),
    )));
    let _ = app.update_editor(EditorEvent::Menu(menu::Event::Choose(Action::Rename)));
    assert_eq!(app.editor.rename.as_ref().unwrap().symbol, "button");
    let _ = app.update_editor(EditorEvent::Menu(menu::Event::RenameInput(
        "control".into(),
    )));
    async fn finish(app: &mut App, task: Task<Message>) {
        let mut stream = iced_test::runtime::task::into_stream(task).unwrap();
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
    }
    let request = app.update_editor(EditorEvent::Menu(menu::Event::RenameSubmit));
    finish(&mut app, request).await;
    let plan = app.editor.renames.preview.as_ref().unwrap();
    assert_eq!(plan.files.len(), 2);
    assert_eq!(plan.files.iter().map(|f| f.changes.len()).sum::<usize>(), 3);
    assert_eq!(fs::read_to_string(&css).unwrap(), styles);
    let apply = app.update_editor(EditorEvent::Menu(menu::Event::ApplyRename));
    finish(&mut app, apply).await;
    assert_eq!(
        fs::read_to_string(&ts).unwrap(),
        original.replacen("styles.button", "styles.control", 1)
    );
    assert_eq!(
        fs::read_to_string(&css).unwrap(),
        styles
            .replacen(".button {", ".control {", 1)
            .replace("composes: button", "composes: control")
    );
    assert!(!app.editor_buffer().unwrap().document.dirty());
    let undo = app.update_editor(EditorEvent::Undo(tab, false));
    finish(&mut app, undo).await;
    assert_eq!(fs::read_to_string(&ts).unwrap(), original);
    assert_eq!(fs::read_to_string(&css).unwrap(), styles);
    let redo = app.update_editor(EditorEvent::Undo(tab, true));
    finish(&mut app, redo).await;
    assert!(fs::read_to_string(&ts).unwrap().contains("styles.control"));
    assert_eq!(
        fs::read_to_string(root.join("Other.module.css")).unwrap(),
        unrelated
    );
}

#[tokio::test]
#[ignore = "requires the official language profiles and their external servers"]
async fn language_project_rename_previews_applies_undoes_and_redoes_both_files() {
    use crate::{
        app::editor::Event as EditorEvent,
        i18n::{I18n, Language},
        infrastructure::language_server::routing,
    };
    use iced::futures::StreamExt;
    use std::{fs, path::PathBuf, rc::Rc};

    async fn drive(app: &mut App, task: Task<Message>) {
        let Some(mut stream) = iced_test::runtime::task::into_stream(task) else {
            return;
        };
        while let Some(iced_action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message) = iced_action {
                let _ = app.update(message);
            }
        }
    }
    let packages =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap()).join("packages");
    for (id, manifest, config, source, definition, caller, usage) in [
        (
            "typescript",
            "tsconfig.json",
            "{}",
            "label.ts",
            "export function describeBadge() { return 'ok'; }",
            "index.ts",
            "import { describeBadge } from './label';\ndescribeBadge();",
        ),
        (
            "typescript",
            "jsconfig.json",
            r#"{"compilerOptions":{"checkJs":true}}"#,
            "label.js",
            "export function describeBadge() { return 'ok'; }",
            "index.js",
            "import { describeBadge } from './label.js';\ndescribeBadge();",
        ),
        (
            "rust",
            "Cargo.toml",
            "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n",
            "src/label.rs",
            "pub fn describe_badge() {}",
            "src/lib.rs",
            "mod label;\npub fn render() { label::describe_badge(); }",
        ),
        (
            "go",
            "go.mod",
            "module example.test/badges\n\ngo 1.22\n",
            "label.go",
            "package badges\nfunc DescribeBadge() string { return \"ok\" }",
            "caller.go",
            "package badges\nfunc Render() string { return DescribeBadge() }",
        ),
        (
            "php",
            "composer.json",
            r#"{"name":"fixture/labels","autoload":{"psr-4":{"Fixture\\":"src/"}}}"#,
            "src/Label.php",
            "<?php namespace Fixture;\nfinal class Label { public function describeBadge(): string { return 'ok'; } }",
            "src/Client.php",
            "<?php namespace Fixture;\nfinal class Client { public function render(Label $label): string { return $label->describeBadge(); } }",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let file = root.join(source);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(root.join(manifest), config).unwrap();
        fs::write(&file, definition).unwrap();
        fs::write(root.join(caller), usage).unwrap();
        let old = match id {
            "rust" => "describe_badge",
            "go" => "DescribeBadge",
            _ => "describeBadge",
        };
        let new = match id {
            "rust" => "format_badge",
            "go" => "FormatBadge",
            _ => "formatBadge",
        };
        let mut names = vec![id];
        if id == "php" {
            assert!(
                std::process::Command::new("composer")
                    .args([
                        "dump-autoload",
                        "--no-scripts",
                        "--no-plugins",
                        "--no-interaction"
                    ])
                    .current_dir(&root)
                    .status()
                    .unwrap()
                    .success()
            );
            names.push("phpactor");
        }
        let profiles = routing::load(
            names
                .iter()
                .map(|id| {
                    (
                        packages.join(id).join("language.json"),
                        PathBuf::new(),
                        true,
                    )
                })
                .collect(),
        )
        .unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Rename".into(), vec![root.clone()]);
        app.loaded = true;
        let _ = app.apply_language_packs(0, root.clone(), Ok(profiles));
        let _ = app.open_file(file.clone());
        let tab = app.preview().id;
        let _ = app.finish_preview(
            tab,
            Ok(crate::ui::code::Document::new(
                definition.to_owned(),
                file.extension().unwrap().to_str().unwrap(),
            )),
        );
        let prefix = &definition[..definition.find(old).unwrap()];
        let _ = app.update_editor(EditorEvent::Menu(Event::Open(
            tab,
            iced::Point::ORIGIN,
            Some(Position {
                line: prefix.matches('\n').count(),
                column: prefix.rsplit('\n').next().unwrap().len() + 1,
            }),
        )));
        let _ = app.update_editor(EditorEvent::Menu(Event::Choose(Action::Rename)));
        assert_eq!(app.editor.rename.as_ref().unwrap().symbol, old, "{source}");
        let _ = app.update_editor(EditorEvent::Menu(Event::RenameInput(new.into())));
        let submit = app.update_editor(EditorEvent::Menu(Event::RenameSubmit));
        drive(&mut app, submit).await;
        let plan = app
            .editor
            .renames
            .preview
            .as_ref()
            .unwrap_or_else(|| panic!("{source}: missing rename preview"));
        assert_eq!(plan.files.len(), 2, "{source}: {plan:?}");
        for file in &plan.files {
            for change in &file.changes {
                assert_eq!(&file.before[change.before.clone()], old);
                assert_eq!(&file.after[change.after.clone()], new);
            }
        }
        let caller_index = plan
            .files
            .iter()
            .position(|f| f.path == root.join(caller))
            .unwrap();
        let count = plan.files[caller_index].changes.len();
        let click = |app: &App, label: String| {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            ui.click(label).unwrap();
            ui.into_messages()
                .find(|m| matches!(m, Message::Editor(EditorEvent::Menu(Event::Review(..)))))
                .unwrap()
        };
        let relative = plan.files[caller_index].path.strip_prefix(&root).unwrap();
        let choose = click(&app, format!("{}  ({count})", relative.display()));
        let _ = app.update(choose);
        assert_eq!(app.editor.renames.review.file, caller_index);
        if count > 1 {
            let next = click(&app, app.i18n.text(Key::FindNext));
            let _ = app.update(next);
            assert_eq!(app.editor.renames.review.change, 1);
        }
        assert_eq!(fs::read_to_string(root.join(caller)).unwrap(), usage);
        let apply = app.update_editor(EditorEvent::Menu(Event::ApplyRename));
        drive(&mut app, apply).await;
        for (redo, before, after) in [(false, new, old), (true, old, new)] {
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                definition.replace(old, before)
            );
            assert_eq!(
                fs::read_to_string(root.join(caller)).unwrap(),
                usage.replace(old, before)
            );
            let action = app.update_editor(EditorEvent::Undo(tab, redo));
            drive(&mut app, action).await;
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                definition.replace(old, after)
            );
            assert_eq!(
                fs::read_to_string(root.join(caller)).unwrap(),
                usage.replace(old, after)
            );
        }
        eprintln!("{source}: preview, apply, undo, redo across two files");
    }
}
