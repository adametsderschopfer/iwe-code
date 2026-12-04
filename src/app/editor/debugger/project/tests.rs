use super::*;
use crate::infrastructure::language_server::run_tests::{Outcome, Report};
use serde_json::json;
use std::{fs, path::Path};

async fn deliver(app: &mut App, task: Task<Message>) {
    let mut tasks = SelectAll::new();
    tasks.extend(iced_test::runtime::task::into_stream(task));
    while let Some(action) = tasks.next().await {
        if let iced_test::runtime::Action::Output(
            msg @ (Message::Editor(editor::Event::Debugger(_) | editor::Event::Saved(..))
            | Message::FileLoaded(..)
            | Message::FilePrepared(..)
            | Message::EditorFileRead(..)
            | Message::Editor(editor::Event::PacksLoaded(..))),
        ) = action
        {
            tasks.extend(iced_test::runtime::task::into_stream(app.update(msg)));
        }
    }
}

pub(super) async fn invoke(app: &mut App, action: menu::Action) -> Arc<Report> {
    let _ = app.update(menu::message(menu::Event::Open(
        app.preview().id,
        Point::ORIGIN,
        None,
    )));
    assert!(
        app.editor_menu_items(app.editor.menu.as_ref().unwrap())
            .contains(&action)
    );
    let task = app.update(menu::message(menu::Event::Choose(action)));
    deliver(app, task).await;
    let session = app.current_debugger().expect("launch session");
    assert!(
        matches!(session.phase, Phase::Finished),
        "{:?}",
        session.phase
    );
    session.report.clone().unwrap()
}

#[tokio::test]
#[ignore = "requires installed Rust, Go, PHP and TypeScript packs plus Cargo, Go, Composer, Node.js, npm and tsc"]
async fn signed_profiles_build_and_run_each_language_with_saved_arguments_working_directory_and_environment()
 {
    for language in ["rust", "go", "php", "javascript", "typescript"] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let directory = root.join("app folder");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("marker"), "cwd").unwrap();
        let (adapter, file, entry, body, artifact) = match language {
            "rust" => {
                fs::create_dir(directory.join("src")).unwrap();
                fs::write(directory.join("Cargo.toml"), "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n[features]\nlabels=[]\n").unwrap();
                let mut output = PathBuf::from("target");
                if let Some(target) = std::env::var_os("CARGO_BUILD_TARGET") {
                    output.push(Path::new(&target).file_stem().unwrap());
                }
                output.push("debug");
                output.push(format!("demo{}", std::env::consts::EXE_SUFFIX));
                (
                    "lldb",
                    "src/main.rs",
                    output.to_str().unwrap().to_owned(),
                    "#[cfg(not(feature=\"labels\"))] compile_error!(\"activate project feature\");\nfn main(){println!(\"run:{}:{}:{}\",std::env::args().nth(1).unwrap(),std::fs::read_to_string(\"marker\").unwrap(),std::env::var(\"DEMO_SECRET\").unwrap());}",
                    None,
                )
            }
            "go" => {
                fs::write(
                    directory.join("go.mod"),
                    "module example.test/demo\ngo 1.22\n",
                )
                .unwrap();
                (
                    "go",
                    "main.go",
                    ".".into(),
                    "//go:build labels\n\npackage main\nimport (\"os\"; \"fmt\")\nfunc main(){m,_:=os.ReadFile(\"marker\");fmt.Printf(\"run:%s:%s:%s\", os.Args[1],m,os.Getenv(\"DEMO_SECRET\"))}",
                    None,
                )
            }
            "php" => {
                fs::write(
                    directory.join("composer.json"),
                    r#"{"name":"fixture/app","autoload":{"psr-4":{"App\\":"src/"}}}"#,
                )
                .unwrap();
                (
                    "php",
                    "index.php",
                    "index.php".into(),
                    "<?php echo 'run:' . $argv[1] . ':' . file_get_contents('marker') . ':' . getenv('DEMO_SECRET');",
                    Some("vendor/autoload.php"),
                )
            }
            _ => {
                let ts = language == "typescript";
                let build = if ts {
                    "tsc --outDir dist src.ts"
                } else {
                    "node build.cjs"
                };
                fs::write(
                    directory.join("package.json"),
                    json!({"name":"example-run","scripts":{"build":build}}).to_string(),
                )
                .unwrap();
                fs::write(
                    directory.join("build.cjs"),
                    "require('node:fs').copyFileSync('src.js','app.js')",
                )
                .unwrap();
                let text = "console.log('run:' + process.argv[2] + ':' + require('node:fs').readFileSync('marker','utf8') + ':' + process.env.DEMO_SECRET);";
                if ts {
                    let source = format!("declare const require: any, process: any;\n{text}");
                    fs::write(directory.join("src.ts"), source).unwrap();
                    (
                        "pwa-node",
                        "src.ts",
                        "dist/src.js".into(),
                        "",
                        Some("dist/src.js"),
                    )
                } else {
                    ("pwa-node", "src.js", "app.js".into(), text, Some("app.js"))
                }
            }
        };
        let file = directory.join(file);
        if !body.is_empty() {
            fs::write(&file, body).unwrap()
        }
        let project = Path::new("app folder").join(entry);
        fs::create_dir(root.join(".qiwe")).unwrap();
        let config = json!({"type":adapter,"name":"Launch demo","cwd":"app folder","program":project,
            "args":["two words"],"env":{"DEMO_SECRET":"fixture-private", "CARGO_TARGET_DIR":directory.join("target")}});
        fs::write(
            root.join(backend::CONFIG_PATH),
            json!({"configurations":[config]}).to_string(),
        )
        .unwrap();
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace
            .create_space("Build and run".into(), vec![root.clone()]);
        app.loaded = true;
        use crate::domain::language::build_options::BuildOption;
        if let Some(option) = match language {
            "rust" => Some(BuildOption::CargoFeatures),
            "go" => Some(BuildOption::GoBuildTags),
            _ => None,
        } {
            app.workspace
                .preferences
                .build_selections
                .entry(root.clone())
                .or_default()
                .insert(option, vec!["labels".into()]);
        }
        let task = app.refresh_language_packs();
        deliver(&mut app, task).await;
        let task = app.open_file(file);
        deliver(&mut app, task).await;
        let build = invoke(&mut app, menu::Action::BuildProject).await;
        assert_eq!(
            build.outcome,
            Outcome::Passed,
            "{language}: {}",
            build.output
        );
        if let Some(artifact) = artifact {
            assert!(directory.join(artifact).is_file())
        }
        let run = invoke(&mut app, menu::Action::RunProject).await;
        assert_eq!(run.outcome, Outcome::Passed, "{language}: {}", run.output);
        assert!(!run.output.contains("fixture-private"));
        assert!(
            run.output.contains("run:two words:cwd:•••"),
            "{language}: {}",
            run.output
        );
        eprintln!("{language}: build and run passed");
    }
}
