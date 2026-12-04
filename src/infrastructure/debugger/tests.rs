use super::*;
use serde_json::json;
use std::path::Path;

#[tokio::test]
async fn launch_template_preserves_existing_settings_and_filters_project_configurations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let adapter = Adapter {
        id: "lldb".into(),
        supports_listen: false,
        script: None,
        child_target_key: None,
        launch_defaults: Default::default(),
        example_program: "target/debug/app".into(),
        commands: None,
        build_flags: Vec::new(),
        program: "lldb-dap".into(),
        args: vec![],
        languages: vec!["rust".into()],
        transport: Transport::Stdio,
    };
    let file = prepare_configuration_file(root, &adapter).await.unwrap();
    let settings = configurations(root, "lldb").await.unwrap();
    assert_eq!(settings[0].program, Path::new("target/debug/app"));
    let original=json!({"configurations":[{"name":"Other","type":"go","program":"cmd/test"},{"name":"App","type":"lldb","program":"${workspaceFolder}/app","cwd":".","args":["one argument"],"env":{"EXAMPLE":"private-value"}}]}).to_string();
    std::fs::write(&file, &original).unwrap();
    assert_eq!(
        prepare_configuration_file(root, &adapter).await.unwrap(),
        file
    );
    assert_eq!(std::fs::read_to_string(file).unwrap(), original);
    let configs = configurations(root, "lldb").await.unwrap();
    assert_eq!(configs.len(), 1);
    let launch = launch_arguments(root, &root.join("app.rs"), &configs[0], &adapter).unwrap();
    assert_eq!(launch["program"], json!(root.join("app")));
    assert_eq!(launch["args"], json!(["one argument"]));
    assert_eq!(launch["env"]["EXAMPLE"], "private-value");
    assert!(!format!("{:?}", configs[0]).contains("private-value"));
    assert!(configurations(root, "missing").await.is_err());
}

#[test]
fn launch_paths_expand_nested_portable_paths_with_native_separators() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = root.join("main.rs");
    let expected = root.join("target").join("debug").join("artifact");
    for path in [
        "target/debug/artifact",
        "${workspaceFolder}/target/debug/artifact",
    ] {
        let actual = config::expand_path(root, &source, Path::new(path)).unwrap();
        assert_eq!(actual.as_os_str(), expected.as_os_str());
    }
    assert_eq!(
        config::expand_path(root, &source, Path::new("${file}")).unwrap(),
        source
    );
}

#[test]
fn variable_panel_reads_local_scopes_without_expanding_globals() {
    assert!(is_local_scope(&json!({"name":"Locals"})));
    assert!(is_local_scope(
        &json!({"name":"Variables locales","presentationHint":"locals"})
    ));
    assert!(!is_local_scope(&json!({"name":"Superglobals"})));
    assert!(!is_local_scope(
        &json!({"name":"Registers","presentationHint":"registers"})
    ));
}
