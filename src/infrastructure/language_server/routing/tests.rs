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
fn json_compatibility_requests_schema_suggestions_with_snippets_disabled() {
    let root = Path::new("project");
    for name in ["config.json", "config.jsonc"] {
        let path = root.join(name);
        let routes = providers(
            &[],
            &mut Roots::default(),
            root,
            &path,
            "textDocument/completion",
            Language::for_path(&path),
        );
        assert!(routes[0].supports_unadvertised("textDocument/completion"));
        assert!(!routes[0].supports_unadvertised("textDocument/definition"));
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
    assert!(choose(std::slice::from_ref(&profile)).is_empty());
    profile.enabled = true;
    let routes = choose(&[profile]);
    assert_eq!(routes.len(), 1);
    assert!(matches!(routes[0].key.source, Source::Package(0, 0)));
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
fn recommendations_use_declared_dependencies_and_scanned_project_files() {
    use crate::domain::store::Detection;
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("package.json");
    fs::write(&file, r#"{"devDependencies":{"vue":"^3"}}"#).unwrap();
    let selector = |package: &str| Detection {
        root_files: vec!["package.json".into()],
        extensions: vec![],
        requires_packages: vec![package.into()],
    };
    let markers = Detection {
        root_files: vec!["go.mod".into()],
        extensions: vec!["go".into()],
        requires_packages: vec![],
    };
    let ids = detection::recommendations(
        vec![file, temp.path().join("service/main.go")],
        vec![
            ("vue".into(), selector("vue")),
            ("react".into(), selector("react")),
            ("go".into(), markers),
        ],
    );
    assert_eq!(ids, ["vue", "go"]);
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
