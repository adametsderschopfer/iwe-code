use super::*;
use crate::{
    app::editor::actions::{self, Event as Action},
    infrastructure::editor::workspace_edits::Plan,
};
use iced_test::runtime::{Action as Runtime, task::into_stream};

async fn review_action(app: &mut App, action: &str, apply: bool, mut inspect: impl FnMut(&Plan)) {
    let task = app.update(actions::message(Action::AtCaret));
    finish_reads(app, task).await;
    let browser = app.editor.actions.as_ref().expect("code actions");
    let index = browser
        .choices
        .iter()
        .position(|a| a.title == action)
        .unwrap_or_else(|| {
            panic!(
                "missing {action}: {:?}",
                browser.choices.iter().map(|a| &a.title).collect::<Vec<_>>()
            )
        });
    let task = app.update(actions::message(Action::Choose(browser.id, index)));
    let mut pending = iced::futures::stream::SelectAll::new();
    pending.extend(into_stream(task));
    let mut reviewed = false;
    tokio::time::timeout(std::time::Duration::from_secs(40), async {
        while let Some(event) = pending.next().await {
            let Runtime::Output(
                message @ Message::Editor(
                    Event::SessionResult(..)
                    | Event::Actions(..)
                    | Event::Menu(crate::app::editor::menu::Event::Committed(..)),
                ),
            ) = event
            else {
                continue;
            };
            if matches!(
                message,
                Message::Editor(Event::Menu(crate::app::editor::menu::Event::Committed(..)))
            ) {
                let _tree_watch = app.update(message);
                continue;
            }
            pending.extend(into_stream(app.update(message)));
            if let Some(browser) = &app.editor.actions
                && let Some(plan) = &browser.preview
            {
                inspect(plan);
                reviewed = true;
                pending.extend(into_stream(app.update(actions::message(if apply {
                    Action::Apply(browser.id)
                } else {
                    Action::Close
                }))));
            }
        }
    })
    .await
    .expect("server completed the reviewed refactoring");
    assert!(reviewed, "{action}");
}

#[tokio::test]
#[ignore = "requires installed TypeScript and Go packages and their project language servers"]
async fn signature_refactor_reviews_the_declaration_and_callers_and_undoes_together() {
    for (extension, action, marker, expected_signature, expected_call) in [
        (
            "ts",
            "Convert parameters to destructured object",
            "badge",
            "badge({",
            "badge({count:3,factor:9})",
        ),
        (
            "go",
            "Move parameter right",
            "count",
            "Badge(unused,countint)",
            "Badge(9,3)",
        ),
        (
            "go",
            "Remove unused parameter",
            "unused",
            "Badge(countint)",
            "Badge(3)",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let (config, manifest, definition, usage) = if extension == "ts" {
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true}}"#,
                "export function badge(count: number, factor: number) { return count * factor; }\n",
                "import { badge } from './badge';\nexport const marked = badge(3, 9);\n",
            )
        } else {
            (
                "go.mod",
                "module example.org/shop\ngo 1.23\n",
                "package shop\nfunc Badge(count int, unused int) int { return count }\n",
                "package shop\nfunc Shown() int { return Badge(3, 9) }\n",
            )
        };
        let declaration = root.join(format!("badge.{extension}"));
        let caller = root.join(format!("shop.{extension}"));
        std::fs::write(root.join(config), manifest).unwrap();
        std::fs::write(&caller, usage).unwrap();
        std::fs::write(&declaration, definition).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace.create_space("Shop".into(), vec![root]);
        let task = app.refresh_language_packs();
        finish_reads(&mut app, task).await;
        let task = app.open_file(declaration.clone());
        finish_reads(&mut app, task).await;
        let tab = app.preview().id;
        point(&mut app, marker, 1);
        review_action(&mut app, action, true, |plan| {
            assert_eq!(plan.files.len(), 2);
            assert!(plan.files.iter().any(|f| f.path == caller));
            assert!(plan.files.iter().any(|f| f.path == declaration));
            assert_eq!(std::fs::read_to_string(&caller).unwrap(), usage);
        })
        .await;
        let compact = |text: &str| text.split_whitespace().collect::<String>();
        let signature = compact(&app.editor_buffer().unwrap().document.text);
        let call = compact(&std::fs::read_to_string(&caller).unwrap());
        assert!(
            signature.contains(expected_signature),
            "{action}: {signature}"
        );
        assert!(call.contains(expected_call), "{action}: {call}");
        let undo = app.update_editor(Event::Undo(tab, false));
        finish_reads(&mut app, undo).await;
        assert_eq!(
            app.editor_buffer().unwrap().document.text.as_str(),
            definition
        );
        assert_eq!(std::fs::read_to_string(&caller).unwrap(), usage);
    }
}

#[tokio::test]
#[ignore = "requires installed TypeScript and Go packages with typescript-language-server, tsc and gopls"]
async fn moving_declarations_creates_files_only_after_review_and_undo_removes_them() {
    for extension in ["ts", "js", "tsx", "go"] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let (action, source, caller, manifest, configuration) = match extension {
            "go" => (
                "Extract declarations to new file",
                "package shop\nconst Mode = 1\nfunc Badge() string { return \"done\" }\n",
                "package shop\nfunc Shown() string { return Badge() }\n",
                "go.mod",
                "module example.org/shop\ngo 1.23\n",
            ),
            "tsx" => (
                "Move to a new file",
                "export const mode = 1;\nexport function Badge() { return <button>done</button>; }\n",
                "import { Badge } from './original';\nexport const shown = <Badge />;\n",
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"jsx":"preserve","noEmit":true}}"#,
            ),
            _ => (
                "Move to a new file",
                "export const mode = 1;\nexport function Badge() { return 'done'; }\n",
                "import { Badge } from './original';\nexport const shown = Badge();\n",
                if extension == "js" {
                    "jsconfig.json"
                } else {
                    "tsconfig.json"
                },
                r#"{"compilerOptions":{"strict":true,"allowJs":true,"checkJs":true,"noEmit":true}}"#,
            ),
        };
        let declaration = root.join(format!("original.{extension}"));
        let consumer = root.join(format!("consumer.{extension}"));
        std::fs::write(root.join(manifest), configuration).unwrap();
        if extension == "tsx" {
            std::fs::write(
                root.join("jsx.d.ts"),
                "declare namespace JSX { interface IntrinsicElements { button: unknown } }\n",
            )
            .unwrap();
        }
        std::fs::write(&declaration, source).unwrap();
        std::fs::write(&consumer, caller).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace
            .create_space("Shop".into(), vec![root.clone()]);
        let task = app.refresh_language_packs();
        finish_reads(&mut app, task).await;
        let task = app.open_file(declaration.clone());
        finish_reads(&mut app, task).await;
        let tab = app.preview().id;
        let mut new_path = None;
        for apply in [false, true] {
            point(&mut app, "Badge", 1);
            review_action(&mut app, action, apply, |plan| {
                let new = plan
                    .files
                    .iter()
                    .find(|f| f.created)
                    .expect("new declaration");
                assert!(!new.path.exists(), "preview wrote {}", new.path.display());
                assert!(new.after.contains("Badge"));
                assert_eq!(std::fs::read_to_string(&declaration).unwrap(), source);
                assert_eq!(std::fs::read_to_string(&consumer).unwrap(), caller);
                new_path = Some(new.path.clone());
            })
            .await;
            assert_eq!(new_path.as_ref().unwrap().is_file(), apply);
        }
        let new_path = new_path.unwrap();
        assert!(
            std::fs::read_to_string(&new_path)
                .unwrap()
                .contains("Badge")
        );
        assert!(
            !std::fs::read_to_string(&declaration)
                .unwrap()
                .contains("Badge")
        );
        if extension != "go" {
            assert!(
                !std::fs::read_to_string(&consumer)
                    .unwrap()
                    .contains("./original")
            );
        }
        let mut check = if extension == "go" {
            let mut command = std::process::Command::new("go");
            command.args(["test", "./..."]);
            command
        } else {
            let mut command = std::process::Command::new("tsc");
            command.args(["--noEmit", "-p", manifest]);
            command
        };
        let output = check.current_dir(&root).output().unwrap();
        assert!(
            output.status.success(),
            "{extension}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let task = app.open_file(new_path.clone());
        finish_reads(&mut app, task).await;
        let task = app.update_editor(Event::Undo(app.preview().id, false));
        finish_commit(&mut app, task).await;
        assert!(!new_path.exists());
        assert!(
            !app.tabs
                .files
                .iter()
                .any(|t| t.path.as_ref() == Some(&new_path))
        );
        assert_eq!(std::fs::read_to_string(&consumer).unwrap(), caller);
        assert_eq!(std::fs::read_to_string(&declaration).unwrap(), source);
        let task = app.update_editor(Event::Undo(tab, true));
        finish_commit(&mut app, task).await;
        assert!(new_path.is_file());
    }
}

#[tokio::test]
#[ignore = "requires installed React and TypeScript packages and IWE_TEST_REACT_PROJECT with react, react-dom, @types/react and typescript"]
async fn extracting_react_markup_preserves_rendered_html_types_and_undo() {
    let fixture = std::path::PathBuf::from(std::env::var_os("IWE_TEST_REACT_PROJECT").unwrap());
    for (extension, language, title) in [
        ("tsx", Language::English, "Extract React component"),
        ("jsx", Language::Russian, "Извлечь компонент React"),
        ("tsx", Language::Spanish, "Extraer componente React"),
    ] {
        let temp = tempfile::Builder::new()
            .prefix("extract-")
            .tempdir_in(&fixture)
            .unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let path = root.join(format!("Badge.{extension}"));
        std::fs::write(
            root.join("package.json"),
            r#"{"private":true,"dependencies":{"react":"19.1.0"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("tsconfig.json"),r#"{"compilerOptions":{"strict":true,"allowJs":true,"checkJs":true,"jsx":"react-jsx","module":"commonjs","target":"es2022","outDir":"dist"},"include":["Badge.*"]}"#).unwrap();
        let selected = r#"<button title={label} onClick={event => event.currentTarget.focus()}>{label}</button>"#;
        let signature = if extension == "tsx" {
            "export function Badge({label}: {label: string})"
        } else {
            "/** @param {{label: string}} props */\nexport function Badge({label})"
        };
        let source = format!("{signature} {{\n  return <main>{selected}</main>;\n}}\n");
        std::fs::write(&path, &source).unwrap();
        let compile_and_render = || {
            let compile = std::process::Command::new("node")
                .arg(fixture.join("node_modules/typescript/bin/tsc"))
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(
                compile.status.success(),
                "{}{}",
                String::from_utf8_lossy(&compile.stdout),
                String::from_utf8_lossy(&compile.stderr)
            );
            let render=std::process::Command::new("node").args(["-e",r#"let React=require("react"); process.stdout.write(require("react-dom/server").renderToStaticMarkup(React.createElement(require("./dist/Badge.js").Badge,{label:"A&B"})));"#]).current_dir(&root).output().unwrap();
            assert!(
                render.status.success(),
                "{}",
                String::from_utf8_lossy(&render.stderr)
            );
            render.stdout
        };
        let expected = compile_and_render();
        assert_eq!(
            expected,
            b"<main><button title=\"A&amp;B\">A&amp;B</button></main>"
        );
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.workspace
            .create_space("React".into(), vec![root.clone()]);
        let refresh = app.refresh_language_packs();
        finish_reads(&mut app, refresh).await;
        let open = app.open_file(path.clone());
        finish_reads(&mut app, open).await;
        let tab = app.preview().id;
        point(&mut app, selected, 0);
        let content = &mut app.preview_mut().editor.as_mut().unwrap().content;
        let anchor = content.cursor().position;
        content.move_to(text_editor::Cursor {
            position: text_editor::Position {
                line: anchor.line,
                column: anchor.column + selected.len(),
            },
            selection: Some(anchor),
        });
        let request = app.update(actions::message(Action::AtCaret));
        finish_reads(&mut app, request).await;
        let options = &app.editor.actions.as_ref().unwrap().choices;
        assert!(
            options.iter().any(|c| c.display_title(language) == title),
            "{:?}",
            options.iter().map(|c| &c.title).collect::<Vec<_>>()
        );
        choose_code_edit(&mut app, &["extract react component"]).await;
        assert!(
            app.editor_buffer()
                .unwrap()
                .document
                .text
                .contains("<main><ExtractedComponent ")
        );
        let save = app.update_editor(Event::Save);
        finish_reads(&mut app, save).await;
        assert_eq!(compile_and_render(), expected);
        let _ = app.update_editor(Event::Undo(tab, false));
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), source);
    }
}
