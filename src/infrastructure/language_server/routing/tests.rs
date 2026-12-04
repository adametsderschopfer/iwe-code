use super::*;

fn vue() -> Installed {
    let json = json!({"id":"vue","version":"1.0.0","schema":1,"routes":[{"rootFiles":["package.json"],"requiresPackages":["vue"],"languages":{"vue":"vue"},"server":{"program":"vue-language-server","args":["--stdio"]}}]});
    Installed {
        profile: pack::parse(&serde_json::to_vec(&json).unwrap()).unwrap(),
        executable: PathBuf::new(),
        enabled: true,
    }
}

#[test]
fn adjacent_projects_require_their_own_framework_and_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let profiles = [vue()];
    let mut roots = Roots::default();
    for (name, deps) in [
        ("a", json!({"vue":"3"})),
        ("b", json!({"vue":"3"})),
        ("c", json!({"svelte":"5"})),
    ] {
        let package = root.join(name);
        fs::create_dir(&package).unwrap();
        fs::write(
            package.join("package.json"),
            json!({"dependencies":deps}).to_string(),
        )
        .unwrap();
    }
    let route = |roots: &mut Roots, name: &str| {
        providers(
            &profiles,
            roots,
            root,
            &root.join(name).join("Card.vue"),
            "textDocument/definition",
            None,
        )
    };
    let first = route(&mut roots, "a");
    let second = route(&mut roots, "b");
    assert_eq!(first[0].key.root, root.join("a"));
    assert_ne!(first[0].key, second[0].key);
    assert!(route(&mut roots, "c").is_empty());
}

#[test]
fn compatibility_requests_plain_css_and_json_suggestions_with_snippets_disabled() {
    let root = Path::new("project");
    for name in ["config.json", "config.jsonc", "style.css"] {
        let path = root.join(name);
        let routes = providers(
            &[],
            &mut Roots::default(),
            root,
            &path,
            "textDocument/completion",
            Language::for_path(&path),
        );
        assert!(routes[0].supports_unadvertised("textDocument/completion", &[]));
        assert!(!routes[0].supports_unadvertised("textDocument/definition", &[]));
    }
}

#[test]
fn disabling_an_installed_provider_blocks_its_legacy_fallback() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let file = root.join("file.ts");
    let profile=pack::parse(br#"{"schema":1,"id":"typescript","version":"1.0.0","routes":[{"languages":{"ts":"typescript"},"server":{"program":"typescript-language-server"}}]}"#).unwrap();
    let mut profile = Installed {
        profile,
        executable: PathBuf::new(),
        enabled: false,
    };
    let choose = |packs: &[Installed]| {
        providers(
            packs,
            &mut Roots::default(),
            root,
            &file,
            "textDocument/definition",
            Language::for_path(&file),
        )
    };
    assert!(matches!(
        choose(&[])[0].key.source,
        Source::Legacy("typescript")
    ));
    let configured = BTreeMap::from([("typescript".into(), "custom".into())]);
    let legacy = choose(&[]);
    assert!(!legacy[0].setup_requested(&BTreeMap::new()));
    assert!(legacy[0].setup_requested(&configured));
    assert!(choose(std::slice::from_ref(&profile)).is_empty());
    profile.enabled = true;
    let routes = choose(&[profile]);
    assert_eq!(routes.len(), 1);
    assert!(matches!(routes[0].key.source, Source::Package(0, 0)));
    assert!(routes[0].setup_requested(&BTreeMap::new()));
}

#[test]
fn installed_provider_honors_an_existing_executable_override() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let file = root.join("app.py");
    let program = root.join("selected server");
    fs::write(&program, b"test stub").unwrap();
    let profile=pack::parse(br#"{"schema":1,"id":"custom-python","version":"1.2.0","routes":[{"languages":{"py":"python"},"server":{"program":"pyright-langserver","args":["--stdio"]}}]}"#).unwrap();
    let profiles = [Installed {
        profile,
        executable: PathBuf::new(),
        enabled: true,
    }];
    let candidates = providers(
        &profiles,
        &mut Roots::default(),
        root,
        &file,
        "textDocument/completion",
        Some(Language::Python),
    );
    let paths = BTreeMap::from([("python".to_owned(), program.to_str().unwrap().to_owned())]);
    let launch = candidates[0].launch(&profiles, &paths, root, None).unwrap();
    assert_eq!(launch.server.program, program);
    assert_eq!(launch.server.arguments, ["--stdio"]);
}

#[test]
fn external_tools_receive_project_sdk_and_interpreter_paths_in_native_form() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let sdk = root.join("node_modules/typescript/lib");
    fs::create_dir_all(&sdk).unwrap();
    fs::write(sdk.join("typescript.js"), "").unwrap();
    fs::write(root.join("package.json"), r#"{"dependencies":{"vue":"3"}}"#).unwrap();
    let program = root.join("interpreter");
    fs::write(&program, "").unwrap();
    let mut pack = vue();
    let spec = &mut pack.profile.routes[0].server;
    spec.args = vec!["${root}".into()];
    spec.initialization_options = json!({"typescript":{"tsdk":"${typescriptSdk}"}});
    spec.settings = json!({"interpreter":"${pythonInterpreter}"});
    let profiles = [pack];
    let candidates = providers(
        &profiles,
        &mut Roots::default(),
        &root,
        &root.join("App.vue"),
        "textDocument/definition",
        None,
    );
    let paths = BTreeMap::from([("vue".to_owned(), program.to_str().unwrap().to_owned())]);
    let launch = candidates[0]
        .launch(&profiles, &paths, &root, Some(&program))
        .unwrap();
    let native = url::Url::from_file_path(&root)
        .unwrap()
        .to_file_path()
        .unwrap();
    assert_eq!(Path::new(&launch.server.arguments[0]), native);
    assert_eq!(
        Path::new(
            launch.initialization["typescript"]["tsdk"]
                .as_str()
                .unwrap()
        ),
        native.join("node_modules/typescript/lib")
    );
    assert_eq!(
        Path::new(launch.settings["interpreter"].as_str().unwrap()),
        native.join("interpreter")
    );
}

#[test]
fn package_setup_reports_missing_dependencies_and_incompatible_tools() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path();
    let root = workspace.join("site");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("package.json"), r#"{"dependencies":{"vue":"3"}}"#).unwrap();
    let mut pack = vue();
    let spec = &mut pack.profile.routes[0].server;
    spec.requires_node_modules.push("vue".into());
    spec.npm_package = Some("@vue/language-server".into());
    spec.npm_version = Some("<3".parse().unwrap());
    let profiles = [pack];
    let candidates = providers(
        &profiles,
        &mut Roots::default(),
        workspace,
        &root.join("App.vue"),
        "textDocument/definition",
        None,
    );
    let tool = workspace.join("tools/@vue/language-server");
    fs::create_dir_all(&tool).unwrap();
    fs::write(tool.join("server.js"), "").unwrap();
    fs::write(
        tool.join("package.json"),
        r#"{"name":"@vue/language-server","version":"3.0.0"}"#,
    )
    .unwrap();
    let override_path = BTreeMap::from([(
        "vue".to_owned(),
        tool.join("server.js").to_str().unwrap().to_owned(),
    )]);
    let launch = || candidates[0].launch(&profiles, &override_path, workspace, None);
    let error = launch().err().unwrap();
    assert!(
        matches!(error.get_ref().and_then(|e| e.downcast_ref::<SetupIssue>()),Some(SetupIssue::Dependency(name)) if name == "vue")
    );
    let shared = workspace.join("node_modules/vue");
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("package.json"), "{}").unwrap();
    let error = launch().err().unwrap();
    assert!(
        matches!(error.get_ref().and_then(|e| e.downcast_ref::<SetupIssue>()),Some(SetupIssue::Version(name)) if name.contains("@vue/language-server"))
    );
    fs::write(
        tool.join("package.json"),
        r#"{"name":"@vue/language-server","version":"2.2.12"}"#,
    )
    .unwrap();
    assert!(launch().is_ok());
}

#[test]
fn recommendations_match_only_the_open_file_and_nearest_project() {
    use crate::domain::store::Detection;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("web/src")).unwrap();
    fs::create_dir(root.join("web/child")).unwrap();
    fs::create_dir(root.join("backend")).unwrap();
    fs::create_dir(root.join("web/service")).unwrap();
    fs::write(root.join("web/service/go.mod"), "").unwrap();
    fs::write(root.join("go.work"), "").unwrap();
    fs::write(
        root.join("web/package.json"),
        r#"{"dependencies":{"react":"18","next":"15"}}"#,
    )
    .unwrap();
    fs::write(root.join("web/child/package.json"), "{}").unwrap();
    fs::write(root.join("backend/go.mod"), "").unwrap();
    let rules = [
        ("go", vec!["go.mod", "go.work"], vec!["go", "tmpl"], vec![]),
        (
            "react",
            vec!["package.json"],
            vec!["jsx", "tsx"],
            vec!["react"],
        ),
        (
            "next",
            vec!["package.json"],
            vec!["jsx", "tsx"],
            vec!["next"],
        ),
        (
            "svelte",
            vec!["package.json"],
            vec!["svelte"],
            vec!["svelte"],
        ),
        (
            "typescript",
            vec!["tsconfig.json", "package.json"],
            vec!["js", "jsx", "tsx"],
            vec![],
        ),
        ("django", vec!["manage.py"], vec!["html", "py"], vec![]),
        ("custom", vec![], vec!["other"], vec![]),
    ]
    .map(|(id, markers, extensions, deps)| {
        (
            id.into(),
            Detection {
                root_files: markers.into_iter().map(str::to_owned).collect(),
                requires_packages: deps.into_iter().map(str::to_owned).collect(),
                extensions: extensions.into_iter().map(str::to_owned).collect(),
            },
        )
    });
    let recommend = |file: &str, text: &str| {
        detection::recommendations(root, &root.join(file), text, rules.to_vec())
    };
    for file in [
        "web/docker-swarm.tmpl",
        "web/src/readme.txt",
        "web/package.json",
        "web/app.json",
        "web/src/index.html",
    ] {
        assert!(recommend(file, "").is_empty(), "{file}");
    }
    for text in [
        "import React from 'react';",
        "const C = () => <div/>",
        "const jsx = require('react/jsx-runtime')",
    ] {
        assert_eq!(recommend("web/src/App.js", text), ["react", "typescript"]);
        assert_eq!(recommend("web/child/App.js", text), ["typescript"]);
    }
    assert_eq!(
        recommend("web/src/util.js", "export const PORT = 1"),
        ["typescript"]
    );
    assert_eq!(
        recommend("web/App.tsx", ""),
        ["react", "next", "typescript"]
    );
    assert_eq!(
        recommend("web/next.js", "import Link from 'next/link';"),
        ["next", "typescript"]
    );
    assert_eq!(
        recommend("web/service/App.js", "import React from 'react';"),
        ["typescript"]
    );
    assert_eq!(recommend("backend/main.go", ""), ["go"]);
    let deep = format!("web/{}App.js", "level/".repeat(30));
    assert_eq!(
        recommend(&deep, "import React from 'react'"),
        ["react", "typescript"]
    );
    assert_eq!(recommend("backend/go.mod", ""), ["go"]);
    assert_eq!(recommend("backend/page.tmpl", ""), ["go"]);
    assert_eq!(recommend("web/child/standalone.go", ""), ["go"]);
    assert_eq!(recommend("web/src/extra.other", ""), ["custom"]);
    assert!(recommend("web/node_modules/other/app.jsx", "").is_empty());
}

#[test]
fn stylesheet_configuration_keeps_explicit_settings_and_supplies_missing_sections() {
    assert_eq!(
        server_settings(
            Some("vscode-css-language-server"),
            json!({"css":{"validate":false}})
        ),
        json!({"css":{"validate":false},"scss":{},"less":{}})
    );
    assert_eq!(server_settings(Some("other"), Value::Null), Value::Null);
}

#[test]
fn composer_routes_and_recommendations_use_the_nearest_composer_manifest() {
    use crate::domain::store::Detection;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let profile = json!({"id":"symfony","version":"0.1.0","schema":1,"routes":[{"rootFiles":["composer.json"],"requiresPackages":["symfony/framework-bundle"],"languages":{"twig":"twig"},"server":{"args":["symfony"]}}]});
    let pack = Installed {
        profile: pack::parse(&serde_json::to_vec(&profile).unwrap()).unwrap(),
        executable: PathBuf::new(),
        enabled: true,
    };
    let detect = Detection {
        root_files: vec!["composer.json".into()],
        requires_packages: vec!["symfony/framework-bundle".into()],
        extensions: vec!["twig".into()],
    };
    fs::write(
        root.join("composer.json"),
        r#"{"require-dev":{"symfony/framework-bundle":"^7.4"}}"#,
    )
    .unwrap();
    fs::create_dir(root.join("nested")).unwrap();
    fs::write(
        root.join("nested/composer.json"),
        r#"{"require":{"twig/twig":"^3"}}"#,
    )
    .unwrap();
    fs::write(
        root.join("nested/package.json"),
        r#"{"dependencies":{"symfony/framework-bundle":"^7.4"}}"#,
    )
    .unwrap();
    for (file, expected) in [("page.twig", true), ("nested/page.twig", false)] {
        let path = root.join(file);
        assert_eq!(
            providers(
                std::slice::from_ref(&pack),
                &mut Roots::default(),
                root,
                &path,
                "textDocument/definition",
                None
            )
            .len(),
            usize::from(expected)
        );
        assert_eq!(
            detection::recommendations(root, &path, "", vec![("symfony".into(), detect.clone())])
                .len(),
            usize::from(expected)
        );
    }
}

#[test]
fn project_tools_require_configuration_and_installation_and_respect_explicit_disablement() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut spec = json!({"id":"phpactor","version":"0.1.0","schema":1,"routes":[{"languages":{"php":"php"},"rootFiles":["composer.json"],"methods":["textDocument/rename"],"server":{"args":[],"projectToolSettingsFile":".phpactor.json","projectTools":[{"rootFiles":["phpstan.neon","phpstan.neon.dist"],"executable":"vendor/bin/phpstan","enableOption":"phpstan.enabled","methods":["textDocument/diagnostic"]}]}}]});
    let pack = Installed {
        profile: pack::parse(&serde_json::to_vec(&spec).unwrap()).unwrap(),
        executable: PathBuf::new(),
        enabled: true,
    };
    fs::write(root.join("composer.json"), "{}").unwrap();
    let matches = || {
        providers(
            std::slice::from_ref(&pack),
            &mut Roots::default(),
            root,
            &root.join("Page.php"),
            "textDocument/diagnostic",
            None,
        )
    };
    assert!(matches().is_empty());
    fs::write(root.join("phpstan.neon.dist"), "parameters: {}").unwrap();
    assert!(matches().is_empty());
    fs::create_dir_all(root.join("vendor/bin")).unwrap();
    fs::write(root.join("vendor/bin/phpstan"), "").unwrap();
    let key = matches().pop().unwrap().key;
    fs::write(root.join(".phpactor.json"), r#"{"phpstan.enabled":false}"#).unwrap();
    assert!(matches().is_empty());
    assert!(!key.tools_current(std::slice::from_ref(&pack), &mut Roots::default()));
    fs::write(root.join(".phpactor.json"), "{}").unwrap();
    assert_eq!(matches().pop().unwrap().key, key);
    spec["routes"][0]["server"]["projectTools"][0]["executable"] = json!("../outside");
    assert!(pack::parse(&serde_json::to_vec(&spec).unwrap()).is_err());
}
#[test]
fn project_settings_forward_declared_values_and_keep_other_configuration() {
    let folder = tempfile::tempdir().unwrap();
    let options: pack::ProjectSettings = serde_json::from_value(json!({
        "file":"settings.toml", "section":"language", "choices":{"check.command":["check","clippy"],"analyses.shadow":[true,false]}
    })).unwrap();
    fs::write(
        folder.path().join("settings.toml"),
        "[check]\ncommand='custom'\n[analyses]\nshadow=false\nother=true\n",
    )
    .unwrap();
    let mut init = json!({"check":{"command":"check"}});
    let mut settings = json!({"language":{"analyses":{"existing":true}}});
    project_settings(folder.path(), &options, &mut init, &mut settings);
    assert_eq!(
        init,
        json!({"check":{"command":"check"},"analyses":{"shadow":false}})
    );
    assert_eq!(
        settings,
        json!({"language":{"analyses":{"existing":true,"shadow":false}}})
    );
}
