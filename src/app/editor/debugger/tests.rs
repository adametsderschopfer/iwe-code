use super::*;
use crate::{
    app::editor::{self, menu},
    i18n::{I18n, Language},
    infrastructure::language_server::routing,
};
use iced::{
    Point,
    futures::{StreamExt, stream::SelectAll},
};
use std::{process, rc::Rc, time::Duration};

#[path = "project/tests.rs"]
mod project;

#[tokio::test]
#[ignore = "requires installed Rust and Go debug adapters and compilers"]
async fn project_debugger_stops_inspects_steps_and_finishes_from_the_editor() {
    let profiles = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    for (language, adapter, file, source, line) in [
        (
            "rust",
            "lldb",
            "badge.rs",
            "fn label(value:i32)->i32 {\n let mut total=value+2;\n total += 1;\n std::hint::black_box(total);\n total\n}\nfn main(){std::hint::black_box(label(3));}\n",
            2,
        ),
        (
            "go",
            "go",
            "badge.go",
            "package main\nimport \"fmt\"\nfunc label(value int) int {\n total:=value+2\n total += 1\n fmt.Println(total)\n return total\n}\nfunc main(){fmt.Println(label(3))}\n",
            4,
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        let file = root.join(file);
        let binary = root.join(format!("badge{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&file, source).unwrap();
        let mut cmd = process::Command::new(if language == "rust" { "rustc" } else { "go" });
        if language == "rust" {
            cmd.args(["-g", "-C", "opt-level=0"]);
        } else {
            cmd.args(["build", "-gcflags=all=-N -l"]);
        }
        let build = cmd
            .current_dir(&root)
            .arg("-o")
            .arg(&binary)
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let mut config =
            serde_json::json!({"name":"Badges","type":adapter,"program":binary,"args":[]});
        if language == "go" {
            config["mode"] = serde_json::json!("exec");
        }
        check_editor(&profiles, language, &root, &file, line, config, None).await;
    }
}

#[tokio::test]
#[ignore = "requires the PHP Debug adapter, PHP, and Xdebug"]
async fn editor_steps_through_php_cli_and_a_mapped_web_request() {
    let profile = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let extension = std::env::var_os("IWE_XDEBUG_EXTENSION").map(PathBuf::from);
    let runtime: Vec<String> = extension
        .as_ref()
        .map(|p| {
            vec![
                "-n".to_owned(),
                "-d".to_owned(),
                format!("zend_extension={}", p.display()),
            ]
        })
        .unwrap_or_default();
    let source = "<?php\nfunction label(int $value): int {\n    $total = $value + 2;\n    $total += 1;\n    return $total;\n}\necho label(3);\n";
    for listen in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let file = root.join("index.php");
        std::fs::write(&file, source).unwrap();
        std::fs::write(root.join("composer.json"), "{}").unwrap();
        let mut server = None;
        let mut address = None;
        let mut config = serde_json::json!({"name":"Badges","type":"php","program":"index.php","runtimeArgs":runtime});
        let remote = tempfile::tempdir().unwrap();
        if listen {
            let free = || std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let debug_socket = free();
            let http_socket = free();
            let debug_port = debug_socket.local_addr().unwrap().port();
            let http = http_socket.local_addr().unwrap();
            drop((debug_socket, http_socket));
            let mapped = dunce::canonicalize(remote.path()).unwrap();
            std::fs::write(mapped.join("index.php"), source).unwrap();
            config = serde_json::json!({"name":"Web","type":"php","listen":true,"port":debug_port,"pathMappings":{(mapped.to_str().unwrap()):"${workspaceFolder}"}});
            let mut cmd = tokio::process::Command::new("php");
            server = Some(
                cmd.args(&runtime)
                    .args([
                        "-d",
                        "xdebug.start_with_request=yes",
                        "-d",
                        "xdebug.client_host=127.0.0.1",
                        "-d",
                    ])
                    .arg(format!("xdebug.client_port={debug_port}"))
                    .arg("-S")
                    .arg(http.to_string())
                    .arg("-t")
                    .arg(mapped)
                    .env("XDEBUG_MODE", "debug")
                    .kill_on_drop(true)
                    .stdout(process::Stdio::null())
                    .stderr(process::Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            tokio::time::timeout(Duration::from_secs(10), async {
                while tokio::net::TcpStream::connect(http).await.is_err() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("PHP server must accept connections");
            address = Some(http);
        }
        check_editor(&profile, "php", &root, &file, 3, config, address).await;
        if let Some(mut server) = server {
            let _ = server.kill().await;
        }
    }
}

#[tokio::test]
#[ignore = "requires the JavaScript debug adapter, Node.js, and TypeScript"]
async fn editor_steps_through_javascript_and_compiled_typescript_source_maps() {
    let profiles = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let compiler = std::env::var_os("IWE_TEST_TSC").expect("TypeScript compiler script");
    for typescript in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("package.json"), "{}").unwrap();
        let file = root.join(if typescript { "badge.ts" } else { "badge.js" });
        let mut source="function label(value) {\n let total = value + 2;\n total += 1;\n console.log(total);\n return total;\n}\nlabel(3);\n".to_owned();
        if typescript {
            source = source.replace("label(value)", "label(value: number)");
        }
        std::fs::write(&file, source).unwrap();
        let mut config =
            serde_json::json!({"name":"Badges","type":"pwa-node","program":"badge.js"});
        if typescript {
            let build = process::Command::new("node")
                .arg(&compiler)
                .args([
                    "--target",
                    "es2022",
                    "--skipLibCheck",
                    "--sourceMap",
                    "--outDir",
                    "compiled",
                    "badge.ts",
                ])
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stdout)
            );
            config["program"] = serde_json::json!("compiled/badge.js");
            config["outFiles"] = serde_json::json!(["compiled/*.js"]);
        }
        check_editor(&profiles, "typescript", &root, &file, 2, config, None).await;
    }
}

#[tokio::test]
#[ignore = "requires Go and the Delve adapter"]
async fn debugger_stops_in_the_selected_go_subtest_goroutine() {
    let profiles = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    std::fs::write(
        root.join("go.mod"),
        "module example.test/badges\n\ngo 1.23\n",
    )
    .unwrap();
    let file = root.join("badge_test.go");
    std::fs::write(&file,r#"//go:build alternate

package badges
import ("testing";"os")
func label(value int) int {
    total := value + 2
    total += 1
    return total
}
func TestBadge(t *testing.T) {
    t.Run("selected case.+", func(t *testing.T) { if label(3) != 6 { t.Fatal("label") } })
    t.Run("selected caseX", func(t *testing.T) { os.WriteFile("unexpected", []byte("sibling"), 0600); t.Fatal("sibling") })
}
"#).unwrap();
    let config = serde_json::json!({"name":"Selected subtest","type":"go","program":".","mode":"test","args":["-test.run",r"^TestBadge$/^selected_case\.\+$"]});
    check_editor(&profiles, "go", &root, &file, 6, config, None).await;
    assert!(!root.join("unexpected").exists());
}

async fn check_editor(
    profiles: &std::path::Path,
    language: &str,
    root: &std::path::Path,
    file: &std::path::Path,
    line: usize,
    config: serde_json::Value,
    mut web_request: Option<std::net::SocketAddr>,
) {
    let listening = web_request.is_some();
    let root = root.to_path_buf();
    let file = file.to_path_buf();
    let expression = if language == "php" { "$total" } else { "total" };
    std::fs::create_dir(root.join(".qiwe")).unwrap();
    std::fs::write(
        root.join(backend::CONFIG_PATH),
        serde_json::to_vec(&serde_json::json!({"configurations":[config]})).unwrap(),
    )
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Debug".into(), vec![root.clone()]);
    app.loaded = true;
    if language == "go" {
        app.workspace
            .preferences
            .build_selections
            .entry(root.clone())
            .or_default()
            .insert(
                crate::domain::language::build_options::BuildOption::GoBuildTags,
                vec!["alternate".to_string()],
            );
    }
    let packs = routing::load(vec![(
        profiles
            .join("packages")
            .join(language)
            .join("language.json"),
        std::env::current_exe().unwrap(),
        true,
    )])
    .unwrap();
    let _ = app.apply_language_packs(0, root.clone(), Ok(packs));
    let mut tasks = SelectAll::new();
    tasks.extend(iced_test::runtime::task::into_stream(
        app.open_file(file.clone()),
    ));
    while let Some(action) = tasks.next().await {
        if let iced_test::runtime::Action::Output(
            msg @ (Message::FileLoaded(..)
            | Message::FilePrepared(..)
            | Message::EditorFileRead(..)),
        ) = action
        {
            tasks.extend(iced_test::runtime::task::into_stream(app.update(msg)));
        }
    }
    let tab = app.preview().id;
    if !listening {
        let report = project::invoke(&mut app, menu::Action::RunProject).await;
        assert_eq!(
            report.outcome,
            crate::infrastructure::language_server::run_tests::Outcome::Passed,
            "{language}: {}",
            report.output
        );
        let _ = app.update(message(Event::Close));
    }
    let _ = app.update(menu::message(menu::Event::Open(
        tab,
        Point::ORIGIN,
        Some(iced::widget::text_editor::Position { line, column: 2 }),
    )));
    assert!(
        app.editor_menu_items(app.editor.menu.as_ref().unwrap())
            .contains(&menu::Action::DebugAtCaret)
    );
    tasks.extend(iced_test::runtime::task::into_stream(app.update(
        menu::message(menu::Event::Choose(menu::Action::DebugAtCaret)),
    )));
    let mut pauses = 0;
    let mut watches = 0;
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(action) = tasks.next().await {
            let iced_test::runtime::Action::Output(msg) = action else {
                continue;
            };
            if !matches!(
                msg,
                Message::Editor(editor::Event::Debugger(_) | editor::Event::Saved(..))
                    | Message::FileLoaded(..)
                    | Message::FilePrepared(..)
                    | Message::EditorFileRead(..)
            ) {
                continue;
            }
            if matches!(
                &msg,
                Message::Editor(editor::Event::Debugger(Event::Progress(_, Update::Running)))
            ) && let Some(address) = web_request.take()
            {
                tokio::spawn(async move {
                    let result=reqwest::Client::builder().no_proxy().build().unwrap().get(format!("http://{address}/index.php")).send().await;
                    assert!(result.is_ok(),"local PHP request: {result:?}");
                });
            }
            let paused = matches!(
                &msg,
                Message::Editor(editor::Event::Debugger(Event::Progress(
                    _,
                    Update::Paused(_)
                )))
            );
            let evaluated = matches!(
                &msg,
                Message::Editor(editor::Event::Debugger(Event::Progress(
                    _,
                    Update::Watch(..)
                )))
            );
            tasks.extend(iced_test::runtime::task::into_stream(app.update(msg)));
            let session = app.current_debugger().unwrap();
            assert!(
                !matches!(session.phase, Phase::Error(_)),
                "{language} {:?}",
                session.phase
            );
            if paused {
                pauses += 1;
                let Phase::Paused(p) = &session.phase else {
                    panic!("missing pause")
                };
                if pauses == 1 {
                    assert!(session.verified);
                    if file.ends_with("badge_test.go"){
                        assert!(p.frames.iter().any(|f|f.name.contains("TestBadge.func")) && p.frames.iter().any(|f|f.name.contains("testing.tRunner")),"{:?}",p.frames);
                    }
                    assert_eq!(p.frames[0].source, Some((file.clone(), line as u32)));
                    assert!(p.frames.len()>=2 && p.frames[0].name.contains("label"),"{language} {:?}",p.frames);
                    assert!(
                        p.locals
                            .iter()
                            .any(|(n, v)| n.trim_start_matches('$') == "total" && v == "5"),
                        "{language} {:?}",
                        p.locals
                    );
                    assert_eq!(
                        app.editor_buffer().unwrap().content.cursor().position.line,
                        line
                    );
                    let _ = app.update(message(Event::Expression(expression.into())));
                    let _ = app.update(message(Event::Evaluate));
                } else {
                    assert_ne!(p.frames[0].source.as_ref().unwrap().1, line as u32);
                }
            }
            if evaluated {
                assert_eq!(
                    app.current_debugger().unwrap().watch,
                    Some((
                        expression.into(),
                        Some(if pauses == 1 { "5".into() } else { "6".into() })
                    )),
                    "{language}, pause {pauses}, {:?}",
                    app.current_debugger().unwrap().phase
                );
                watches += 1;
                if listening && pauses == 2 {
                    let _ = app.update(message(Event::Stop));
                    continue;
                }
                let movement = if pauses == 1 {
                    Movement::Next
                } else {
                    Movement::Continue
                };
                let _ = app.update(message(Event::Move(movement)));
            }
        }
    })
    .await
    .unwrap_or_else(|_|panic!("{language}: debugger timed out, listening={listening}, pauses={pauses}, watches={watches}, phase={:?}",app.current_debugger().unwrap().phase));
    assert!(matches!(
        (&app.current_debugger().unwrap().phase, listening),
        (Phase::Finished, false) | (Phase::Stopped, true)
    ));
    assert_eq!(pauses, 2);
    assert_eq!(watches, 2);
}
