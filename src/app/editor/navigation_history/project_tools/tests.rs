use super::*;
use std::{fs, path::Path, process::Command, time::Duration};

async fn open_project(root: &Path, file: &Path, package: &str) -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Tools".into(), vec![root.into()]);
    let load = app.refresh_language_packs();
    finish_reads(&mut app, load).await;
    assert!(
        app.editor
            .packs
            .iter()
            .any(|p| p.enabled && p.profile.id == package)
    );
    let open = app.open_file(file.into());
    finish_reads(&mut app, open).await;
    app
}

async fn expect_diagnostic(app: &mut App, line: u32, message: &str, origin: &str) {
    let until = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let task = app.update_editor(Event::RefreshDiagnostics);
        finish_reads(app, task).await;
        let found = app
            .current_diagnostic_report()
            .map(|report| &report.diagnostics);
        if found.is_some_and(|items| {
            items.iter().any(|d| {
                d.range.start.line == line
                    && d.message.contains(message)
                    && d.origin().is_some_and(|s| s.contains(origin))
            })
        }) {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "{message}: {found:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test]
#[ignore = "requires installed Rust support, rust-analyzer, Cargo and Clippy"]
async fn rust_project_clippy_configuration_reaches_the_editor() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='labels'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(
        root.join("rust-analyzer.toml"),
        "[check]\ncommand = 'clippy'\n",
    )
    .unwrap();
    fs::write(
        root.join("clippy.toml"),
        "disallowed-names = ['forbidden_label']\n",
    )
    .unwrap();
    let file = root.join("src/lib.rs");
    let good = "pub fn size() -> usize {\n    let label = 3;\n    label\n}\n";
    fs::write(&file, good).unwrap();
    let mut app = open_project(&root, &file, "rust").await;
    let tab = app.preview().id;
    let replace = app.update_editor(Event::Replace(
        tab,
        good.replace("label", "forbidden_label"),
    ));
    finish_reads(&mut app, replace).await;
    let save = app.update_editor(Event::Save);
    finish_reads(&mut app, save).await;
    let cli = Command::new("cargo")
        .args(["clippy", "--offline", "--", "-Dclippy::disallowed_names"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        !cli.status.success() && String::from_utf8_lossy(&cli.stderr).contains("forbidden_label")
    );
    expect_diagnostic(&mut app, 1, "forbidden_label", "clippy").await;
}

#[tokio::test]
#[ignore = "requires installed Go support, Go, gofmt and gopls"]
async fn go_editor_reports_the_vet_printf_finding_and_matches_gofmt_output() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    fs::write(
        root.join("go.mod"),
        "module example.test/format\n\ngo 1.22\n",
    )
    .unwrap();
    let file = root.join("label.go");
    fs::create_dir(root.join(".qiwe")).unwrap();
    fs::write(
        root.join(".qiwe/gopls.json"),
        r#"{"analyses":{"shadow":true}}"#,
    )
    .unwrap();
    let source = concat!(
        "package labels\nimport \"fmt\"\nfunc Label()string{return fmt.Sprintf(\"%d\", \"bad\")}\n",
        "func Count()int{\ncount:=2\nif true { count:=1; fmt.Println(count) }\nreturn count\n}\n",
    );
    fs::write(&file, source).unwrap();
    let mut app = open_project(&root, &file, "go").await;
    let cli = Command::new("go")
        .args(["vet", "./..."])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(!cli.status.success() && String::from_utf8_lossy(&cli.stderr).contains("label.go:3:"));
    expect_diagnostic(&mut app, 2, "format %d", "printf").await;
    expect_diagnostic(&mut app, 5, "shadows", "shadow").await;
    let sdk = Command::new("go")
        .args(["env", "GOROOT"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(sdk.status.success());
    let gofmt = Path::new(std::str::from_utf8(&sdk.stdout).unwrap().trim())
        .join("bin")
        .join(format!("gofmt{}", std::env::consts::EXE_SUFFIX));
    let cli = Command::new(gofmt).arg(&file).output().unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let task = app.update_editor(Event::Format);
    finish_reads(&mut app, task).await;
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_bytes(),
        cli.stdout
    );
    let tab = app.preview().id;
    let _ = app.update_editor(Event::Undo(tab, false));
    assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), source);
}
