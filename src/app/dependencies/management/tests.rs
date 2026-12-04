use super::*;
use crate::{
    app::dependencies::Event as Browse,
    domain::workspace::FilePanel,
    i18n::{I18n, Language},
};
use iced::futures::StreamExt;
use std::{fs, path::Path, rc::Rc};

async fn finish(app: &mut App, task: Task<Message>) {
    let mut pending: Vec<_> = iced_test::runtime::task::into_stream(task)
        .into_iter()
        .collect();
    while let Some(mut stream) = pending.pop() {
        if let Some(action) = stream.next().await {
            pending.push(stream);
            if let iced_test::runtime::Action::Output(message) = action
                && matches!(
                    &message,
                    Message::Dependencies(_)
                        | Message::FileLoaded(..)
                        | Message::FilePrepared(..)
                        | Message::EditorFileRead(..)
                        | Message::FileFacts(..)
                        | Message::Editor(crate::app::editor::Event::PacksLoaded(..))
                )
            {
                pending.extend(iced_test::runtime::task::into_stream(app.update(message)));
            }
        }
    }
}
async fn click(app: &mut App, key: Key) {
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1200., 860.), app.view());
    ui.click(app.i18n.text(key)).unwrap();
    let event = ui
        .into_messages()
        .find(|m| {
            matches!(
                m,
                Message::Dependencies(Browse::Manage(_) | Browse::Archive(_) | Browse::Open(_))
            )
        })
        .unwrap();
    let task = app.update(event);
    finish(app, task).await;
}
fn set(app: &mut App, event: Event) {
    let _ = app.update(notification(event));
}
fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

async fn open(root: &Path, member: &str) -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Project packages".into(), vec![root.to_owned()]);
    let packs = app.refresh_language_packs();
    finish(&mut app, packs).await;
    let panel = app.update(Message::SelectFilePanel(FilePanel::Dependencies));
    finish(&mut app, panel).await;
    let graph = app
        .dependencies
        .graph
        .as_ref()
        .expect("installed project reader");
    assert!(graph.manages_dependencies);
    let id = graph
        .members
        .iter()
        .find(|id| graph.packages[*id].name == member)
        .unwrap()
        .clone();
    let _ = app.update(Message::Dependencies(Browse::Member(id)));
    app
}

async fn project_cycle(app: &mut App, name: &str, versions: [&str; 2], resolved: [&str; 2]) {
    let member = app.dependencies.member.clone().unwrap();
    for (index, key) in [
        Key::DependencyAdd,
        Key::DependencyUpdate,
        Key::DependencyRemove,
    ]
    .into_iter()
    .enumerate()
    {
        let graph = app.dependencies.graph.as_ref().unwrap();
        if index > 0 {
            let edge = graph.packages[&member]
                .dependencies
                .iter()
                .find(|e| graph.packages[&e.package].name == name)
                .expect("refreshed package");
            assert_eq!(graph.packages[&edge.package].version, resolved[index - 1]);
            let archived = graph.packages[&edge.package].archive.is_some();
            let id = edge.package.clone();
            let _ = app.update(Message::Dependencies(Browse::Select(id)));
            if index == 1
                && app
                    .workspace
                    .directory()
                    .unwrap()
                    .join(".pnp.cjs")
                    .is_file()
            {
                assert!(archived, "PnP cache archive");
                click(app, Key::DependencySource).await;
                let source = app.preview().path.as_ref().expect("opened archive source");
                assert_eq!(source.file_name().unwrap(), "index.js");
                assert_eq!(fs::read_to_string(source).unwrap(), "module.exports = 42;");
                assert!(fs::metadata(source).unwrap().permissions().readonly());
            }
        }
        if index == 0 {
            use iced::keyboard::key::Named;
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1200., 860.),
                app.view(),
            );
            ui.click(iced::widget::Id::from("dependency-search"))
                .unwrap();
            ui.tap_key(Named::Tab);
            ui.tap_key(Named::Tab);
            ui.tap_key(Named::Enter);
            let action = ui
                .into_messages()
                .find(|m| {
                    matches!(
                        m,
                        Message::Dependencies(Browse::Manage(Event::Start(Action::Add, None)))
                    )
                })
                .expect("keyboard opens dependency form");
            let task = app.update(action);
            finish(app, task).await;
        } else {
            click(app, key).await;
        }

        if index < 2 {
            if index == 0 {
                set(app, Event::Name(name.into()));
            }
            set(app, Event::Version(versions[index].into()));
            click(app, Key::DependencyReview).await;
        }
        let Phase::Review(plan) = &app.dependency_session().unwrap().phase else {
            panic!("expected read-only review for {name}")
        };
        assert!(plan.display().contains(name));
        let manifest = plan.files()[0].clone();
        if index == 0 {
            let before = fs::read(&manifest).unwrap();
            click(app, Key::Cancel).await;
            assert_eq!(fs::read(&manifest).unwrap(), before);
            click(app, key).await;
            set(app, Event::Name(name.into()));
            set(app, Event::Version(versions[index].into()));
            click(app, Key::DependencyReview).await;
        }
        click(app, Key::DependencyRun).await;
        let Phase::Finished(_, report) = &app.dependency_session().unwrap().phase else {
            panic!("expected package-manager result")
        };
        if index == 0 && app.workspace.directory().unwrap().join(".pnp.cjs").exists() {
            assert!(
                report.changes.iter().any(
                    |c| c.path.ends_with("apps/b/package.json") && c.preview.contains("second")
                ),
                "Yarn's sibling manifest formatting appears in the result"
            );
        }
        assert_eq!(report.result, Ok(()), "{name} operation {index}");
        assert!(
            report.changes.iter().any(
                |c| c.preview.contains(name) || (index == 1 && c.preview.contains(resolved[1]))
            ),
            "no change for {name} operation {index}: {:?}",
            report.changes
        );
        click(app, Key::TestClose).await;
        assert_eq!(app.dependencies.member.as_ref(), Some(&member));
    }
    let graph = app.dependencies.graph.as_ref().unwrap();
    assert!(
        graph.packages[&member]
            .dependencies
            .iter()
            .all(|e| graph.packages[&e.package].name != name)
    );
}

#[tokio::test]
#[ignore = "requires a current installed TypeScript pack and npm"]
async fn installed_npm_workspace_changes_only_the_selected_member() {
    node_workspace("npm").await;
}

#[tokio::test]
#[ignore = "requires the installed TypeScript pack and pnpm 9"]
async fn installed_pnpm_workspace_changes_only_the_selected_member() {
    node_workspace("pnpm").await;
}

#[tokio::test]
#[ignore = "requires the installed TypeScript pack and Yarn 4"]
async fn installed_yarn_pnp_workspace_opens_archived_sources_and_changes_only_the_selected_member()
{
    node_workspace("yarn").await;
}

#[tokio::test]
#[ignore = "requires the installed TypeScript pack and Bun"]
async fn installed_bun_workspace_changes_only_the_selected_member() {
    node_workspace("bun").await;
}

async fn node_workspace(manager: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let mut manifest =
        serde_json::json!({"name":"workspace","private":true,"workspaces":["apps/*"]});
    let lock = match manager {
        "pnpm" => {
            manifest["packageManager"] = "pnpm@9.15.1".into();
            write(&root, "pnpm-workspace.yaml", "packages: ['apps/*']\n");
            "pnpm-lock.yaml"
        }
        "yarn" => {
            manifest["packageManager"] = "yarn@4.9.1".into();
            write(
                &root,
                ".yarnrc.yml",
                "enableGlobalCache: false\nnodeLinker: pnp\n",
            );
            "yarn.lock"
        }
        "bun" => {
            manifest["packageManager"] = "bun@1.4.5".into();
            write(&root, "bunfig.toml", "[install]\nlinker = 'isolated'\n");
            "bun.lock"
        }
        _ => "package-lock.json",
    };
    write(&root, "package.json", &manifest.to_string());
    write(
        &root,
        "apps/a/package.json",
        r#"{"name":"first","version":"1.0.0"}"#,
    );
    write(
        &root,
        "apps/b/package.json",
        r#"{"name":"second","version":"1.0.0"}"#,
    );
    for (dir, version) in [("one", "1.0.0"), ("two", "1.1.0")] {
        write(
            &root,
            &format!("fixtures/{dir}/package.json"),
            &format!(r#"{{"name":"sample-dependency","version":"{version}","main":"index.js"}}"#),
        );
        write(
            &root,
            &format!("fixtures/{dir}/index.js"),
            "module.exports = 42;",
        );
    }
    if manager != "npm" {
        let output = std::process::Command::new(manager)
            .arg("install")
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{manager} {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let sibling = root.join("apps/b/package.json");
    let other = fs::read(&sibling).unwrap();
    if manager == "yarn" {
        fs::write(&sibling, r#"{"name":"second","version":"1.0.0"}"#).unwrap();
    }
    let mut app = open(&root, "first").await;
    let specs =
        ["one", "two"].map(|part| format!("file:{}", root.join("fixtures").join(part).display()));
    project_cycle(
        &mut app,
        "sample-dependency",
        [&specs[0], &specs[1]],
        ["1.0.0", "1.1.0"],
    )
    .await;
    assert_eq!(fs::read(root.join("apps/b/package.json")).unwrap(), other);
    assert!(root.join(lock).is_file());
}

#[tokio::test]
#[ignore = "requires a current installed PHP pack and Composer"]
async fn installed_composer_manages_versions_from_a_local_repository() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let package = |v| serde_json::json!({"name":"acme/library","version":v,"type":"metapackage"});
    write(&root,"composer.json",&serde_json::json!({"name":"acme/application","repositories":[{"type":"package","package":[package("1.0.0"),package("1.1.0")]},{"packagist.org":false}]}).to_string());
    let mut app = open(&root, "acme/application").await;
    project_cycle(
        &mut app,
        "acme/library",
        ["^1.0", "1.0.0"],
        ["1.1.0", "1.0.0"],
    )
    .await;
}

#[tokio::test]
#[ignore = "requires a current installed Go pack and Go"]
async fn installed_go_manages_an_explicit_indirect_requirement() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    write(
        &root,
        "go.mod",
        "module example.test/app\n\ngo 1.22\n\nreplace example.test/library => ./library\n",
    );
    write(&root, "main.go", "package main\nfunc main(){}\n");
    write(
        &root,
        "library/go.mod",
        "module example.test/library\n\ngo 1.22\n",
    );
    write(&root, "library/lib.go", "package library\n");
    let mut app = open(&root, "example.test/app").await;
    project_cycle(
        &mut app,
        "example.test/library",
        ["v1.0.0", "v1.1.0"],
        ["v1.0.0", "v1.1.0"],
    )
    .await;
}

#[tokio::test]
#[ignore = "requires a current installed Rust pack and Cargo with itoa 1.0.18 and 1.0.19 available"]
async fn installed_cargo_manages_a_workspace_members_locked_version() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    write(
        &root,
        "Cargo.toml",
        "[workspace]\nmembers=['first','second']\nresolver='2'\n",
    );
    for member in ["first", "second"] {
        write(
            &root,
            &format!("{member}/Cargo.toml"),
            &format!("[package]\nname='{member}'\nversion='0.1.0'\nedition='2021'\n"),
        );
        write(&root, &format!("{member}/src/lib.rs"), "");
    }

    let before = fs::read(root.join("second/Cargo.toml")).unwrap();
    let mut app = open(&root, "first").await;
    assert!(!root.join("Cargo.lock").exists());
    project_cycle(
        &mut app,
        "itoa",
        [">=1.0.18, <=1.0.19", "1.0.18"],
        ["1.0.19", "1.0.18"],
    )
    .await;
    assert_eq!(fs::read(root.join("second/Cargo.toml")).unwrap(), before);
}
