use super::*;
use crate::{
    app::editor::{self, menu},
    i18n::{I18n, Language},
    infrastructure::language_server::{routing, run_tests::Outcome},
};
use iced::{Point, futures::StreamExt};
use std::rc::Rc;

async fn finish(app: &mut App, task: Task<Message>) {
    let mut tasks = vec![task];
    while let Some(task) = tasks.pop() {
        let Some(mut stream) = iced_test::runtime::task::into_stream(task) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(
                msg @ (Message::FileLoaded(..)
                | Message::FilePrepared(..)
                | Message::EditorFileRead(..)
                | Message::Editor(editor::Event::Tests(_) | editor::Event::Saved(..))),
            ) = action
            {
                tasks.push(app.update(msg));
            }
        }
    }
}

#[tokio::test]
#[ignore = "uses the installed Rust and Go profiles, language servers and compilers"]
async fn editor_runs_one_test_saves_drafts_and_reruns_failures() {
    let profiles = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    for (language, manifest, config, file, source, marker, expected) in [
        (
            "rust",
            "Cargo.toml",
            "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n[features]\nalternate=[]\n",
            "src/lib.rs",
            "#[cfg(all(test,feature=\"alternate\"))]\nmod tests {\n    #[test]\n    fn shows_badge() {\n        assert!(true);\n    }\n    #[test] fn another() { panic!(\"unselected test\"); }\n}\n",
            "assert!(true)",
            "tests::shows_badge",
        ),
        (
            "go",
            "go.mod",
            "module example.test/badges\n\ngo 1.23.0\n",
            "badge_test.go",
            "//go:build alternate\n\npackage badges\nimport \"testing\"\nfunc TestBadge(t *testing.T) {\n t.Run(\"selected case.+\", func(t *testing.T) {\n if !true { t.Fatal(\"badge\") }\n })\n t.Run(\"selected caseX\",func(t *testing.T) { t.Fatal(\"unselected sibling\") })\n}\nfunc TestAnother(t *testing.T) { t.Fatal(\"unselected test\") }\n",
            "if !true",
            "TestBadge/selected_case.+",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(root.join(manifest), config).unwrap();
        std::fs::write(&path, source).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Tests".into(), vec![root.clone()]);
        app.loaded = true;
        let packs = routing::load(vec![(
            profiles
                .join("packages")
                .join(language)
                .join("language.json"),
            PathBuf::from(
                std::env::var_os("IWE_LANGUAGE_ADAPTER").expect("built official language adapter"),
            ),
            true,
        )])
        .unwrap();
        let option = packs[0].profile.routes[0].build_option().unwrap();
        app.workspace
            .preferences
            .build_selections
            .entry(root.clone())
            .or_default()
            .insert(option, vec!["alternate".into()]);
        let _ = app.apply_language_packs(0, root, Ok(packs));
        let task = app.open_file(path.clone());
        finish(&mut app, task).await;
        let pos = source[..source.find(marker).unwrap()]
            .bytes()
            .filter(|b| *b == b'\n')
            .count();
        let tab = app.preview().id;
        let _ = app.update(menu::message(menu::Event::Open(
            tab,
            Point::ORIGIN,
            Some(iced::widget::text_editor::Position {
                line: pos,
                column: 4,
            }),
        )));
        assert!(
            app.editor_menu_items(app.editor.menu.as_ref().unwrap())
                .contains(&menu::Action::RunTest)
        );
        let task = app.update(menu::message(menu::Event::Choose(menu::Action::RunTest)));
        finish(&mut app, task).await;
        let session = app.current_test().unwrap();
        assert_eq!(
            session.selected.as_ref().map(|s| s.name.as_str()),
            Some(expected),
            "{language}: {:?}",
            session.phase
        );
        assert!(
            matches!(&session.phase, Phase::Result(r) if r.outcome == Outcome::Passed),
            "{language}: {:?}",
            session.phase
        );

        let failing = source.replace("true", "false");
        let _ = app.update(Message::Editor(editor::Event::Replace(
            tab,
            failing.clone(),
        )));
        let task = app.update(message(Event::Again));
        finish(&mut app, task).await;
        assert_eq!(std::fs::read_to_string(&path).unwrap(), failing);
        let session = app.current_test().unwrap();
        assert!(
            matches!(&session.phase,Phase::Result(r) if r.outcome == Outcome::Failed),
            "{language}: {:?}",
            session.phase
        );
        let Phase::Result(report) = &session.phase else {
            unreachable!()
        };
        assert_eq!(
            report.failure.as_ref(),
            Some(&(path.clone(), pos as u32)),
            "{language}: {}",
            report.output
        );
        let work = app.update(message(Event::OpenFailure));
        finish(&mut app, work).await;
        assert_eq!(
            app.editor_buffer().unwrap().content.cursor().position.line,
            pos
        );
    }
}

#[tokio::test]
#[ignore = "requires the prepared Vitest, Node.js and PHPUnit projects plus the official package adapter"]
async fn command_search_runs_individual_typescript_javascript_and_php_tests() {
    use crate::app::search_everywhere::{Event as Search, Row, Scope};
    let fixtures = PathBuf::from(std::env::var_os("IWE_TEST_RUNNER_PROJECTS").unwrap());
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let adapter = PathBuf::from(std::env::var_os("IWE_LANGUAGE_ADAPTER").unwrap());
    for (project, pack, file, marker, expected) in [
        (
            "node",
            "typescript",
            "badge.test.ts",
            "expect(String",
            "formats a number",
        ),
        (
            "node",
            "typescript",
            "badge.test.mjs",
            "assert.equal",
            "formats a number",
        ),
        (
            "php",
            "php",
            "tests/BadgeTest.php",
            "self::assertSame",
            "testLabel",
        ),
    ] {
        let root = dunce::canonicalize(fixtures.join(project)).unwrap();
        let path = root.join(file);
        let source = std::fs::read_to_string(&path).unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Tests".into(), vec![root.clone()]);
        app.loaded = true;
        let descriptor = packages.join("packages").join(pack).join("language.json");
        let profiles = routing::load(vec![(descriptor, adapter.clone(), true)]).unwrap();
        let _ = app.apply_language_packs(0, root, Ok(profiles));
        let open = app.open_file(path.clone());
        finish(&mut app, open).await;
        let before = &source[..source.find(marker).unwrap()];
        let caret = iced::widget::text_editor::Cursor {
            position: iced::widget::text_editor::Position {
                line: before.bytes().filter(|c| *c == b'\n').count(),
                column: before.rsplit('\n').next().unwrap().len() + 1,
            },
            selection: None,
        };
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(caret);
        let _ = app.update(Message::SearchEverywhere(Search::Open(Scope::All)));
        let _ = app.update(Message::SearchEverywhere(Search::Changed(
            app.i18n.text(Key::RunTest),
        )));
        let dialog = app.search_everywhere.dialog.as_ref().unwrap();
        assert_eq!(dialog.rows.first(), Some(&Row::RunTest));
        let selected = app.update(Message::SearchEverywhere(Search::Selected));
        finish(&mut app, selected).await;
        let session = app.current_test().unwrap();
        assert_eq!(
            session.selected.as_ref().map(|s| s.name.as_str()),
            Some(expected),
            "{file}: {:?}",
            session.phase
        );
        assert!(
            matches!(&session.phase,Phase::Result(r) if r.outcome==Outcome::Passed),
            "{file}: {:?}",
            session.phase
        );
        let temp = tempfile::Builder::new()
            .prefix("qiwe-test-")
            .tempdir_in(path.parent().unwrap())
            .unwrap();
        let failing_file = temp.path().join(path.file_name().unwrap());
        std::fs::write(&failing_file, source.replacen("'3'", "'different'", 1)).unwrap();
        let open = app.open_file(failing_file.clone());
        finish(&mut app, open).await;
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(caret);
        let selected = app.update(message(Event::AtCaret));
        finish(&mut app, selected).await;
        let session = app.current_test().unwrap();
        let Phase::Result(report) = &session.phase else {
            panic!("{file}: {:?}", session.phase)
        };
        assert_eq!(report.outcome, Outcome::Failed, "{file}: {}", report.output);
        assert_eq!(
            report.failure.as_ref(),
            Some(&(failing_file, caret.position.line as u32)),
            "{file}: {}",
            report.output
        );
    }
}
