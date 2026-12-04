//! Repeat editor operations against small and multi-package TypeScript workspaces.
use super::*;
use std::{collections::BTreeMap, fs, time::Instant};

fn fixture(root: &std::path::Path, packages: usize) -> (PathBuf, PathBuf) {
    fs::write(
        root.join("package.json"),
        r#"{"private":true,"workspaces":["packages/*"]}"#,
    )
    .unwrap();
    fs::write(root.join("tsconfig.json"), r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","strict":true},"include":["packages"]}"#).unwrap();
    for n in 0..packages {
        let directory = root.join(format!("packages/p{n}"));
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("package.json"),
            format!(r#"{{"name":"p{n}","version":"1.0.0","private":true}}"#),
        )
        .unwrap();
        let files = if packages == 1 { 1 } else { 32 };
        for file in 0..files {
            let mut source = String::from("import { badgeLabel } from '../p0/library';\n");
            for symbol in 0..8 {
                source.push_str(&format!(
                    "export const item{symbol} = badgeLabel({symbol});\n"
                ));
            }
            fs::write(directory.join(format!("values{file}.ts")), source).unwrap();
        }
    }
    let directory = root.join("packages/p0");
    let library = directory.join("library.ts");
    fs::write(&library,"/** Format the badge label. */\nexport function badgeLabel(n: number) { return String(n); }\n").unwrap();
    let caller = directory.join("main.ts");
    fs::write(&caller,"import { badgeLabel } from './library';\nconst value = badgeLabel(1);\nvalue.toUpperCase();\n").unwrap();
    (caller, library)
}

#[tokio::test]
#[ignore = "measures editor actions with the installed TypeScript package and language server"]
async fn measure_typescript_workspace_editor_actions() {
    use crate::app::editor::documentation;
    let size = std::env::var("QIWE_BENCH_PROJECT").unwrap_or_else(|_| "small".into());
    let packages = match size.as_str() {
        "small" => 1,
        "monorepo" => 32,
        _ => panic!("unknown project size"),
    };
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let (caller, library) = fixture(&root, packages);
    let mut times: BTreeMap<&str, Vec<u128>> = BTreeMap::new();
    let mut record = |name, start: Instant| {
        times
            .entry(name)
            .or_default()
            .push(start.elapsed().as_micros());
    };
    let cold = Instant::now();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Measurements".into(), vec![root.clone()]);
    let packs = app.refresh_language_packs();
    let mut loads =
        iced_test::runtime::task::into_stream(packs).expect("installed package request");
    while let Some(action) = loads.next().await {
        if let iced_test::runtime::Action::Output(
            message @ Message::Editor(Event::PacksLoaded(..)),
        ) = action
        {
            let task = app.update(message);
            finish_reads(&mut app, task).await;
        }
    }
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == "typescript")
    );
    let open = app.open_file(caller.clone());
    finish_reads(&mut app, open).await;
    assert!(app.editor_buffer().is_some());
    record("cold_file", cold);
    point(&mut app, "= badgeLabel", 4);
    let task = app.update_editor(Event::Definition);
    finish_reads(&mut app, task).await;
    assert_eq!(app.preview().path.as_ref(), Some(&library));
    record("cold_semantic", cold);
    let back = app.update_editor(Event::NavigateHistory(false));
    finish_reads(&mut app, back).await;
    for _ in 0..5 {
        assert_eq!(app.preview().path.as_ref(), Some(&caller));
        let tab = app.preview().id;
        point(&mut app, "value.to", 8);
        let input = Instant::now();
        let _ = app.update_editor(Event::Action(
            tab,
            text_editor::Action::Edit(text_editor::Edit::Insert('U')),
        ));
        record("input", input);
        assert!(
            app.editor_buffer()
                .unwrap()
                .document
                .text
                .contains("toUUpperCase")
        );
        let _ = app.update_editor(Event::Undo(tab, false));
        point(&mut app, "value.to", 8);
        let completion = Instant::now();
        let task = app.update_editor(Event::Complete(tab));
        finish_reads(&mut app, task).await;
        assert!(
            app.editor
                .suggestions
                .as_ref()
                .is_some_and(|s| s.items.iter().any(|v| v["label"] == "toUpperCase"))
        );
        record("completion", completion);
        let _ = app.update_editor(Event::DismissCompletion);
        point(&mut app, "= badgeLabel", 4);
        let hover = Instant::now();
        let task = app.update(documentation::Event::AtCaret.message());
        finish_reads(&mut app, task).await;
        assert!(
            app.editor
                .documentation
                .as_ref()
                .and_then(|r| r.card.as_ref())
                .is_some_and(|c| !c.blocks.is_empty())
        );
        record("documentation", hover);
        let _ = app.update(documentation::Event::Close.message());
        let definition = Instant::now();
        let task = app.update_editor(Event::Definition);
        finish_reads(&mut app, task).await;
        assert_eq!(app.preview().path.as_ref(), Some(&library));
        record("definition", definition);
        point(&mut app, "function badgeLabel", 11);
        let usages = Instant::now();
        let task = app.update_editor(Event::Definition);
        finish_reads(&mut app, task).await;
        assert!(
            app.editor
                .definitions
                .iter()
                .any(|item| item.path == caller)
        );
        record("usages", usages);
        let _ = app.update_editor(Event::DismissDefinitions);
        let back = app.update_editor(Event::NavigateHistory(false));
        finish_reads(&mut app, back).await;
    }
    println!(
        "QIWE_MEASUREMENTS {}",
        serde_json::to_string(&times).unwrap()
    );
}
