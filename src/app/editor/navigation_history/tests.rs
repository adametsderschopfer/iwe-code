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
async fn closed_and_replaced_call_hierarchies_discard_late_replies() {
    use crate::app::editor::hierarchy::{Event as Calls, message};
    use crate::i18n::Key;
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let file = root.join("source.ts");
    std::fs::write(&file, "function bridge() {}").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Calls".into(), vec![root]);
    app.loaded = true;
    let task = app.open_file(file);
    finish_reads(&mut app, task).await;
    point(&mut app, "bridge", 2);
    let _ = app.update(message(Calls::Start));
    let old = app.editor.hierarchy_revision;
    let _ = app.update(message(Calls::Close));
    let _ = app.update(message(Calls::Prepared(old, Ok(None))));
    assert!(app.editor.hierarchy.is_none());
    let _ = app.update(message(Calls::Start));
    let _ = app.update(message(Calls::Loaded(old, Ok(vec![]))));
    assert_eq!(
        app.editor.hierarchy.as_ref().unwrap().status,
        Some(Key::Loading)
    );
    let tab = app.preview().id;
    let _ = app.update_editor(Event::Action(
        tab,
        text_editor::Action::Edit(text_editor::Edit::Enter),
    ));
    let revision = app.editor.hierarchy_revision;
    let _ = app.update(message(Calls::Prepared(revision, Ok(None))));
    assert!(app.editor.hierarchy.is_none());
}

#[tokio::test]
#[ignore = "requires installed TypeScript, Rust, Go and PHP packages and their language servers"]
async fn installed_packages_browse_callers_callees_and_open_the_second_call() {
    use crate::{
        app::editor::hierarchy::{Event as Calls, message},
        i18n::Key,
        infrastructure::language_server::service::hierarchy::Direction,
    };
    use iced::keyboard::{self, key};
    for (package, file, manifest, files, marker) in [
        (
            "typescript",
            "caller.ts",
            ("tsconfig.json", "{}"),
            vec![
                ("leaf.ts", "export function leaf() {}"),
                (
                    "caller.ts",
                    "import { leaf } from './leaf';\nexport function bridge() {\n  leaf();\n  /* 🌍 */ leaf();\n}\nexport function entry() { bridge(); }",
                ),
            ],
            "function bridge",
        ),
        (
            "typescript",
            "caller.js",
            ("jsconfig.json", "{}"),
            vec![
                ("leaf.js", "export function leaf() {}"),
                (
                    "caller.js",
                    "import { leaf } from './leaf.js';\nexport function bridge() {\n  leaf();\n  /* 🌍 */ leaf();\n}\nexport function entry() { bridge(); }",
                ),
            ],
            "function bridge",
        ),
        (
            "go",
            "caller.go",
            ("go.mod", "module example.test/calls\n\ngo 1.23\n"),
            vec![
                ("leaf.go", "package calls\nfunc leaf() {}"),
                (
                    "caller.go",
                    "package calls\nfunc bridge() {\n  leaf()\n  /* 🌍 */ leaf()\n}\nfunc entry() { bridge() }",
                ),
            ],
            "func bridge",
        ),
        (
            "rust",
            "src/lib.rs",
            (
                "Cargo.toml",
                "[package]\nname='calls'\nversion='0.1.0'\nedition='2021'\n",
            ),
            vec![
                ("src/dependency.rs", "pub fn leaf() {}"),
                (
                    "src/lib.rs",
                    "mod dependency; use dependency::leaf;\npub fn bridge() {\n  leaf();\n  /* 🌍 */ leaf();\n}\npub fn entry() { bridge(); }",
                ),
            ],
            "fn bridge",
        ),
        (
            "phpantom",
            "caller.php",
            ("composer.json", "{}"),
            vec![
                ("leaf.php", "<?php\nfunction leaf() {}"),
                (
                    "caller.php",
                    "<?php require_once __DIR__ . '/leaf.php';\nfunction bridge() {\n  leaf();\n  /* 🌍 */ leaf();\n}\nfunction entry() { bridge(); }",
                ),
            ],
            "function bridge",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        for (name, source) in files.into_iter().chain([manifest]) {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Calls".into(), vec![root.clone()]);
        app.loaded = true;
        let task = app.refresh_language_packs();
        finish_reads(&mut app, task).await;
        assert!(
            app.editor
                .packs
                .iter()
                .any(|p| p.enabled && p.profile.id == package)
        );
        let source = root.join(file);
        let task = app.open_file(source.clone());
        finish_reads(&mut app, task).await;
        point(&mut app, marker, marker.len() - 2);
        let origin = app.current_location().unwrap();
        let tab = app.preview().id;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::from(format!("text-editor-{tab}")))
            .unwrap();
        let key = keyboard::Key::Character("h".into());
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(key::Code::KeyH),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT,
            repeat: false,
            text: None,
        })]);
        let command = ui
            .into_messages()
            .find(|msg| matches!(msg, Message::Editor(Event::Hierarchy(Calls::Start))))
            .expect("focused editor shortcut");
        let task = app.update(command);
        finish_reads(&mut app, task).await;
        for _ in 0..2 {
            if app.editor.hierarchy.as_ref().unwrap().status != Some(Key::EditorAnalysisPending) {
                break;
            }
            let task = app.update(message(Calls::Start));
            finish_reads(&mut app, task).await;
        }
        assert!(
            iced_test::Simulator::with_size(iced::Settings::default(), (900., 640.), app.view())
                .find(iced::widget::Id::from("editor-call-hierarchy"))
                .is_ok(),
            "{file}"
        );
        let browser = app.editor.hierarchy.as_ref().unwrap();
        assert_eq!(browser.status, None, "initial request in {file}");
        assert_eq!(browser.rows.len(), 1, "{file}: {:?}", browser.rows);
        assert!(browser.rows[0].name.contains("entry"));
        assert_eq!(browser.rows[0].sites[0].start.line, 5);
        for (event, expected) in [
            (Calls::Explore(0), Some(Key::HierarchyNoCallers)),
            (Calls::Back, None),
            (Calls::Direction(Direction::Outgoing), None),
        ] {
            let task = app.update(message(event));
            finish_reads(&mut app, task).await;
            assert_eq!(
                app.editor.hierarchy.as_ref().unwrap().status,
                expected,
                "{file}"
            );
        }
        let browser = app.editor.hierarchy.as_ref().unwrap();
        assert_eq!(browser.rows.len(), 1, "{file}: {:?}", browser.rows);
        let leaf = &browser.rows[0];
        assert!(leaf.name.contains("leaf"));
        assert_ne!(leaf.path, source);
        let mut lines: Vec<_> = leaf.sites.iter().map(|r| r.start.line).collect();
        lines.sort();
        assert_eq!(lines, [2, 3], "{file}");
        let second = leaf.sites.iter().position(|r| r.start.line == 3).unwrap();
        let task = app.update(message(Calls::Site(second)));
        finish_reads(&mut app, task).await;
        assert!(app.editor.hierarchy.is_none());
        assert_eq!(app.preview().path.as_ref(), Some(&source));
        let buffer = app.editor_buffer().unwrap();
        let caret = buffer.content.cursor().position;
        assert_eq!(caret.line, 3);
        assert!(
            buffer.content.line(caret.line).unwrap().text[caret.column..].starts_with("leaf"),
            "{file}: {caret:?}"
        );
        let task = app.update_editor(Event::NavigateHistory(false));
        finish_reads(&mut app, task).await;
        assert_eq!(app.current_location().unwrap().position, origin.position);
    }
}

#[tokio::test]
#[ignore = "requires installed rust-analyzer, gopls, Cargo, Go, and the official profiles"]
async fn project_build_selections_switch_the_declaration_used_by_the_editor() {
    use crate::{
        app::{Navigation, SettingsTab},
        domain::language::build_options::BuildOption,
        infrastructure::language_server::routing,
    };
    let profiles = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    for (language, option, setting, caller, default, alternate, files) in [
        (
            "rust",
            BuildOption::CargoFeatures,
            "badges/alternate",
            "client/src/lib.rs",
            "badges/src/basic.rs",
            "badges/src/extra.rs",
            vec![
                (
                    "Cargo.toml",
                    "[workspace]\nresolver='2'\nmembers=['badges','client']\n",
                ),
                (
                    "badges/Cargo.toml",
                    "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n[features]\nalternate=[]\n",
                ),
                (
                    "client/Cargo.toml",
                    "[package]\nname='client'\nversion='0.1.0'\nedition='2021'\n[dependencies]\nbadges={path='../badges'}\n",
                ),
                (
                    "client/src/lib.rs",
                    "pub fn demo() -> u32 { badges::label() }\n",
                ),
                (
                    "badges/src/lib.rs",
                    "#[cfg(feature=\"alternate\")]\nmod extra;\n#[cfg(feature=\"alternate\")]\npub use extra::label;\n#[cfg(not(feature=\"alternate\"))]\nmod basic;\n#[cfg(not(feature=\"alternate\"))]\npub use basic::label;\n",
                ),
                ("badges/src/basic.rs", "pub fn label()->u32 { 0 }\n"),
                ("badges/src/extra.rs", "pub fn label()->u32 { 1 }\n"),
            ],
        ),
        (
            "go",
            BuildOption::GoBuildTags,
            "alternate",
            "client/use.go",
            "badges/basic.go",
            "badges/extra.go",
            vec![
                ("go.work", "go 1.23.0\nuse (\n ./badges\n ./client\n)\n"),
                ("badges/go.mod", "module example.test/badges\n\ngo 1.23.0\n"),
                (
                    "client/go.mod",
                    "module example.test/client\n\ngo 1.23.0\nrequire example.test/badges v0.0.0\nreplace example.test/badges => ../badges\n",
                ),
                (
                    "client/use.go",
                    "package client\nimport \"example.test/badges\"\nfunc Demo() int { return badges.Label() }\n",
                ),
                (
                    "badges/basic.go",
                    "//go:build !alternate\n\npackage badges\nfunc Label() int { return 0 }\n",
                ),
                (
                    "badges/extra.go",
                    "//go:build alternate\n\npackage badges\nfunc Label() int { return 1 }\n",
                ),
            ],
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for (name, contents) in files {
            let file = root.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, contents).unwrap();
        }
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Build options".into(), vec![root.clone()]);
        app.loaded = true;
        let packs = routing::load(vec![(
            profiles
                .join("packages")
                .join(language)
                .join("language.json"),
            PathBuf::new(),
            true,
        )])
        .unwrap();
        let _ = app.apply_language_packs(0, root.clone(), Ok(packs));
        for (names, target) in [
            (None, default),
            (Some(setting), alternate),
            (Some(""), default),
        ] {
            if let Some(names) = names {
                let _ = app.update(Message::Navigate(Navigation::Settings));
                let _ = app.update(Message::SelectSettingsTab(SettingsTab::LanguageServers));
                let _ = app.update(Message::SearchLanguageServers(language.into()));
                assert!(
                    iced_test::Simulator::with_size(
                        iced::Settings::default(),
                        (1200., 800.),
                        app.view_window(app.windows.settings.unwrap())
                    )
                    .find(iced::widget::Id::from(format!(
                        "project-build-input-{language}"
                    )))
                    .is_ok()
                );
                let _ = app.update(Message::EditProjectBuildOption(option, names.into()));
                let _ = app.update(Message::ApplyProjectBuildOption(option));
                let _ = app.update(Message::Navigate(Navigation::Files));
            }
            let task = app.open_file(root.join(caller));
            finish_reads(&mut app, task).await;
            point(
                &mut app,
                if language == "rust" {
                    "label()"
                } else {
                    "Label()"
                },
                2,
            );
            shortcut(&mut app, false).await;
            assert_eq!(
                app.preview().path.as_deref(),
                Some(root.join(target).as_path()),
                "{language} selection {names:?}"
            );
        }
    }
}

async fn choose_code_edit(app: &mut App, words: &[&str]) {
    use crate::app::editor::actions;
    let b = app.editor.actions.as_ref().expect("available code actions");
    let (index, choice) = b
        .choices
        .iter()
        .enumerate()
        .find(|(_, c)| words.iter().all(|w| c.title.to_lowercase().contains(w)))
        .unwrap_or_else(|| {
            panic!(
                "expected {words:?}, choices {:?}, status {:?}",
                b.choices.iter().map(|a| &a.title).collect::<Vec<_>>(),
                b.status
            )
        });
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 800.), app.view());
    ui.click(choice.display_title(app.i18n.language())).unwrap();
    let choose=ui.into_messages().find(|m| matches!(m,Message::Editor(Event::Actions(actions::Event::Choose(_,i))) if *i==index)).unwrap();
    let apply = app.update(choose);
    finish_reads(app, apply).await;
    assert!(
        app.editor.actions.is_none(),
        "action failed: {:?}",
        app.editor.actions.as_ref().and_then(|a| a.status)
    );
}

#[tokio::test]
async fn server_requested_edits_wait_for_confirmation_and_support_grouped_undo() {
    use crate::app::editor::actions::{Event as Action, message};
    use crate::infrastructure::{
        editor::workspace_edits, language_server::service::actions::command::Reply,
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let origin = root.join("caller.ts");
    let other = root.join("other.ts");
    for path in [&origin, &other] {
        std::fs::write(path, "old").unwrap();
    }
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Workspace action".into(), vec![root.clone()]);
    let open = app.open_file(origin.clone());
    finish_reads(&mut app, open).await;
    let uri = |path: &std::path::Path| url::Url::from_file_path(path).unwrap().to_string();
    let replacement = serde_json::json!([{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},"newText":"changed"}]);
    let edit = serde_json::json!({"changes":{(uri(&other)):replacement.clone(), (uri(&origin)):replacement}});
    let plan = std::sync::Arc::new(
        workspace_edits::prepare_action(
            &root,
            &app.workspace_edit_buffers(),
            &edit,
            std::time::SystemTime::now(),
        )
        .unwrap(),
    );
    let tab = app.preview().id;
    for accept in [false, true] {
        let (reply, mut receipt) = Reply::channel();
        let buffer = app.editor_buffer().unwrap();
        let proposal = Action::ServerEdit(
            tab,
            buffer.document.text.clone(),
            buffer.content.cursor(),
            plan.clone(),
            reply,
        );
        let _ = app.update(message(proposal));
        let id = app.editor.actions.as_ref().expect("visible review").id;
        assert_eq!(
            receipt.try_recv().unwrap_err(),
            tokio::sync::oneshot::error::TryRecvError::Empty
        );
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "old");
        if accept {
            let task = app.update(message(Action::Apply(id)));
            finish_reads(&mut app, task).await;
            let drafts = receipt.await.unwrap().expect("committed edit");
            assert_eq!(drafts[&origin].0.as_str(), "changed");
            assert_eq!(std::fs::read_to_string(&other).unwrap(), "changed");
        } else {
            let _ = app.update(message(Action::Close));
            assert!(receipt.await.unwrap_or(None).is_none());
        }
    }
    let undo = app.update_editor(Event::Undo(tab, false));
    finish_reads(&mut app, undo).await;
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), "old");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "old");
}

#[tokio::test]
async fn code_actions_discard_responses_when_the_caret_or_draft_changes() {
    use crate::app::editor::actions::{Event as Action, message};
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let path = root.join("main.rs");
    std::fs::write(&path, "fn main() {}").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Quick fixes".into(), vec![root]);
    let open = app.open_file(path);
    finish_reads(&mut app, open).await;
    let _ = app.update(message(Action::AtCaret));
    let old = app.editor.actions.as_ref().unwrap().id;
    point(&mut app, "main", 2);
    let _ = app.update(message(Action::Listed(old, Ok(vec![]))));
    assert!(app.editor.actions.is_none());
    let _ = app.update(message(Action::AtCaret));
    let next = app.editor.actions.as_ref().unwrap().id;
    let tab = app.preview().id;
    let _ = app.update_editor(Event::Replace(tab, "fn changed() {}".into()));
    let _ = app.update(message(Action::Prepared(
        next,
        Err(crate::i18n::Key::EditorConflict),
    )));
    assert!(app.editor.actions.is_none());
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "fn changed() {}"
    );
}

#[tokio::test]
#[ignore = "requires the installed TypeScript and Go packages, TypeScript, gopls and Go"]
async fn keyboard_code_actions_add_the_selected_import_in_typescript_javascript_and_go() {
    use crate::app::editor::actions;
    use iced::keyboard::{self, key};
    for ext in ["ts", "js", "go"] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let (program, source, marker, import) = if ext == "go" {
            std::fs::write(root.join("go.mod"), "module example.org/demo\ngo 1.23\n").unwrap();
            (
                "go",
                "package main\nfunc main() { fmt.Println(\"Ada\") }\n",
                "fmt",
                "\"fmt\"",
            )
        } else {
            std::fs::write(root.join("tsconfig.json"),r#"{"compilerOptions":{"allowJs":true,"checkJs":true,"strict":true,"noEmit":true}}"#).unwrap();
            std::fs::write(
                root.join(format!("library.{ext}")),
                "export function formatBadge() { return 'Ada'; }\n",
            )
            .unwrap();
            (
                "typescript",
                "export const badge = formatBadge();\n",
                "formatBadge",
                "./library",
            )
        };
        let file = root.join(format!("main.{ext}"));
        std::fs::write(&file, source).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Imports".into(), vec![root.clone()]);
        app.loaded = true;
        let packs = app.refresh_language_packs();
        finish_reads(&mut app, packs).await;
        assert!(
            app.editor
                .packs
                .iter()
                .any(|p| p.enabled && p.profile.id == program)
        );
        let open = app.open_file(file.clone());
        finish_reads(&mut app, open).await;
        let tab = app.preview().id;
        let error = tokio::time::timeout(std::time::Duration::from_secs(45), async {
            loop {
                let refresh = app.update_editor(Event::RefreshDiagnostics);
                finish_reads(&mut app, refresh).await;
                if let Some(error) = app
                    .current_diagnostic_report()
                    .and_then(|r| r.diagnostics.iter().find(|d| d.message.contains(marker)))
                {
                    break error.clone();
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("no diagnostic for {ext}"));
        point(&mut app, marker, 1);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 800.), app.view());
        ui.click(iced::widget::Id::from(format!("text-editor-{tab}")))
            .unwrap();
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Enter),
            modified_key: keyboard::Key::Named(key::Named::Enter),
            physical_key: key::Physical::Code(key::Code::Enter),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::ALT,
            repeat: false,
            text: None,
        })]);
        let action = ui
            .into_messages()
            .find(|m| matches!(m, Message::Editor(Event::Actions(actions::Event::AtCaret))))
            .expect("Alt+Enter from focused editor");
        let list = app.update(action);
        finish_reads(&mut app, list).await;
        choose_code_edit(
            &mut app,
            &["import", if ext == "go" { "fmt" } else { "library" }],
        )
        .await;
        let result = app.editor_buffer().unwrap().document.text.clone();
        assert!(
            result.contains(import) && result.contains(source.trim().lines().last().unwrap()),
            "{ext}: {result}"
        );
        assert!(
            app.notifications
                .items
                .iter()
                .all(|n| n.message != crate::i18n::Key::CodeActionFollowupFailed)
        );
        let save = app.update_editor(Event::Save);
        finish_reads(&mut app, save).await;
        let mut check = if ext == "go" {
            std::process::Command::new("go")
        } else {
            std::process::Command::new("tsc")
        };
        let check = if ext == "go" {
            check.args(["run", "."])
        } else {
            check.args(["--noEmit", "-p", "."])
        };
        let output = check.current_dir(&root).output().unwrap();
        assert!(output.status.success(), "{ext}: {output:?}");
        let _ = app.update_editor(Event::Undo(tab, false));
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), source);
        assert_eq!(error.severity, Some(1));
    }
}

#[tokio::test]
#[ignore = "requires the installed PHP and Phpactor packages, PHP and Composer"]
async fn phpactor_import_command_updates_the_open_document_and_supports_undo() {
    use crate::app::editor::actions;
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("composer.json"),
        r#"{"name":"app/badge","autoload":{"psr-4":{"App\\":"src/"}}}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("src/Badge.php"),
        "<?php\nnamespace App;\nclass Badge {}\n",
    )
    .unwrap();
    let source = "<?php\nnamespace App\\Demo;\nclass UseLabel { public function label(): Badge { return new Badge(); } }\n";
    let path = root.join("src/UseLabel.php");
    std::fs::write(&path, source).unwrap();
    assert!(
        std::process::Command::new("composer")
            .args(["dump-autoload", "--no-interaction"])
            .current_dir(&root)
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("PHP imports".into(), vec![root.clone()]);
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "phpactor")
    );
    let open = app.open_file(path.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "Badge", 1);
    let list = app.update_editor(Event::Actions(actions::Event::AtCaret));
    finish_reads(&mut app, list).await;
    choose_code_edit(&mut app, &["import class", "badge"]).await;
    let edited = app.editor_buffer().unwrap().document.text.clone();
    assert!(edited.contains("use App\\Badge;"), "{edited}");
    assert!(
        app.notifications
            .items
            .iter()
            .all(|n| n.message != crate::i18n::Key::CodeActionFollowupFailed)
    );
    let save = app.update_editor(Event::Save);
    finish_reads(&mut app, save).await;
    let execution=std::process::Command::new("php").args(["-r",r#"require "vendor/autoload.php"; require "src/UseLabel.php"; echo (new App\Demo\UseLabel())->label()::class;"#]).current_dir(&root).output().unwrap();
    assert!(execution.status.success(), "{execution:?}");
    assert_eq!(execution.stdout, b"App\\Badge");
    let tab = app.preview().id;
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), source);
    let _ = app.update_editor(Event::Undo(tab, true));
    assert_eq!(app.editor_buffer().unwrap().document.text, edited);
}

#[tokio::test]
#[ignore = "requires installed Rust support, Cargo and rust-analyzer"]
async fn installed_rust_actions_fix_the_selected_error_resolve_an_import_and_extract_a_variable() {
    use crate::app::editor::actions;
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='labels'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    let path = root.join("src/main.rs");
    let original = "use std::cell::Cell;\nfn main() {\n    let badge = String::from(\"Ada\");\n    drop(badge.clone());\n    let size = badge.len() + 2;\n    println!(\"{size}\");\n}\n";
    std::fs::write(&path, original).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.preferences.interface_animations = false;
    app.workspace
        .create_space("Code actions".into(), vec![root.clone()]);
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "rust")
    );
    let open = app.open_file(path.clone());
    finish_reads(&mut app, open).await;
    let tab = app.preview().id;
    let warm = app.update_editor(Event::RefreshDiagnostics);
    finish_reads(&mut app, warm).await;
    let broken = original.replace("drop(badge.clone())", "drop(badge)");
    let _ = app.update_editor(Event::Replace(tab, broken.clone()));
    let save = app.update_editor(Event::Save);
    finish_reads(&mut app, save).await;
    let diagnostic = tokio::time::timeout(std::time::Duration::from_secs(35), async {
        loop {
            let refresh = app.update_editor(Event::RefreshDiagnostics);
            finish_reads(&mut app, refresh).await;
            if let Some(problem) = app.current_diagnostic_report().and_then(|r| {
                r.diagnostics
                    .iter()
                    .find(|d| d.message.contains("borrow of moved value"))
            }) {
                break problem.clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    })
    .await
    .unwrap();
    let snapshot = app.current_diagnostic_report().unwrap().text.clone();
    let request = app.update(actions::message(actions::Event::ForProblem(
        tab, snapshot, diagnostic,
    )));
    finish_reads(&mut app, request).await;
    choose_code_edit(&mut app, &["clon"]).await;
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        original
    );
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), broken);
    let _ = app.update_editor(Event::Undo(tab, true));
    let save = app.update_editor(Event::Save);
    finish_reads(&mut app, save).await;

    point(&mut app, "Cell", 1);
    let request = app.update(actions::message(actions::Event::AtCaret));
    finish_reads(&mut app, request).await;
    choose_code_edit(&mut app, &["remove", "unused", "imports"]).await;
    let without_import = app.editor_buffer().unwrap().document.text.clone();
    assert!(
        !without_import.contains("std::cell::Cell")
            && without_import.contains("drop(badge.clone())")
    );
    point(&mut app, "badge.len()", 0);
    let b = app.preview_mut().editor.as_mut().unwrap();
    let anchor = b.content.cursor().position;
    b.content.move_to(text_editor::Cursor {
        position: text_editor::Position {
            line: anchor.line,
            column: anchor.column + "badge.len()".len(),
        },
        selection: Some(anchor),
    });
    let request = app.update(actions::message(actions::Event::AtCaret));
    finish_reads(&mut app, request).await;
    choose_code_edit(&mut app, &["extract", "variable"]).await;
    let changed = app.editor_buffer().unwrap().document.text.clone();
    assert!(changed.contains(" = badge.len();"), "{changed}");
    let save = app.update_editor(Event::Save);
    finish_reads(&mut app, save).await;
    let valid = std::process::Command::new("cargo")
        .arg("check")
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text, without_import);
}

#[tokio::test]
#[ignore = "requires the installed Rust package, rust-analyzer, rust-src, Cargo and lldb-dap"]
async fn installed_cargo_workspace_checks_features_ownership_tests_and_library_stepping() {
    use crate::{
        app::editor::{definition::Location, documentation, run_tests},
        domain::{debugger::Movement, language::build_options::BuildOption},
        infrastructure::language_server::run_tests::Outcome,
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    copy_acceptance_project("rust", &root);
    let built = std::process::Command::new("cargo")
        .args(["build", "--locked", "--target-dir"])
        .arg(root.join("target"))
        .env_remove("CARGO_BUILD_TARGET")
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let main = root.join("app/src/main.rs");
    let library = root.join("badges/src/badge.rs");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Cargo".into(), vec![root.clone()]);
    app.loaded = true;
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "rust")
    );
    let open = app.open_file(main.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "badge.label()", 8);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&library));
    point(&mut app, "fn label", 4);
    let lookup = app.update_editor(Event::NavigateTo(Location::Implementation));
    finish_reads(&mut app, lookup).await;
    assert_eq!(app.preview().path.as_ref(), Some(&library));
    assert_eq!(app.current_location().unwrap().position.line, 8);
    let references = app.update_editor(Event::NavigateTo(Location::References));
    finish_reads(&mut app, references).await;
    assert!(
        app.editor.definitions.iter().any(|d| d.path == main),
        "{:?}",
        app.editor.definitions
    );
    assert!(
        app.editor
            .definitions
            .iter()
            .any(|d| d.path == library && d.range.start.line > 18)
    );
    let _ = app.update_editor(Event::DismissDefinitions);
    let open = app.open_file(main.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "io::Result", 6);
    shortcut(&mut app, false).await;
    let std_file = app.preview().path.as_ref().unwrap();
    assert!(
        std_file.is_file()
            && std_file
                .ancestors()
                .any(|p| p.ends_with("library/std/src/io")),
        "{std_file:?}"
    );
    let at = app.current_location().unwrap().position;
    assert!(
        std::fs::read_to_string(std_file)
            .unwrap()
            .lines()
            .nth(at.line as usize)
            .unwrap()
            .contains("type Result")
    );
    shortcut(&mut app, true).await;
    point(&mut app, "twice!", 2);
    let expand = app.update(documentation::Event::ExpandMacro.message());
    finish_reads(&mut app, expand).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|d| d.card.as_ref())
        .expect("macro expansion");
    assert!(card.blocks.iter().any(|b| matches!(b, documentation::Body::Code{language, source} if language == "rust" && source.replace(' ', "").contains("3+3"))));
    let _ = app.update(documentation::Event::Close.message());
    for (setting, body) in [
        (None, "\"plain\""),
        (Some("badges/accent"), "badge::ACCENT"),
        (Some(""), "\"plain\""),
    ] {
        if let Some(setting) = setting {
            let option = BuildOption::CargoFeatures;
            let _ = app.update(Message::EditProjectBuildOption(option, setting.into()));
            let apply = app.update(Message::ApplyProjectBuildOption(option));
            finish_reads(&mut app, apply).await;
        }
        point(&mut app, "accent_name", 4);
        shortcut(&mut app, false).await;
        assert_eq!(
            app.preview().path.as_ref(),
            Some(&root.join("badges/src/lib.rs"))
        );
        let position = app.current_location().unwrap().position;
        assert_eq!(
            app.editor_buffer()
                .unwrap()
                .document
                .text
                .lines()
                .nth(position.line as usize + 1)
                .unwrap()
                .trim(),
            body
        );
        shortcut(&mut app, true).await;
    }
    let original = std::fs::read_to_string(&main).unwrap();
    let tab = app.preview().id;
    let mut previous_problem = None;
    let broken = original.replace("    let label", "    drop(badge);\n    let label");
    for (text, moved) in [(broken, true), (original.clone(), false)] {
        let _ = app.update_editor(Event::Replace(tab, text.clone()));
        let save = app.update_editor(Event::Save);
        finish_reads(&mut app, save).await;
        assert_eq!(std::fs::read_to_string(&main).unwrap(), text);
        tokio::time::timeout(std::time::Duration::from_secs(35), async {
            loop {
                let refresh = app.update_editor(Event::RefreshDiagnostics);
                finish_reads(&mut app, refresh).await;
                if let Some(report) = app
                    .editor
                    .diagnostics
                    .as_ref()
                    .filter(|r| !r.failed && r.matches(&app))
                {
                    let error = report
                        .diagnostics
                        .iter()
                        .find(|d| d.message.contains("moved value"));
                    if error.is_some() == moved {
                        if let Some(error) = error {
                            assert_eq!(error.range.start.line, 6);
                            assert_eq!(error.origin().as_deref(), Some("rustc [E0382]"));
                            let expected = error.range.start;
                            let label = error.message.clone();
                            point(&mut app, "fn main", 4);
                            let _ = app.update(Message::SelectFilePanel(
                                crate::domain::workspace::FilePanel::Problems,
                            ));
                            app.workspace.preferences.interface_animations = false;
                            let mut ui = iced_test::Simulator::with_size(
                                iced::Settings::default(),
                                (1200., 720.),
                                app.view(),
                            );
                            ui.click(label.as_str()).unwrap();
                            let action = ui
                                .into_messages()
                                .find(|m| matches!(m, Message::Editor(Event::OpenProblem(..))))
                                .unwrap();
                            previous_problem = Some(action.clone());
                            let open = app.update(action);
                            finish_reads(&mut app, open).await;
                            assert_eq!(app.current_location().unwrap().position, expected);
                            let _ = app.update(Message::SelectFilePanel(
                                crate::domain::workspace::FilePanel::Project,
                            ));
                            let doc = app.update(documentation::Event::AtCaret.message());
                            finish_reads(&mut app, doc).await;
                            let mut screen = iced_test::Simulator::with_size(
                                iced::Settings::default(),
                                (1200., 720.),
                                app.view(),
                            );
                            assert!(
                                screen
                                    .find(iced::widget::Id::from("editor-documentation"))
                                    .is_ok()
                            );
                            assert!(screen.find("rustc [E0382]").is_ok());
                            drop(screen);
                            let _ = app.update(documentation::Event::Close.message());
                        }
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "ownership diagnostic after save, moved={moved}, messages={:?}",
                app.editor.diagnostics.as_ref().map(|r| &r.diagnostics)
            )
        });
    }
    point(&mut app, "fn main", 4);
    let before = app.current_location().unwrap().position;
    let stale = app.update(previous_problem.expect("clicked ownership diagnostic"));
    finish_reads(&mut app, stale).await;
    assert_eq!(app.current_location().unwrap().position, before);
    let open = app.open_file(library.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "assert_eq!(Badge(3)", 5);
    let run = app.update(run_tests::message(run_tests::Event::AtCaret));
    finish_reads(&mut app, run).await;
    let session = app.current_test().unwrap();
    assert!(
        session
            .selected
            .as_ref()
            .unwrap()
            .name
            .contains("formats_number")
    );
    assert!(
        matches!(&session.phase, run_tests::Phase::Result(r) if r.outcome == Outcome::Passed && r.output.contains("1 passed") && r.output.contains("1 filtered out")),
        "{:?}",
        session.phase
    );
    let _ = app.update(run_tests::message(run_tests::Event::Close));
    let open = app.open_file(main.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "badge.label()", 7);
    debug_stops(
        &mut app,
        &[Movement::Into, Movement::Continue],
        |stop, info| {
            if stop == 0 {
                assert_eq!(info.frames[0].source, Some((main.clone(), 5)));
            } else {
                assert_eq!(
                    info.frames[0].source.as_ref().map(|(p, _)| p),
                    Some(&library)
                );
                assert!(
                    info.frames
                        .iter()
                        .skip(1)
                        .any(|frame| frame.source.as_ref().is_some_and(|(path, _)| path == &main))
                );
            }
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "requires the Go acceptance workspace, an installed Go package, gopls, Go and Delve"]
async fn go_workspace_navigation_subtest_debugger_and_build_tags_share_one_project() {
    use crate::{
        app::editor::{definition::Location, run_tests},
        domain::language::build_options::BuildOption,
        infrastructure::language_server::run_tests::Outcome,
    };
    let root = dunce::canonicalize(
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap()).join("go"),
    )
    .unwrap();
    let caller = root.join("cmd/labels.go");
    let contract = root.join("profile/label.go");
    let test = root.join("profile/label_test.go");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Go workspace".into(), vec![root.clone()]);
    app.loaded = true;
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "go"),
        "install the Go package in the isolated editor profile"
    );
    let task = app.open_file(caller.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "label.Text()", 8);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&contract));
    assert_eq!(app.current_location().unwrap().position.line, 3);
    let task = app.update_editor(Event::NavigateTo(Location::Implementation));
    finish_reads(&mut app, task).await;
    let mut locations = app
        .editor
        .definitions
        .iter()
        .map(|d| (d.path.clone(), d.range.start.line))
        .collect::<Vec<_>>();
    locations.sort();
    assert_eq!(
        locations,
        [
            (contract.clone(), 8),
            (root.join("profile/long_label.go"), 4)
        ]
    );
    let long = app
        .editor
        .definitions
        .iter()
        .position(|d| d.path.ends_with("long_label.go"))
        .unwrap();
    let task = app.update_editor(Event::OpenDefinition(long));
    finish_reads(&mut app, task).await;
    assert!(
        app.preview()
            .path
            .as_ref()
            .unwrap()
            .ends_with("long_label.go")
    );
    shortcut(&mut app, true).await;
    shortcut(&mut app, true).await;
    assert_eq!(app.preview().path.as_ref(), Some(&caller));
    for (import, expected) in [
        ("example.test/profile", root.join("profile")),
        ("strings", {
            let output = std::process::Command::new("go")
                .args(["env", "GOROOT"])
                .output()
                .unwrap();
            assert!(output.status.success());
            PathBuf::from(String::from_utf8(output.stdout).unwrap().trim()).join("src/strings")
        }),
    ] {
        point(&mut app, import, 2);
        shortcut(&mut app, false).await;
        if !app.editor.definitions.is_empty() {
            assert!(
                app.editor.definitions.iter().all(|d| d
                    .path
                    .parent()
                    .and_then(|p| dunce::canonicalize(p).ok())
                    == dunce::canonicalize(&expected).ok()),
                "unexpected import targets: {:?}",
                app.editor.definitions
            );
            let task = app.update_editor(Event::OpenDefinition(0));
            finish_reads(&mut app, task).await;
        }
        let file = app.preview().path.as_ref().unwrap();
        assert!(
            file.is_file()
                && file.extension().is_some_and(|e| e == "go")
                && dunce::canonicalize(file.parent().unwrap()).unwrap()
                    == dunce::canonicalize(&expected).unwrap(),
            "import {import}: {file:?}, notice: {:?}",
            app.notifications.items.back().map(|n| n.message)
        );
        shortcut(&mut app, true).await;
        assert_eq!(app.preview().path.as_ref(), Some(&caller));
    }

    let task = app.open_file(test.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "if value !=", 4);
    let line = app.editor_buffer().unwrap().content.cursor().position.line;
    let task = app.update(run_tests::message(run_tests::Event::AtCaret));
    finish_reads(&mut app, task).await;
    let session = app.current_test().unwrap();
    assert_eq!(
        session.selected.as_ref().unwrap().name,
        "TestLabel/short_label"
    );
    assert!(
        matches!(&session.phase,run_tests::Phase::Result(r) if r.outcome == Outcome::Passed && !r.output.contains("short_label_extended")),
        "{:?}",
        session.phase
    );
    let _ = app.update(run_tests::message(run_tests::Event::Close));
    debug_one_breakpoint(&mut app, |info| {
        assert_eq!(info.frames[0].source, Some((test.clone(), line as u32)));
        assert!(
            info.frames[0].name.contains("TestLabel.func1")
                && info
                    .frames
                    .iter()
                    .any(|f| f.name.contains("testing.tRunner")),
            "{:?}",
            info.frames
        );
        assert!(
            info.locals
                .iter()
                .any(|(k, v)| k == "value" && v.contains("Ada")),
            "{:?}",
            info.locals
        );
    })
    .await;

    let task = app.open_file(caller.clone());
    finish_reads(&mut app, task).await;
    for (names, file) in [
        (None, "style.go"),
        (Some("expanded"), "style_expanded.go"),
        (Some(""), "style.go"),
    ] {
        if let Some(names) = names {
            let option = BuildOption::GoBuildTags;
            let _ = app.update(Message::EditProjectBuildOption(option, names.into()));
            let task = app.update(Message::ApplyProjectBuildOption(option));
            finish_reads(&mut app, task).await;
        }
        point(&mut app, "profile.Style", 10);
        shortcut(&mut app, false).await;
        assert_eq!(
            app.preview().path.as_ref(),
            Some(&root.join("profile").join(file))
        );
        shortcut(&mut app, true).await;
        assert_eq!(app.preview().path.as_ref(), Some(&caller));
    }
}

#[tokio::test]
#[ignore = "requires the official Rust and Go profiles and the Go toolchain"]
async fn definition_shortcut_opens_rust_includes_and_selects_go_embed_files() {
    use crate::{i18n::Key, infrastructure::language_server::routing};
    let sources = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    for (language, name, text, marker, expected) in [
        (
            "rust",
            "src/lib.rs",
            "const ICON: &[u8] = include_bytes!(r#\"../assets/файл#1.svg\"#);",
            "файл",
            "assets/файл#1.svg",
        ),
        (
            "go",
            "main.go",
            "package badges\nimport \"embed\"\n//go:embed assets/*.txt\nvar labels embed.FS",
            "*.txt",
            "assets/short label.txt",
        ),
        (
            "go",
            "bridge.go",
            "package badges\n/*\n#include \"assets/counter.h\"\n*/\nimport \"C\"\nfunc Count() int { return int(C.counter()) }",
            "counter.h",
            "assets/counter.h",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("assets/long.txt"), "long").unwrap();
        std::fs::write(root.join("assets/short label.txt"), "short").unwrap();
        std::fs::write(root.join("assets/файл#1.svg"), "<svg/>").unwrap();
        std::fs::write(
            root.join("assets/counter.h"),
            "static inline int counter(void) { return 42; }",
        )
        .unwrap();
        let (manifest, config) = if language == "rust" {
            ("Cargo.toml", "[package]\nname='badges'\nversion='0.1.0'\n")
        } else {
            ("go.mod", "module example.org/badges\n\ngo 1.22\n")
        };
        std::fs::write(root.join(manifest), config).unwrap();
        let source = root.join(name);
        std::fs::write(&source, text).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        app.loaded = true;
        let profile = sources
            .join("packages")
            .join(language)
            .join("language.json");
        let _ = app.apply_language_packs(
            0,
            root.clone(),
            routing::load(vec![(profile, PathBuf::new(), true)])
                .map_err(|_| Key::EditorLanguageUnavailable),
        );
        let task = app.open_file(source.clone());
        finish_reads(&mut app, task).await;
        point(&mut app, marker, 0);
        let origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        if marker == "*.txt" {
            let paths: Vec<_> = app
                .editor
                .definitions
                .iter()
                .map(|item| &item.path)
                .collect();
            assert_eq!(paths, [&root.join("assets/long.txt"), &root.join(expected)]);
            let task = app.update_editor(Event::OpenDefinition(1));
            finish_reads(&mut app, task).await;
        }
        assert_eq!(app.preview().path.as_ref(), Some(&root.join(expected)));
        // The SVG preview has no text widget. Both preview types share the Back command.
        let task = app.update_editor(Event::NavigateHistory(false));
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&source));
        assert_eq!(app.current_location().unwrap().position, origin);
    }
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
    let mut pending: Vec<_> = iced_test::runtime::task::into_stream(first)
        .into_iter()
        .collect();
    while let Some(mut stream) = pending.pop() {
        if let Some(action) = stream.next().await {
            pending.push(stream);
            if let iced_test::runtime::Action::Output(message) = action
                && matches!(
                    message,
                    Message::FileLoaded(..)
                        | Message::Files(crate::app::files::Event::Operation(
                            crate::app::files::operations::Event::Imports(..)
                        ))
                        | Message::SearchEverywhere(
                            crate::app::search_everywhere::Event::Symbols(..)
                                | crate::app::search_everywhere::Event::Located(..)
                        )
                        | Message::FilePrepared(..)
                        | Message::Dependencies(
                            crate::app::dependencies::Event::Loaded(..)
                                | crate::app::dependencies::Event::Located(..)
                        )
                        | Message::FileFacts(..)
                        | Message::ImageLoaded(..)
                        | Message::EditorFileRead(..)
                        | Message::Editor(
                            Event::DefinitionPage(..)
                                | Event::SessionResult(..)
                                | Event::Documentation(..)
                                | Event::Tests(..)
                                | Event::Saved(..)
                                | Event::Diagnostics(..)
                                | Event::Actions(..)
                                | Event::Hierarchy(..)
                                | Event::Menu(
                                    crate::app::editor::menu::Event::Renamed(..)
                                        | crate::app::editor::menu::Event::Committed(..)
                                )
                                | Event::PacksLoaded(..)
                        )
                )
            {
                pending.extend(iced_test::runtime::task::into_stream(app.update(message)));
            }
        }
    }
}

async fn finish_commit(app: &mut App, task: Task<Message>) {
    use crate::app::editor::menu::Event as Menu;
    let mut messages =
        iced_test::runtime::task::into_stream(task).expect("a workspace transaction");
    while let Some(action) = messages.next().await {
        if let iced_test::runtime::Action::Output(
            message @ Message::Editor(Event::Menu(Menu::Committed(..))),
        ) = action
        {
            // The returned tasks watch the project tree for the rest of the window's lifetime.
            let _refresh = app.update(message);
            return;
        }
    }
    panic!("missing workspace transaction result");
}

#[tokio::test]
#[ignore = "requires the four official package adapters, servers and prepared dependency projects"]
async fn symbol_package_shortcut_uses_the_definition_in_the_consuming_module() {
    use crate::{
        app::dependencies::Event as Dependencies, infrastructure::language_server::routing,
    };
    use iced::keyboard::{self, key};
    let packs = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let projects = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let binary = PathBuf::from(std::env::var_os("IWE_LANGUAGE_ADAPTER").unwrap());
    let node = tempfile::tempdir().unwrap();
    let node_root = dunce::canonicalize(node.path()).unwrap();
    let dep = node_root.join("node_modules/fixture-badge");
    std::fs::create_dir_all(&dep).unwrap();
    for (file, data) in [
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node","allowJs":true}}"#,
        ),
        (
            "package.json",
            r#"{"name":"demo","dependencies":{"fixture-badge":"^2"}}"#,
        ),
        (
            "node_modules/fixture-badge/package.json",
            r#"{"name":"fixture-badge","version":"2.1.0","types":"index.d.ts","main":"index.js"}"#,
        ),
        (
            "node_modules/fixture-badge/index.d.ts",
            "export declare function badge(): number;",
        ),
        (
            "node_modules/fixture-badge/index.js",
            "exports.badge = () => 1;",
        ),
        ("app.ts", "import { badge } from 'fixture-badge';\nbadge();"),
        ("app.js", "import { badge } from 'fixture-badge';\nbadge();"),
    ] {
        std::fs::write(node_root.join(file), data).unwrap();
    }
    for (language, root, file, marker, expected) in [
        (
            "php",
            projects.join("php"),
            "src/Storage.php",
            "PDO;",
            "ext-pdo",
        ),
        (
            "rust",
            projects.join("rust"),
            "app/src/main.rs",
            "io;",
            "std",
        ),
        (
            "go",
            projects.join("go"),
            "cmd/assets.go",
            "embed\"",
            "embed",
        ),
        (
            "rust",
            projects.join("rust"),
            "app/src/main.rs",
            "Badge",
            "badges",
        ),
        (
            "php",
            projects.join("php"),
            "src/ShortLabel.php",
            "Badge;",
            "fixture/badges",
        ),
        (
            "go",
            projects.join("go"),
            "cmd/main.go",
            "example.test/profile",
            "example.test/profile",
        ),
        (
            "typescript",
            node_root.clone(),
            "app.ts",
            "badge }",
            "fixture-badge",
        ),
        (
            "typescript",
            node_root,
            "app.js",
            "badge }",
            "fixture-badge",
        ),
    ] {
        let root = dunce::canonicalize(root).unwrap();
        let file = root.join(file);
        let profile = packs.join("packages").join(language).join("language.json");
        let profiles = routing::load(vec![(profile, binary.clone(), true)]).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        app.loaded = true;
        let _ = app.apply_language_packs(0, root, Ok(profiles));
        let open = app.open_file(file.clone());
        finish_reads(&mut app, open).await;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::from(format!(
            "text-editor-{}",
            app.preview().id
        )))
        .unwrap();
        let key = keyboard::Key::Character("p".into());
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(key::Code::KeyP),
            modifiers: keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT,
            location: keyboard::Location::Standard,
            repeat: false,
            text: None,
        })]);
        let message = ui
            .into_messages()
            .find(|m| matches!(m, Message::Dependencies(Dependencies::AtCaret)))
            .expect("symbol package shortcut");
        point(&mut app, marker, 1);
        let origin = app.current_location().unwrap().position;
        let request = app.update(message);
        finish_reads(&mut app, request).await;
        let graph = app.dependencies.graph.as_ref().expect("project metadata");
        let selected = app
            .dependencies
            .selected
            .as_ref()
            .expect("selected package");
        assert_eq!(
            graph.packages[selected].name,
            expected,
            "{}; candidates {:?}",
            file.display(),
            app.dependencies.candidates
        );
        assert_eq!(app.preview().path.as_ref(), Some(&file));
        assert_eq!(app.current_location().unwrap().position, origin);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(if expected == "ext-pdo" {
            "Open API stub"
        } else {
            "Open source"
        })
        .unwrap();
        let open = ui
            .into_messages()
            .find(|m| matches!(m, Message::Dependencies(Dependencies::Open(_))))
            .unwrap();
        let expected_source = graph.packages[selected].source.clone().unwrap();
        let task = app.update(open);
        finish_reads(&mut app, task).await;
        assert_eq!(
            app.preview()
                .path
                .as_ref()
                .map(|p| dunce::canonicalize(p).unwrap()),
            Some(dunce::canonicalize(expected_source).unwrap())
        );
        let back = app.navigate_history(false);
        finish_reads(&mut app, back).await;
        assert_eq!(app.current_location().unwrap().position, origin);
        eprintln!(
            "Verified {} → {expected} → source → caller",
            file.file_name().unwrap().to_string_lossy()
        );
    }
}

#[tokio::test]
#[ignore = "requires the signed Rust profile's project-model adapter and Cargo"]
async fn dependency_panel_follows_resolved_cargo_source_and_returns_to_its_caller() {
    use crate::{
        app::dependencies::Event as Dependencies, domain::workspace::FilePanel,
        infrastructure::language_server::routing,
    };
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let adapter = PathBuf::from(std::env::var_os("IWE_LANGUAGE_ADAPTER").unwrap());
    let root = dunce::canonicalize(packages.join("tests/projects/rust")).unwrap();
    let file = root.join("app/src/main.rs");
    let profiles = routing::load(vec![(
        packages.join("packages/rust/language.json"),
        adapter,
        true,
    )])
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::Russian)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(0, root.clone(), Ok(profiles));
    let task = app.open_file(file.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "Badge", 1);
    let origin = app.current_location().unwrap().position;
    use iced::keyboard::{self, key};
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::from(format!(
        "text-editor-{}",
        app.preview().id
    )))
    .unwrap();
    let key = keyboard::Key::Character("d".into());
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Code(key::Code::KeyD),
        modifiers: keyboard::Modifiers::COMMAND
            | keyboard::Modifiers::ALT
            | keyboard::Modifiers::SHIFT,
        location: keyboard::Location::Standard,
        repeat: false,
        text: None,
    })]);
    let message = ui
        .into_messages()
        .find(|m| matches!(m, Message::SelectFilePanel(FilePanel::Dependencies)))
        .expect("dependencies shortcut");
    let task = app.update(message);
    finish_reads(&mut app, task).await;
    let graph = app.dependencies.graph.as_ref().unwrap();
    assert_eq!(
        graph.packages[app.dependencies.member.as_ref().unwrap()].name,
        "demo"
    );
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click("badges  0.1.0").unwrap();
    let click = ui
        .into_messages()
        .find(|m| matches!(m, Message::Dependencies(Dependencies::Select(_))))
        .unwrap();
    let _ = app.update(click);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    assert!(ui.find("demo → badges").is_ok());
    assert!(
        ui.find(app.i18n.text(crate::i18n::Key::DependencyNoFeatures))
            .is_ok()
    );
    ui.click(app.i18n.text(crate::i18n::Key::DependencyLock))
        .unwrap();
    let open = ui
        .into_messages()
        .find(|m| matches!(m, Message::Dependencies(Dependencies::Open(_))))
        .unwrap();
    let task = app.update(open);
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&root.join("Cargo.lock")));
    let loc = app.current_location().unwrap().position;
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    assert_eq!(
        lock.lines().nth(loc.line as usize),
        Some("name = \"badges\"")
    );
    let task = app.navigate_history(false);
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&file));
    assert_eq!(app.current_location().unwrap().position, origin);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(app.i18n.text(crate::i18n::Key::DependencySource))
        .unwrap();
    let action = ui
        .into_messages()
        .find(|m| matches!(m, Message::Dependencies(Dependencies::Open(_))))
        .unwrap();
    let task = app.update(action);
    finish_reads(&mut app, task).await;
    assert_eq!(
        app.preview().path.as_ref(),
        Some(&root.join("badges/src/lib.rs"))
    );
    let option = crate::domain::language::build_options::BuildOption::CargoFeatures;
    let _ = app.update(Message::EditProjectBuildOption(
        option,
        "badges/accent".into(),
    ));
    let task = app.update(Message::ApplyProjectBuildOption(option));
    finish_reads(&mut app, task).await;
    let graph = app.dependencies.graph.as_ref().unwrap();
    let id = graph
        .packages
        .iter()
        .find(|(_, p)| p.name == "badges")
        .unwrap()
        .0
        .clone();
    let _ = app.update(Message::Dependencies(Dependencies::Select(id.clone())));
    let pkg = &app.dependencies.graph.as_ref().unwrap().packages[&id];
    assert_eq!(pkg.active_features.as_ref().unwrap(), &["accent"]);
    let lib = pkg
        .build_targets
        .iter()
        .find(|entry| entry.kind == "lib")
        .unwrap();
    let mut args = crate::i18n::FluentArgs::new();
    args.set("kind", lib.kind.as_str());
    args.set("name", lib.name.as_str());
    args.set("edition", lib.edition.as_str());
    let target_label = app
        .i18n
        .format(crate::i18n::Key::DependencyCargoTarget, &args);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(target_label).unwrap();
    let open = ui
        .into_messages()
        .find(|m| matches!(m, Message::Dependencies(Dependencies::Open(_))))
        .unwrap();
    let task = app.update(open);
    finish_reads(&mut app, task).await;
    assert_eq!(
        app.preview().path.as_ref(),
        Some(&root.join("badges/src/lib.rs"))
    );
}

#[tokio::test]
#[ignore = "requires the official TypeScript language pack and server"]
async fn file_structure_and_project_symbol_search_open_the_exact_declaration() {
    use crate::app::search_everywhere::{Event as Search, INPUT_ID, Row, Scope};
    use crate::infrastructure::language_server::routing;
    use iced::keyboard::{
        self, Key,
        key::{Code, Named, Physical},
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let entry = root.join("app.ts");
    let other = root.join("badge.ts");
    std::fs::write(&entry, "export class Controller {\n  draw() {}\n}\n").unwrap();
    std::fs::write(&other, "export class Badge {}\n").unwrap();
    std::fs::write(root.join("tsconfig.json"), "{}").unwrap();
    let source = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let packs = routing::load(vec![(
        source.join("packages/typescript/language.json"),
        PathBuf::new(),
        true,
    )])
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Test".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(0, root, Ok(packs));
    let task = app.open_file(entry.clone());
    finish_reads(&mut app, task).await;
    let tab = app.preview().id;
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::from(format!("text-editor-{tab}")))
        .unwrap();
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::F12),
        modified_key: Key::Named(Named::F12),
        physical_key: Physical::Code(Code::F12),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::COMMAND,
        repeat: false,
        text: None,
    })]);
    let open = ui
        .into_messages()
        .find(|m| {
            matches!(
                m,
                Message::SearchEverywhere(Search::Open(Scope::FileSymbols))
            )
        })
        .unwrap();
    let task = app.update(open);
    finish_reads(&mut app, task).await;
    let _ = app.update(Message::SearchEverywhere(Search::Changed("draw".into())));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert!(
        matches!(dialog.rows.as_slice(),[Row::Symbol(s)] if s.name == "draw" && s.container == "Controller")
    );
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::new(INPUT_ID)).unwrap();
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Enter),
        modified_key: Key::Named(Named::Enter),
        physical_key: Physical::Code(Code::Enter),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::NONE,
        repeat: false,
        text: None,
    })]);
    let select = ui
        .into_messages()
        .find(|m| matches!(m, Message::SearchEverywhere(Search::Selected)))
        .unwrap();
    let task = app.update(select);
    finish_reads(&mut app, task).await;
    let location = app.current_location().unwrap();
    assert_eq!(
        location.position,
        Position {
            line: 1,
            character: 2
        }
    );
    let _ = app.update(Message::SearchEverywhere(Search::Open(
        Scope::ProjectSymbols,
    )));
    let task = app.update(Message::SearchEverywhere(Search::Changed("Badge".into())));
    finish_reads(&mut app, task).await;
    let task = app.update(Message::SearchEverywhere(Search::Selected));
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&other));
    assert_eq!(
        app.current_location().unwrap().position,
        Position {
            line: 0,
            character: 13
        }
    );
    let task = app.navigate_history(false);
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&entry));
    assert_eq!(app.current_location().unwrap().position, location.position);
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
    let second = Position {
        line: 4104,
        character: 3,
    };
    let jump = app.jump_to_definition(definition(target.clone(), second));
    finish_reads(&mut app, jump).await;
    let row_height = f32::from(app.workspace.preferences.code_size)
        * f32::from(app.workspace.preferences.code_line_height)
        / 100.;
    assert!((app.preview().scroll_y - 8. * row_height).abs() < 0.1);
    let back = app.navigate_history(false);
    finish_reads(&mut app, back).await;
    assert_eq!(app.current_location().unwrap().position, location);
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
#[ignore = "requires installed Symfony and PHP packages and QIWE_TEST_SYMFONY_PROJECT"]
async fn installed_symfony_opens_templates_services_and_routes_from_the_editor() {
    let project = std::env::var_os("QIWE_TEST_SYMFONY_PROJECT").unwrap();
    let root = dunce::canonicalize(project).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Shop".into(), vec![root.clone()]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    let controller = "src/Controller/ShopController.php";
    let view = "templates/shop/detail.html.twig";
    for (source, marker, target, declaration) in [
        (
            controller,
            "shop.badge",
            "config/services/badges.yaml",
            Some("shop.badge"),
        ),
        (controller, "shop/detail.html.twig", view, None),
        (view, "base.html.twig", "templates/base.html.twig", None),
        (view, "@Shop/badge", "design/badge.html.twig", None),
        (view, "app_shop_offers", controller, Some("offers')]")),
        (
            view,
            "shop_detail",
            "config/routes.yaml",
            Some("shop_detail"),
        ),
    ] {
        let task = app.open_file(root.join(source));
        finish_reads(&mut app, task).await;
        point(&mut app, marker, 3);
        let origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        assert_eq!(
            app.preview().path.as_ref(),
            Some(&root.join(target)),
            "{marker}"
        );
        if let Some(name) = declaration {
            let contents = std::fs::read_to_string(root.join(target)).unwrap();
            let (line, text) = contents
                .lines()
                .enumerate()
                .find(|(_, row)| row.contains(name))
                .unwrap();
            let position = app.current_location().unwrap().position;
            assert_eq!(
                (position.line as usize, position.character as usize),
                (line, text.find(name).unwrap()),
                "{marker}"
            );
        }
        let task = app.navigate_history(false);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&root.join(source)));
        assert_eq!(app.current_location().unwrap().position, origin);
    }
}

#[tokio::test]
#[ignore = "requires the installed Laravel and PHP packages"]
async fn installed_laravel_opens_blade_includes_and_named_routes_from_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let views = root.join("resources/views/shop");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::create_dir(root.join("routes")).unwrap();
    std::fs::write(root.join("artisan"), "").unwrap();
    let detail = views.join("detail.blade.php");
    let price = views.join("price.blade.php");
    let route = root.join("routes/web.php");
    std::fs::write(&price, "<span>{{ $price }}</span>").unwrap();
    std::fs::write(
        &detail,
        "@include('shop.price')\n<a href=\"{{ route('shop.show') }}\">Shop</a>",
    )
    .unwrap();
    std::fs::write(&route,"<?php\nRoute::get('/shop', function () { return view('shop.detail'); })->name('shop.show');").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Shop".into(), vec![root]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    let task = app.open_file(detail.clone());
    finish_reads(&mut app, task).await;
    for (needle, target) in [("shop.price", &price), ("shop.show", &route)] {
        point(&mut app, needle, 5);
        let origin = app.current_location().unwrap().position;
        shortcut(&mut app, false).await;
        assert_eq!(app.preview().path.as_ref(), Some(target), "{needle}");
        let task = app.navigate_history(false);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&detail));
        assert_eq!(app.current_location().unwrap().position, origin);
    }
    let task = app.open_file(route);
    finish_reads(&mut app, task).await;
    point(&mut app, "shop.detail", 6);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&detail));
}

#[tokio::test]
#[ignore = "requires the installed TypeScript and Rust packages and project language servers"]
async fn moving_a_source_file_updates_its_imports_and_consumers_and_undoes_both() {
    use crate::app::editor::menu::{self, Event as Menu};
    use crate::app::files::operations::{self, Event as Files};
    use crate::infrastructure::file_operations::{Operation, Request};

    for extension in ["ts", "js", "rs"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        let (from, to, caller, module, page, expected_module, expected_page) = if extension == "rs"
        {
            std::fs::write(
                root.join("Cargo.toml"),
                "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n",
            )
            .unwrap();
            let module = "pub fn count() -> i32 { 3 }\n";
            (
                root.join("src/badge.rs"),
                root.join("src/label.rs"),
                root.join("src/lib.rs"),
                module,
                "mod badge;\npub fn shown() -> i32 { badge::count() }\n",
                module,
                "mod label;\npub fn shown() -> i32 { label::count() }\n",
            )
        } else {
            std::fs::create_dir(root.join("core")).unwrap();
            let config = if extension == "ts" {
                "tsconfig.json"
            } else {
                "jsconfig.json"
            };
            std::fs::write(
                root.join(config),
                r#"{"compilerOptions":{"allowJs":true,"checkJs":true}}"#,
            )
            .unwrap();
            std::fs::write(
                root.join(format!("core/unit.{extension}")),
                "export const factor = 3;",
            )
            .unwrap();
            (
                root.join(format!("core/badge.{extension}")),
                root.join(format!("src/label.{extension}")),
                root.join(format!("src/page.{extension}")),
                "import { factor } from './unit';\nexport const badge = factor;\n",
                "import { badge } from '../core/badge';\nexport const shown = badge;\n",
                "import { factor } from '../core/unit';\nexport const badge = factor;\n",
                "import { badge } from './label';\nexport const shown = badge;\n",
            )
        };
        std::fs::write(&from, module).unwrap();
        std::fs::write(&caller, page).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace.create_space("Project".into(), vec![root]);
        let task = app.refresh_language_packs();
        finish_reads(&mut app, task).await;
        let task = app.open_file(from.clone());
        finish_reads(&mut app, task).await;
        let request = Request {
            operation: Operation::Move,
            source: Some(from.clone()),
            destination: Some(to.clone()),
        };
        let task = app.update(operations::message(Files::Run(request.clone())));
        finish_reads(&mut app, task).await;
        assert_eq!(
            app.editor
                .renames
                .preview
                .as_ref()
                .expect("file move preview")
                .files
                .len(),
            2
        );
        let _ = app.update(menu::message(Menu::RenameCancel));
        assert!(from.exists() && !to.exists());
        assert_eq!(std::fs::read_to_string(&caller).unwrap(), page);
        let task = app.update(operations::message(Files::Run(request)));
        finish_reads(&mut app, task).await;
        let task = app.update(menu::message(Menu::ApplyRename));
        finish_commit(&mut app, task).await;
        assert!(!from.exists());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), expected_module);
        assert_eq!(std::fs::read_to_string(&caller).unwrap(), expected_page);
        assert_eq!(app.preview().path.as_ref(), Some(&to));
        let id = app.preview().id;
        let task = app.update_editor(Event::Undo(id, false));
        finish_commit(&mut app, task).await;
        assert!(!to.exists());
        assert_eq!(app.preview().path.as_ref(), Some(&from));
        assert_eq!(std::fs::read_to_string(&from).unwrap(), module);
        assert_eq!(std::fs::read_to_string(&caller).unwrap(), page);
        let id = app.preview().id;
        let task = app.update_editor(Event::Undo(id, true));
        finish_commit(&mut app, task).await;
        assert!(!from.exists() && to.exists());
        assert_eq!(app.preview().path.as_ref(), Some(&to));
    }
}

#[tokio::test]
#[ignore = "requires installed language packages, PHPantom, and the project language servers"]
async fn installed_packages_show_inline_types_and_parameter_names_on_source_positions() {
    use crate::domain::language::inlays::Kind;
    let cases = [
        (
            "TypeScript",
            "badge.ts",
            "tsconfig.json",
            "{}",
            "function scaleBy(count: number, factor: number) { return count * factor; }\nlet total = scaleBy(41, 2);",
        ),
        (
            "JavaScript",
            "badge.js",
            "jsconfig.json",
            r#"{"compilerOptions":{"allowJs":true,"checkJs":true}}"#,
            "/** @param {number} count @param {number} factor */\nfunction scaleBy(count, factor) { return count * factor; }\nlet total = scaleBy(41, 2);",
        ),
        (
            "Rust",
            "src/lib.rs",
            "Cargo.toml",
            "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n",
            "fn scale_by(count: i64, factor: i64) -> i64 { count * factor }\npub fn compute() { let total = scale_by(41, 2); }",
        ),
        (
            "Go",
            "badge.go",
            "go.mod",
            "module example.org/badges\n\ngo 1.23\n",
            "package badges\nfunc scaleBy(count, factor int) int { return count * factor }\nfunc compute() int { total := scaleBy(41, 2); return total }",
        ),
        (
            "PHP",
            "badge.php",
            "composer.json",
            "{}",
            "<?php\nfunction scaleBy(int $count, int $factor): int { return $count * $factor; }\n/** @param callable(int): string $callback */\nfunction formatValue(callable $callback): string { return $callback(1); }\n$total = scaleBy(41, 2);\n$formatted = formatValue(fn($value) => strval($value));",
        ),
    ];
    for (language, name, config, settings, text) in cases {
        let directory = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(directory.path()).unwrap();
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        std::fs::write(root.join(config), settings).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace.create_space(language.to_owned(), vec![root]);
        let task = app.refresh_language_packs();
        finish_reads(&mut app, task).await;
        let task = app.open_file(file);
        finish_reads(&mut app, task).await;
        let before = app.editor_buffer().unwrap().content.text();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(40);
        loop {
            let task = app.refresh_diagnostics();
            finish_reads(&mut app, task).await;
            let hints = app
                .current_diagnostic_report()
                .and_then(|r| r.hints.as_ref());
            if let Some(hints) = hints {
                let found = hints.iter().any(|(line, items)| {
                    items.iter().any(|i| {
                        i.kind == Kind::Parameter
                            && i.label.contains("count")
                            && text.lines().nth(*line).unwrap()[i.byte..].starts_with("41")
                    })
                });
                if found && hints.values().flatten().any(|h| h.kind == Kind::Type) {
                    eprintln!("{language} inline labels {hints:?}");
                    break;
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "{language}: {hints:?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        assert_eq!(app.editor_buffer().unwrap().content.text(), before);
        let tab = app.preview().id;
        point(&mut app, "41, 2", 0);
        for _ in 0..2 {
            let _ = app.update_editor(Event::Action(
                tab,
                text_editor::Action::Select(text_editor::Motion::Right),
            ));
        }
        assert_eq!(
            app.editor_buffer().unwrap().content.selection().as_deref(),
            Some("41")
        );
        let _ = app.update_editor(Event::Action(
            tab,
            text_editor::Action::Edit(text_editor::Edit::Insert('7')),
        ));
        assert_eq!(
            app.editor_buffer().unwrap().content.text(),
            before.replace("41, 2", "7, 2")
        );
        let _ = app.update_editor(Event::Undo(tab, false));
        assert_eq!(app.editor_buffer().unwrap().content.text(), before);
        let _ = app.update_editor(Event::Action(tab, text_editor::Action::SelectAll));
        assert_eq!(
            app.editor_buffer().unwrap().content.selection(),
            Some(before)
        );
        let _ = app.update(Message::SetParameterHints(false));
        assert!(app.workspace.preferences.type_hints && !app.workspace.preferences.parameter_hints);
        let _ = app.update(Message::SetParameterHints(true));
        let _ = app.update(Message::SetTypeHints(false));
        assert!(!app.workspace.preferences.type_hints && app.workspace.preferences.parameter_hints);
    }
}

#[tokio::test]
#[ignore = "requires the installed TypeScript package and the prepared sharp native addon fixture"]
async fn installed_typescript_opens_a_native_addons_typed_boundary() {
    use crate::app::{dependencies::Event as Dependencies, editor::documentation};
    let fixtures = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let root = dunce::canonicalize(fixtures.join("native-node")).unwrap();
    let source = root.join("image.mts");
    let declaration = dunce::canonicalize(root.join("node_modules/sharp/lib/index.d.ts")).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Native image metadata".into(), vec![root]);
    app.loaded = true;
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    let open = app.open_file(source.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, ".metadata()", 3);
    let origin = app.current_location().unwrap().position;
    let task = app.update(documentation::Event::AtCaret.message());
    finish_reads(&mut app, task).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|r| r.card.as_ref())
        .unwrap();
    assert_eq!(card.title, "metadata");
    let _ = app.update(documentation::Event::Close.message());
    shortcut(&mut app, false).await;
    if !app.editor.definitions.is_empty() {
        let index = app
            .editor
            .definitions
            .iter()
            .position(|target| {
                target.path == declaration
                    && target
                        .excerpt
                        .as_ref()
                        .is_some_and(|row| excerpt_text(row).contains("metadata()"))
            })
            .expect("the overload that returns image metadata");
        let task = app.update_editor(Event::OpenDefinition(index));
        finish_reads(&mut app, task).await;
    }
    assert_eq!(app.preview().path.as_ref(), Some(&declaration));
    let position = app.current_location().unwrap().position;
    let typed = std::fs::read_to_string(&declaration).unwrap();
    assert!(
        typed
            .lines()
            .nth(position.line as usize)
            .unwrap()
            .contains("metadata(")
    );
    let task = app.navigate_history(false);
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&source));
    assert_eq!(app.current_location().unwrap().position, origin);
    let task = app.update(Message::Dependencies(Dependencies::AtCaret));
    finish_reads(&mut app, task).await;
    let graph = app.dependencies.graph.as_ref().expect("loaded npm graph");
    let package = &graph.packages[app.dependencies.selected.as_ref().expect("native package")];
    assert_eq!(
        (package.name.as_str(), package.version.as_str()),
        ("sharp", "0.34.5")
    );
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
    check_installed_pnpm_imports(&mut app, &root).await;
}

#[tokio::test]
#[ignore = "requires the installed TypeScript package, TypeScript server, and prepared pnpm-versions project"]
async fn installed_typescript_workspace_checks_long_tsx_rename_assets_versions_and_jsdoc() {
    use crate::app::{
        editor::{documentation, menu},
        line_navigation::Event as Line,
    };
    let fixtures = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let root = dunce::canonicalize(fixtures.join("pnpm-versions")).unwrap();
    let project = tempfile::Builder::new()
        .prefix("editor-acceptance-")
        .tempdir_in(root.join("apps/first"))
        .unwrap();
    let folder = project.path();
    let feature = folder.join("feature");
    std::fs::create_dir(&feature).unwrap();
    let login = feature.join("login.tsx");
    let barrel = feature.join("index.ts");
    let page = folder.join("page.tsx");
    let other = folder.join("unrelated.tsx");
    let asset = feature.join("avatar.svg");
    let js = folder.join("format.js");
    let js_caller = folder.join("report.js");
    let alias = "import { format as printLabel } from './format.js';\nprintLabel('report');\n";
    let mut long = String::from("const choices = [\n");
    for i in 0..300 {
        long.push_str(&format!("  <option key={{{i}}}>{i}</option>,\n"));
    }
    long.push_str("];\nexport const Login = () => <><img src=\"./avatar.svg\" /><select>{choices}</select></>;\n");
    let index = "export { Login } from './login';\n";
    let caller = "import { Login } from '@feature';\nexport const Page = () => <Login />;\n";
    let shadow = "export const Login = () => <footer />;\nexport const Other = () => <Login />;\n";
    for (path, data) in [
        (&login, long.as_str()),
        (&barrel, index),
        (&page, caller),
        (&other, shadow),
        (&js_caller, alias),
        (
            &asset,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="5"/></svg>"#,
        ),
        (
            &js,
            "/** @param {string} label */\nexport function format(label) { return label.toUpperCase(); }\nformat('Ada');\n",
        ),
        (
            &folder.join("tsconfig.json"),
            r#"{"extends":"../../../tsconfig.base.json","compilerOptions":{"allowJs":true,"checkJs":true,"baseUrl":".","paths":{"@feature":["feature/index.ts"]}},"include":["**/*"]}"#,
        ),
    ] {
        std::fs::write(path, data).unwrap();
    }

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Web workspace".into(), vec![root.clone()]);
    app.loaded = true;
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "typescript")
    );
    let task = app.open_file(login.clone());
    finish_reads(&mut app, task).await;
    let tab = app.preview().id;
    for (line, marker) in [(152, "<option key={150}>"), (303, "export const Login")] {
        for event in [Line::Open, Line::Changed(line.to_string()), Line::Submit] {
            let _ = app.update(Message::GoToLine(event));
        }
        let buffer = app.editor_buffer().unwrap();
        let at = buffer.content.cursor().position.line;
        assert_eq!(at + 1, line);
        assert!(buffer.content.line(at).unwrap().text.contains(marker));
    }
    let task = app.open_file(page.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "<Login", 3);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&login));
    assert_eq!(app.current_location().unwrap().position.line, 302);
    shortcut(&mut app, false).await;
    let mut usages: Vec<_> = app
        .editor
        .definitions
        .iter()
        .map(|d| (d.path.clone(), d.range.start.line))
        .collect();
    usages.sort();
    assert_eq!(
        usages,
        [(barrel.clone(), 0), (page.clone(), 0), (page.clone(), 1)]
    );
    let _ = app.update_editor(Event::DismissDefinitions);
    preview_symbol_rename(&mut app, "SignIn").await;
    let edits = &app
        .editor
        .renames
        .preview
        .as_ref()
        .expect("rename preview")
        .files;
    let mut names: Vec<_> = edits.iter().map(|f| &f.path).collect();
    names.sort();
    assert_eq!(names, [&barrel, &login, &page]);
    for (path, source) in [(&login, long.as_str()), (&barrel, index), (&page, caller)] {
        assert_eq!(std::fs::read_to_string(path).unwrap(), source);
    }
    let task = app.update_editor(Event::Menu(menu::Event::ApplyRename));
    finish_reads(&mut app, task).await;
    for (path, source) in [(&login, long.as_str()), (&barrel, index), (&page, caller)] {
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            source.replace("Login", "SignIn")
        );
    }
    let task = app.update_editor(Event::Undo(tab, false));
    finish_reads(&mut app, task).await;
    for (path, source) in [
        (&login, long.as_str()),
        (&barrel, index),
        (&page, caller),
        (&other, shadow),
    ] {
        assert_eq!(std::fs::read_to_string(path).unwrap(), source);
    }
    point(&mut app, "./avatar.svg", 4);
    let origin = app.current_location().unwrap().position;
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&asset));
    let task = app.update_editor(Event::NavigateHistory(false));
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&login));
    assert_eq!(app.current_location().unwrap().position, origin);
    check_installed_pnpm_imports(&mut app, &root).await;
    let task = app.open_file(js.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "format('Ada')", 2);
    shortcut(&mut app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&js));
    assert_eq!(app.current_location().unwrap().position.line, 1);
    point(&mut app, "return label", 9);
    let task = app.update(documentation::Event::AtCaret.message());
    finish_reads(&mut app, task).await;
    let card = app
        .editor
        .documentation
        .as_ref()
        .and_then(|d| d.card.as_ref())
        .unwrap();
    assert_eq!(card.title, "label");
    assert!(card.blocks.iter().any(|b| match b {
        documentation::Body::Code { source, .. } => source.contains("label: string"),
        documentation::Body::Markdown(items) => items.iter().any(|item| matches!(item,
            iced::widget::markdown::Item::CodeBlock { code, .. } if code.contains("label: string"))),
        documentation::Body::Plain(text) => text.contains("label: string"),
    }));
    let _ = app.update(documentation::Event::Close.message());
    point(&mut app, "function format", 11);
    preview_symbol_rename(&mut app, "describe").await;
    let plan = app.editor.renames.preview.as_ref().unwrap();
    let imported = plan
        .files
        .iter()
        .find(|edit| edit.path == js_caller)
        .unwrap();
    assert_eq!(
        imported.after.as_str(),
        alias.replacen("format as", "describe as", 1)
    );
    let _ = app.update_editor(Event::Menu(menu::Event::RenameCancel));
    assert_eq!(std::fs::read_to_string(js_caller).unwrap(), alias);
}

async fn preview_symbol_rename(app: &mut App, name: &str) {
    use crate::app::editor::menu;
    for event in [
        menu::Event::Open(app.preview().id, iced::Point::ORIGIN, None),
        menu::Event::Choose(menu::Action::Rename),
        menu::Event::RenameInput(name.into()),
        menu::Event::RenameSubmit,
    ] {
        let task = app.update_editor(Event::Menu(event));
        finish_reads(app, task).await;
    }
}

async fn check_installed_pnpm_imports(app: &mut App, root: &std::path::Path) {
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
        finish_reads(app, task).await;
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
            finish_reads(app, task).await;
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
        finish_reads(app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&app_path));
        assert_eq!(app.current_location().unwrap().position, origin);
    }
    assert_ne!(resolved[0], resolved[1]);
}

#[tokio::test]
#[ignore = "requires the two-version pnpm fixture, TypeScript server and native package reader"]
async fn dependency_panel_opens_the_pnpm_snapshot_of_each_next_import() {
    use crate::{
        app::dependencies::Event as Dependencies, infrastructure::language_server::routing,
    };
    let projects = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let root = dunce::canonicalize(projects.join("pnpm-versions")).unwrap();
    let sources = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let adapter = PathBuf::from(std::env::var_os("IWE_LANGUAGE_ADAPTER").unwrap());
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let profiles = routing::load(vec![(
        sources.join("packages/typescript/language.json"),
        adapter,
        true,
    )])
    .unwrap();
    let _ = app.apply_language_packs(0, root.clone(), Ok(profiles));
    for (member, version) in [("first", "14.2.31"), ("second", "15.3.1")] {
        let owner = root.join("apps").join(member);
        let source = owner.join("App.tsx");
        let open = app.open_file(source.clone());
        finish_reads(&mut app, open).await;
        point(&mut app, "next/script", 2);
        let origin = app.current_location().unwrap().position;
        let open = app.update(Message::Dependencies(Dependencies::AtCaret));
        finish_reads(&mut app, open).await;
        let graph = app.dependencies.graph.as_ref().unwrap();
        let package = &graph.packages[app.dependencies.selected.as_ref().unwrap()];
        assert_eq!(package.name, "next");
        assert_eq!(package.version, version);
        assert_eq!(package.installed_version.as_deref(), Some(version));
        assert_eq!(
            package
                .manifest
                .as_ref()
                .and_then(|p| dunce::canonicalize(p).ok()),
            Some(dunce::canonicalize(owner.join("node_modules/next/package.json")).unwrap())
        );
        assert_eq!(
            graph.packages[app.dependencies.member.as_ref().unwrap()].name,
            format!("qiwe-pnpm-{member}")
        );
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click("Open locked version").unwrap();
        let click = ui
            .into_messages()
            .find(|m| matches!(m, Message::Dependencies(Dependencies::Open(_))))
            .unwrap();
        let open = app.update(click);
        finish_reads(&mut app, open).await;
        let lock = root.join("pnpm-lock.yaml");
        assert_eq!(app.preview().path.as_ref(), Some(&lock));
        let line = app.current_location().unwrap().position.line;
        let text = std::fs::read_to_string(&lock).unwrap();
        assert!(
            text.lines()
                .nth(line as usize)
                .unwrap()
                .contains(&format!("next@{version}("))
        );
        let back = app.navigate_history(false);
        finish_reads(&mut app, back).await;
        assert_eq!(app.preview().path.as_ref(), Some(&source));
        assert_eq!(app.current_location().unwrap().position, origin);
        eprintln!(
            "Verified {member}: next {version} at pnpm-lock.yaml:{}",
            line + 1
        );
    }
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

#[tokio::test]
#[ignore = "requires the Composer fixture, Intelephense and Phpactor"]
async fn composer_method_call_opens_its_contract_implementations_and_call_site() {
    use crate::infrastructure::language_server::routing;
    let root = dunce::canonicalize(
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap()).join("php"),
    )
    .unwrap();
    let packs =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap()).join("packages");
    let profiles = routing::load(
        ["php", "phpactor"]
            .into_iter()
            .map(|id| (packs.join(id).join("language.json"), PathBuf::new(), true))
            .collect(),
    )
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("PHP".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(0, root.clone(), Ok(profiles));
    check_php_contract_navigation(&mut app, &root).await;
}

fn copy_acceptance_project(language: &str, root: &std::path::Path) {
    let templates = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("tests/projects")
        .join(language);
    for entry in ignore::WalkBuilder::new(&templates)
        .standard_filters(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some("target" | "vendor" | ".git" | ".phpunit.cache")
            )
        })
        .build()
    {
        let entry = entry.unwrap();
        let path = entry.path();
        let copy = root.join(path.strip_prefix(&templates).unwrap());
        if path.is_dir() {
            std::fs::create_dir_all(copy).unwrap();
        } else if path.is_file() {
            std::fs::copy(path, copy).unwrap();
        }
    }
}

async fn debug_one_breakpoint(app: &mut App, check: impl Fn(&crate::domain::debugger::Paused)) {
    debug_stops(
        app,
        &[crate::domain::debugger::Movement::Continue],
        |_, info| check(info),
    )
    .await;
}

async fn debug_stops(
    app: &mut App,
    moves: &[crate::domain::debugger::Movement],
    check: impl Fn(usize, &crate::domain::debugger::Paused),
) {
    use crate::{app::editor::debugger, domain::debugger::Update};
    let mut events = iced::futures::stream::SelectAll::new();
    events.extend(iced_test::runtime::task::into_stream(
        app.update(debugger::message(debugger::Event::Start)),
    ));
    let mut stops = 0;
    tokio::time::timeout(std::time::Duration::from_secs(60), async {
        while let Some(action) = events.next().await {
            let iced_test::runtime::Action::Output(message @ Message::Editor(Event::Debugger(_))) =
                action
            else {
                continue;
            };
            let paused = matches!(
                &message,
                Message::Editor(Event::Debugger(debugger::Event::Progress(
                    _,
                    Update::Paused(_)
                )))
            );
            events.extend(iced_test::runtime::task::into_stream(app.update(message)));
            let session = app.current_debugger().unwrap();
            assert!(
                !matches!(&session.phase, debugger::Phase::Error(_)),
                "{:?}",
                session.phase
            );
            if paused {
                assert!(stops < moves.len(), "unexpected debugger stop");
                let debugger::Phase::Paused(info) = &session.phase else {
                    panic!("missing debugger stop")
                };
                check(stops, info);
                let _ = app.update(debugger::message(debugger::Event::Move(moves[stops])));
                stops += 1;
            }
        }
    })
    .await
    .expect("debug session did not finish");
    assert!(
        stops == moves.len()
            && matches!(
                app.current_debugger().unwrap().phase,
                debugger::Phase::Finished
            )
    );
    let _ = app.update(debugger::message(debugger::Event::Close));
}

async fn check_php_contract_navigation(app: &mut App, root: &std::path::Path) {
    use crate::app::editor::definition::Location;
    let caller = root.join("src/BadgePreview.php");
    let contract = root.join("src/BadgeLabel.php");
    let task = app.open_file(caller.clone());
    finish_reads(app, task).await;
    point(app, "->label", 3);
    shortcut(app, false).await;
    assert_eq!(app.preview().path.as_ref(), Some(&contract));
    assert!(
        app.editor
            .languages
            .lock()
            .await
            .navigation_support(root, &contract)
            .implementation
    );
    let task = app.update_editor(Event::NavigateTo(Location::Implementation));
    finish_reads(app, task).await;
    let mut names = app
        .editor
        .definitions
        .iter()
        .map(|d| d.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["LongLabel.php", "ShortLabel.php"]);
    let task = app.update_editor(Event::OpenDefinition(0));
    finish_reads(app, task).await;
    let task = app.update_editor(Event::NavigateHistory(false));
    finish_reads(app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&contract));
    shortcut(app, false).await;
    let index = app
        .editor
        .definitions
        .iter()
        .position(|d| d.path == caller)
        .expect("caller usage");
    let task = app.update_editor(Event::OpenDefinition(index));
    finish_reads(app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&caller));
    assert_eq!(app.current_location().unwrap().position.line, 9);
}

#[tokio::test]
#[ignore = "requires installed PHP and Phpactor packages, Composer, PHPUnit PHAR, PHP Debug and Xdebug"]
async fn installed_composer_workspace_renames_the_contract_runs_one_test_and_stops_in_xdebug() {
    use crate::{
        app::{
            dependencies::Event as Dependency,
            editor::{menu, run_tests},
        },
        domain::language::dependencies::{Origin, SourceKind},
        infrastructure::language_server::run_tests::Outcome,
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    copy_acceptance_project("php", &root);
    let installed = std::process::Command::new("composer")
        .args(["install", "--no-interaction", "--no-progress"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    std::fs::create_dir_all(root.join("vendor/bin")).unwrap();
    std::fs::copy(
        std::env::var_os("IWE_TEST_PHPUNIT_PHAR").unwrap(),
        root.join("vendor/bin/phpunit"),
    )
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("PHP".into(), vec![root.clone()]);
    app.loaded = true;
    let packs = app.refresh_language_packs();
    finish_reads(&mut app, packs).await;
    for name in ["php", "phpactor"] {
        assert!(
            app.editor
                .packs
                .iter()
                .any(|p| p.enabled && p.profile.id == name)
        );
    }
    check_php_contract_navigation(&mut app, &root).await;
    let library = root.join("vendor/fixture/badges/src/Badge.php");
    for (file, marker, offset, expected) in [
        (library.clone(), "class Badge", 8, "fixture/badges"),
        (root.join("src/Storage.php"), "->getAttribute", 5, "ext-pdo"),
    ] {
        let open = app.open_file(file.clone());
        finish_reads(&mut app, open).await;
        point(&mut app, marker, offset);
        let request = app.update(Message::Dependencies(Dependency::AtCaret));
        finish_reads(&mut app, request).await;
        let graph = app
            .dependencies
            .graph
            .as_ref()
            .expect("composer project graph");
        let selected = app
            .dependencies
            .selected
            .as_ref()
            .expect("selected package");
        let package = &graph.packages[selected];
        assert_eq!(package.name, expected, "{file:?}");
        let label = if expected == "ext-pdo" {
            assert_eq!(package.origin, Origin::Extension);
            assert!(matches!(package.source_kind, Some(SourceKind::Stub)));
            "Open API stub"
        } else {
            assert_eq!(package.version, "1.2.3");
            assert_eq!(package.installed_version.as_deref(), Some("1.2.3"));
            assert_eq!(
                package.locked.as_ref().unwrap().path,
                root.join("composer.lock")
            );
            "Open source"
        };
        let target = package.source.clone().unwrap();
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1200., 850.), app.view());
        ui.click(label).unwrap();
        let open = ui
            .into_messages()
            .find(|m| matches!(m, Message::Dependencies(Dependency::Open(_))))
            .unwrap();
        let task = app.update(open);
        finish_reads(&mut app, task).await;
        assert_eq!(
            app.preview()
                .path
                .as_ref()
                .and_then(|p| dunce::canonicalize(p).ok()),
            Some(dunce::canonicalize(target).unwrap())
        );
    }
    let contract = root.join("src/BadgeLabel.php");
    let open = app.open_file(contract.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "function label", 10);
    let tab = app.preview().id;
    preview_symbol_rename(&mut app, "caption").await;
    let plan = app
        .editor
        .renames
        .preview
        .as_ref()
        .expect("interface method rename preview");
    let originals: std::collections::BTreeMap<_, _> = [
        "BadgeLabel.php",
        "BadgePreview.php",
        "LongLabel.php",
        "ShortLabel.php",
    ]
    .into_iter()
    .map(|name| {
        let path = root.join("src").join(name);
        let source = std::fs::read_to_string(&path).unwrap();
        (path, source)
    })
    .collect();
    let mut changes: Vec<_> = plan.files.iter().map(|edit| &edit.path).collect();
    changes.sort();
    assert_eq!(changes, originals.keys().collect::<Vec<_>>());
    let commit = app.update_editor(Event::Menu(menu::Event::ApplyRename));
    finish_reads(&mut app, commit).await;
    for (file, source) in &originals {
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            source.replace("label(", "caption(")
        );
    }
    let test = root.join("tests/BadgePreviewTest.php");
    let open = app.open_file(test.clone());
    finish_reads(&mut app, open).await;
    point(&mut app, "self::assertSame('Ada'", 8);
    let line = app.editor_buffer().unwrap().content.cursor().position.line as u32;
    let run = app.update(run_tests::message(run_tests::Event::AtCaret));
    finish_reads(&mut app, run).await;
    let session = app.current_test().unwrap();
    assert_eq!(session.selected.as_ref().unwrap().name, "testShortLabel");
    assert!(
        matches!(&session.phase, run_tests::Phase::Result(r) if r.outcome == Outcome::Passed
        && r.output.contains("OK (1 test, 1 assertion)")),
        "{:?}",
        session.phase
    );
    let _ = app.update(run_tests::message(run_tests::Event::Close));
    debug_one_breakpoint(&mut app, |info| {
        assert_eq!(info.frames[0].source, Some((test.clone(), line)));
        assert!(info.frames.iter().any(|f| f.name.contains("testShortLabel")));
        assert!(info.locals.iter().any(|(key, value)| key.trim_start_matches('$') == "value" && value.contains("Ada")), "{:?}", info.locals);
    }).await;
    let open = app.open_file(contract);
    finish_reads(&mut app, open).await;
    let undo = app.update_editor(Event::Undo(tab, false));
    finish_reads(&mut app, undo).await;
    for (file, source) in originals {
        assert_eq!(std::fs::read_to_string(file).unwrap(), source);
    }
}

#[tokio::test]
async fn declaration_jumps_align_at_the_top_and_history_restores_the_previous_viewport() {
    fn declaration(path: &std::path::Path, position: Position) -> Definition {
        Definition {
            path: path.to_owned(),
            range: crate::domain::language::Range {
                start: position,
                end: position,
            },
            context: None,
            excerpt: None,
        }
    }
    fn layout_top(app: &App) -> usize {
        let _layout =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        app.editor_buffer()
            .unwrap()
            .content
            .with_editor(|editor| editor.buffer().scroll().line)
    }
    let project = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(project.path()).unwrap();
    let source = root.join("caller.ts");
    let target = root.join("library.ts");
    let text = (0..180)
        .map(|i| format!("export const name{i} = {i};\n"))
        .collect::<String>();
    std::fs::write(&source, &text).unwrap();
    std::fs::write(&target, &text).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.create_space("Viewport".into(), vec![root]);
    app.loaded = true;
    let task = app.open_file(source.clone());
    finish_reads(&mut app, task).await;
    point(&mut app, "name33 =", 1);
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .content
        .restore_top_line(19, |editor| editor.buffer().scroll().line);
    assert_eq!(layout_top(&app), 19);
    let start = app.current_location().unwrap().position;
    for (path, row) in [(&source, 47), (&target, 96), (&source, 0)] {
        let position = Position {
            line: row,
            character: 13,
        };
        let task = app.jump_to_definition(declaration(path, position));
        finish_reads(&mut app, task).await;
        assert_eq!(layout_top(&app), row as usize);
        let cut = app
            .editor_buffer()
            .unwrap()
            .content
            .with_editor(|editor| editor.buffer().scroll().vertical);
        assert!(cut.abs() < 1., "Declaration clipped by {cut} pixels");
        assert_eq!(app.current_location().unwrap().position, position);
        let back = app.navigate_history(false);
        finish_reads(&mut app, back).await;
        assert_eq!(layout_top(&app), 19);
        assert_eq!(app.current_location().unwrap().position, start);
        let forward = app.navigate_history(true);
        finish_reads(&mut app, forward).await;
        assert_eq!(layout_top(&app), row as usize);
        let back = app.navigate_history(false);
        finish_reads(&mut app, back).await;
        assert_eq!(layout_top(&app), 19);
    }
    let reopen = app.jump_to_definition(declaration(&source, start));
    finish_reads(&mut app, reopen).await;
    assert_eq!(layout_top(&app), start.line as usize);

    let last = Position {
        line: 179,
        character: 13,
    };
    let task = app.jump_to_definition(declaration(&target, last));
    finish_reads(&mut app, task).await;
    assert!(layout_top(&app) < last.line as usize);
    assert_eq!(app.current_location().unwrap().position, last);
    assert!(app.editor_buffer().unwrap().content.with_editor(|editor| {
        editor
            .buffer()
            .layout_runs()
            .any(|run| run.line_i == last.line as usize)
    }));
    let short = source.with_file_name("short.ts");
    std::fs::write(&short, "// A short file\nexport const badge = 1;").unwrap();
    let position = Position {
        line: 1,
        character: 13,
    };
    let task = app.jump_to_definition(declaration(&short, position));
    finish_reads(&mut app, task).await;
    assert_eq!(layout_top(&app), 0);
    assert_eq!(app.current_location().unwrap().position, position);
}

#[path = "performance/tests.rs"]
mod performance;

#[path = "refactors/tests.rs"]
mod refactors;

#[path = "project_tools/tests.rs"]
mod project_tools;

#[tokio::test]
#[ignore = "requires installed PHP and Phpactor packages and a prepared QIWE_TEST_PHP_QUALITY_PROJECT"]
async fn php_project_tools_check_the_draft_and_format_it_with_the_project_rules() {
    let root =
        dunce::canonicalize(std::env::var_os("QIWE_TEST_PHP_QUALITY_PROJECT").unwrap()).unwrap();
    let path = root.join("Quality.php");
    let baseline = std::fs::read_to_string(&path).unwrap();
    let draft = baseline.replace(
        "if (is_numeric($value)) {\n        return (int) $value;\n    }",
        "if(is_numeric($value)){return $value;}",
    );
    assert_ne!(draft, baseline);
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Shop".into(), vec![root]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "phpactor")
    );
    let task = app.open_file(path.clone());
    finish_reads(&mut app, task).await;
    let tab = app.preview().id;
    let task = app.update_editor(Event::Replace(tab, draft.clone()));
    finish_reads(&mut app, task).await;
    tokio::time::timeout(std::time::Duration::from_secs(50), async {
        loop {
            let task = app.update_editor(Event::RefreshDiagnostics);
            finish_reads(&mut app, task).await;
            if let Some(report) = app.current_diagnostic_report() {
                let diagnostics = &report.diagnostics;
                if ["phpstan", "phpcs", "php-cs-fixer"]
                    .iter()
                    .all(|s| diagnostics.iter().any(|d| d.source.as_deref() == Some(*s)))
                {
                    assert!(
                        diagnostics
                            .iter()
                            .any(|d| d.source.as_deref() == Some("phpstan")
                                && d.message.contains("return")
                                && d.range.start.line == 4)
                    );
                    for (i, diagnostic) in diagnostics.iter().enumerate() {
                        assert!(!diagnostics[..i].contains(diagnostic));
                    }
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "missing configured diagnostics: {:?}",
            app.current_diagnostic_report().map(|r| &r.diagnostics)
        )
    });
    let task = app.update_editor(Event::Format);
    finish_reads(&mut app, task).await;
    let formatted = app.editor_buffer().unwrap().document.text.clone();
    assert!(
        formatted.contains("if (is_numeric($value)) {\n"),
        "{formatted}"
    );
    assert!(formatted.contains("return $value;"), "{formatted}");
    let task = app.update_editor(Event::Undo(tab, false));
    finish_reads(&mut app, task).await;
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), draft);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
}

#[tokio::test]
#[ignore = "requires installed PHP and Psalm packages and QIWE_TEST_PSALM_PROJECT"]
async fn psalm_checks_each_unsaved_revision_with_the_projects_installed_analyzer() {
    let root = dunce::canonicalize(std::env::var_os("QIWE_TEST_PSALM_PROJECT").unwrap()).unwrap();
    let path = root.join("Quality.php");
    let baseline = std::fs::read_to_string(&path).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Shop".into(), vec![root]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "psalm")
    );
    let task = app.open_file(path.clone());
    finish_reads(&mut app, task).await;
    let tab = app.preview().id;
    for (draft, expected_line) in [
        (
            baseline.replace("return (int) $value;", "return $value;"),
            Some(5),
        ),
        (baseline.replace("return 0;", "return 'missing';"), Some(7)),
        (baseline.clone(), None),
    ] {
        let task = app.update_editor(Event::Replace(tab, draft.clone()));
        finish_reads(&mut app, task).await;
        tokio::time::timeout(std::time::Duration::from_secs(35), async {
            loop {
                let task = app.update_editor(Event::RefreshDiagnostics);
                finish_reads(&mut app, task).await;
                if let Some(report) = app
                    .current_diagnostic_report()
                    .filter(|report| !report.failed)
                {
                    assert_eq!(report.text.as_str(), draft);
                    let mut errors = report
                        .diagnostics
                        .iter()
                        .filter(|d| d.source.as_deref() == Some("psalm"));
                    if match expected_line {
                        Some(line) => errors.any(|d| {
                            d.range.start.line == line
                                && d.message.to_lowercase().contains("return")
                        }),
                        None => errors.next().is_none(),
                    } {
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "Psalm report at {expected_line:?}: {:?}",
                app.current_diagnostic_report().map(|r| &r.diagnostics)
            )
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
    }
}

#[tokio::test]
#[ignore = "requires a signed Go package, gopls, a race-enabled Go SDK and QIWE_TEST_GO_MODES_PROJECT"]
async fn go_editor_runs_benchmarks_package_fuzz_and_race_checks() {
    use crate::app::editor::run_tests::{self, Event as Run, Phase};
    use crate::infrastructure::language_server::run_tests::{Mode, Outcome};
    let root =
        dunce::canonicalize(std::env::var_os("QIWE_TEST_GO_MODES_PROJECT").unwrap()).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Modes".into(), vec![root.clone()]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "go")
    );
    let task = app.open_file(root.join("modes_test.go"));
    finish_reads(&mut app, task).await;
    for (marker, alternative, needle) in [
        ("BenchmarkLabel", None, "ns/op"),
        ("TestLabel", Some(Mode::Race), "race detector enabled: true"),
        ("TestLabel", Some(Mode::Package), "sibling ran"),
        ("FuzzLabel", Some(Mode::Fuzz), "fuzz:"),
    ] {
        point(&mut app, marker, 1);
        let task = app.update(run_tests::message(Run::AtCaret));
        finish_reads(&mut app, task).await;
        let session = app.current_test().unwrap();
        assert!(
            matches!(&session.phase, Phase::Result(r) if r.outcome == Outcome::Passed),
            "{marker}: {:?}",
            session.phase
        );
        if marker == "TestLabel" {
            assert!(
                matches!(&session.phase, Phase::Result(r) if !r.output.contains("sibling ran") && r.output.contains("race detector enabled: false"))
            );
        }
        if let Some(mode) = alternative {
            let task = app.update(run_tests::message(Run::ChooseMode(Some(mode))));
            finish_reads(&mut app, task).await;
            assert_eq!(app.current_test().unwrap().mode, Some(mode));
        }
        let phase = &app.current_test().unwrap().phase;
        assert!(
            matches!(phase, Phase::Result(r) if r.outcome == Outcome::Passed && r.output.contains(needle)),
            "{marker} {alternative:?}: {phase:?}"
        );
        if alternative == Some(Mode::Race) {
            let task = app.update(run_tests::message(Run::Again));
            finish_reads(&mut app, task).await;
            assert!(
                matches!(&app.current_test().unwrap().phase, Phase::Result(r) if r.outcome == Outcome::Passed && r.output.contains(needle))
            );
        }
        let _ = app.update(run_tests::message(Run::Close));
    }
}

#[tokio::test]
#[ignore = "requires the signed PHP package and Composer-installed QIWE_TEST_PEST_PROJECT"]
async fn php_editor_runs_the_selected_pest_case_and_named_phpunit_or_pest_data_set() {
    use crate::app::editor::run_tests::{self, Event as Run, Phase};
    use crate::infrastructure::language_server::run_tests::Outcome;
    let root = dunce::canonicalize(std::env::var_os("QIWE_TEST_PEST_PROJECT").unwrap()).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Shop".into(), vec![root.clone()]);
    let task = app.refresh_language_packs();
    finish_reads(&mut app, task).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "php")
    );
    for (path, marker, expected, count) in [
        (
            "BadgeTest.php",
            "expect(strlen",
            "`catalog` → it keeps a label",
            "2 passed",
        ),
        (
            "BadgeTest.php",
            "'long.+[x]'",
            "`catalog` → it keeps a label with data set \"dataset \"long.+[x]\"\"",
            "1 passed",
        ),
        (
            "UnitLabelTest.php",
            "'long.+[x]'",
            "testLabel with data set \"long.+[x]\"",
            "1 test, 1 assertion",
        ),
    ] {
        let task = app.open_file(root.join("tests").join(path));
        finish_reads(&mut app, task).await;
        point(&mut app, marker, 1);
        let task = app.update(run_tests::message(Run::AtCaret));
        finish_reads(&mut app, task).await;
        let s = app.current_test().unwrap();
        assert_eq!(
            s.selected.as_ref().map(|t| t.name.as_str()),
            Some(expected),
            "{path}: {:?}",
            s.phase
        );
        assert!(
            matches!(&s.phase, Phase::Result(r) if r.outcome == Outcome::Passed && r.output.contains(count)),
            "{path}: {:?}",
            s.phase
        );
        let _ = app.update(run_tests::message(Run::Close));
    }
}

#[tokio::test]
#[ignore = "requires installed PHP support, Composer, PHP with PDO, and IWE_LANGUAGE_PACK_SOURCES"]
async fn composer_panel_distinguishes_real_interpreter_missing_extension_and_platform_override() {
    use crate::i18n::Key;
    use crate::{
        app::dependencies::Event as Dependencies,
        domain::{
            language::dependencies::{Origin, PlatformStatus},
            workspace::FilePanel,
        },
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    copy_acceptance_project("php-platform", &root);
    let file = root.join("composer.json");
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.workspace
            .create_space("Platform".into(), vec![root.clone()]);
        let packs = app.refresh_language_packs();
        finish_reads(&mut app, packs).await;
        let open = app.open_file(file.clone());
        finish_reads(&mut app, open).await;
        let panel = app.update(Message::SelectFilePanel(FilePanel::Dependencies));
        finish_reads(&mut app, panel).await;
        let graph = app.dependencies.graph.as_ref().unwrap();
        let php = &graph.packages["php"];
        assert_eq!(php.origin, Origin::Runtime);
        let runtime = php.interpreter.as_ref().unwrap();
        let version = std::process::Command::new(&runtime.executable)
            .args(["-n", "-r", "echo PHP_VERSION;"])
            .output()
            .unwrap();
        assert!(version.status.success());
        assert_eq!(runtime.version.as_bytes(), version.stdout);
        assert!(matches!(php.platform_status, Some(PlatformStatus::Failed)));
        assert!(matches!(
            graph.packages["ext-qiwe-unavailable"].platform_status,
            Some(PlatformStatus::Missing)
        ));
        assert!(matches!(
            graph.packages["ext-pdo"].platform_status,
            Some(PlatformStatus::Success)
        ));
        let member = &graph.packages[app.dependencies.member.as_ref().unwrap()];
        assert_eq!(
            member.interpreter.as_ref().unwrap().executable,
            runtime.executable
        );
        let path = runtime.executable.display().to_string();
        for (package, status) in [
            ("php", Key::DependencyPlatformIncompatible),
            ("ext-qiwe-unavailable", Key::DependencyPlatformMissing),
            ("ext-pdo", Key::DependencyPlatformCompatible),
        ] {
            let _ = app.update(Message::Dependencies(Dependencies::Select(package.into())));
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1200., 900.),
                app.view(),
            );
            assert!(ui.find(app.i18n.text(status)).is_ok());
            if package == "php" {
                assert!(ui.find(app.i18n.text(Key::DependencyInterpreter)).is_ok());
                assert!(ui.find(path.as_str()).is_ok());
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires installed Rust support, Cargo, rust-analyzer and IWE_LANGUAGE_PACK_SOURCES"]
async fn cargo_runs_the_selected_documentation_block_and_example_with_project_features() {
    use crate::{
        app::editor::run_tests::{self, Event as Run, Phase},
        domain::language::build_options::BuildOption,
        infrastructure::language_server::run_tests::Outcome,
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    copy_acceptance_project("rust-targets", &root);
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Targets".into(), vec![root.clone()]);
    app.workspace
        .preferences
        .build_selections
        .entry(root.clone())
        .or_default()
        .insert(BuildOption::CargoFeatures, vec!["bright".into()]);
    let refresh = app.refresh_language_packs();
    finish_reads(&mut app, refresh).await;
    for (file, marker, pass, output) in [
        ("src/lib.rs", "assert_eq!", true, "1 passed"),
        ("src/lib.rs", "sibling block", false, "sibling block ran"),
        (
            "src/lib.rs",
            "missing_example_name",
            true,
            "compile fail ... ok",
        ),
        ("examples/badge.rs", "println!", true, "Badge bright"),
    ] {
        let open = app.open_file(root.join(file));
        finish_reads(&mut app, open).await;
        let warm = app.update_editor(Event::RefreshDiagnostics);
        finish_reads(&mut app, warm).await;
        point(&mut app, marker, 1);
        let run = app.update(run_tests::message(Run::AtCaret));
        finish_reads(&mut app, run).await;
        let session = app.current_test().unwrap();
        assert!(
            matches!(&session.phase,Phase::Result(report) if report.outcome==if pass {Outcome::Passed}else{Outcome::Failed} && report.output.contains(output)),
            "{file} {marker}: {:?}",
            session.phase
        );
        if file.starts_with("examples/") {
            assert!(session.selected.as_ref().unwrap().is_executable());
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1200., 800.),
                app.view(),
            );
            assert!(
                ui.find(app.i18n.text(crate::i18n::Key::TargetFinished))
                    .is_ok()
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires installed Rust and Go packages, rust-analyzer, Cargo, Go and gopls"]
async fn rust_and_go_actions_implement_contracts_fill_patterns_and_resolve_imports_in_the_editor() {
    use crate::app::editor::actions;
    for rust in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let (file, source) = if rust {
            std::fs::create_dir(root.join("src")).unwrap();
            std::fs::write(
                root.join("Cargo.toml"),
                "[package]\nname='project-actions'\nedition='2021'\nversion='0.1.0'\n",
            )
            .unwrap();
            (
                "src/lib.rs",
                "pub trait Label { fn label(&self) -> &str; }\npub struct Badge;\nimpl Label for Badge {}\npub enum State { Ready, Idle }\npub fn text(s: State) -> i32 { match s { State::Ready => 1 } }\npub fn names() -> HashMap<u32, bool> { todo!() }\n",
            )
        } else {
            std::fs::write(root.join("go.mod"), "module example.org/actions\ngo 1.23\n").unwrap();
            (
                "badge.go",
                "package actions\ntype Label interface { Label() string }\ntype Badge struct { Name string; Count int }\nvar _ Label = (*Badge)(nil)\nfunc Make() Badge { return Badge{} }\n",
            )
        };
        let path = root.join(file);
        std::fs::write(&path, source).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace
            .create_space("Actions".into(), vec![root.clone()]);
        let packs = app.refresh_language_packs();
        finish_reads(&mut app, packs).await;
        let open = app.open_file(path);
        finish_reads(&mut app, open).await;
        let actions: &[(&str, &[&str], &str)] = if rust {
            &[
                ("Badge {}", &["implement missing members"], "fn label("),
                ("match s", &["fill match arms"], "State::Idle =>"),
                (
                    "HashMap",
                    &["import", "std::collections::hashmap"],
                    "use std::collections::HashMap;",
                ),
            ]
        } else {
            &[
                ("(*Badge)", &["declare missing methods"], "Label() string"),
                ("Badge{}", &["fill badge"], "Count:"),
            ]
        };
        for (marker, words, expected) in actions {
            let start = app.editor_buffer().unwrap().document.text.clone();
            let refresh = app.update_editor(Event::RefreshDiagnostics);
            finish_reads(&mut app, refresh).await;
            point(&mut app, marker, 1);
            let request = app.update(actions::message(actions::Event::AtCaret));
            finish_reads(&mut app, request).await;
            choose_code_edit(&mut app, words).await;
            let result = app.editor_buffer().unwrap().document.text.clone();
            assert_ne!(result, start);
            assert!(result.contains(expected), "{words:?}: {result}");
            let save = app.update_editor(Event::Save);
            finish_reads(&mut app, save).await;
        }
        let compile = std::process::Command::new(if rust { "cargo" } else { "go" })
            .arg(if rust { "check" } else { "test" })
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stderr)
        );
    }
}
