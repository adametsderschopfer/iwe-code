use super::*;

#[test]
fn token_updates_use_offsets_in_the_previous_result() {
    let previous = [1, 2, 3, 4, 5, 6];
    assert_eq!(
        semantic::delta(
            &previous,
            json!([
                {"start":4,"deleteCount":2,"data":[8]}, {"start":1,"deleteCount":1,"data":[7,9]}
            ])
        ),
        Some(vec![1, 7, 9, 3, 4, 8])
    );
    assert!(
        semantic::delta(
            &previous,
            json!([
                {"start":1,"deleteCount":3},{"start":2,"deleteCount":1}
            ])
        )
        .is_none()
    );
    assert!(semantic::delta(&previous, json!([{"start":6,"deleteCount":1}])).is_none());
}

#[tokio::test]
#[ignore = "requires rust-analyzer and Cargo"]
async fn cold_rust_project_reports_pending_and_can_resume_after_cancellation() {
    use tokio::time::Instant;
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='badge'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    let path = root.join("src/lib.rs");
    let source = "pub fn label() {}\npub fn demo() { label() }\n";
    std::fs::write(&path, source).unwrap();
    let mut client = Client::connect(Path::new("rust-analyzer"), &[], &root)
        .await
        .unwrap();
    let uri = url::Url::from_file_path(&path).unwrap();
    client
        .synchronize(uri.as_str(), "rust", source)
        .await
        .unwrap();
    assert_eq!(
        client
            .wait_for_project(Instant::now(), None)
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    let token = tokio_util::sync::CancellationToken::new();
    token.cancel();
    let deadline = Instant::now() + Duration::from_secs(30);
    assert_eq!(
        client
            .wait_for_project(deadline, Some(&token))
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    client.wait_for_project(deadline, None).await.unwrap();
    let destinations = client
        .call(
            "textDocument/definition",
            json!({
                "textDocument":{"uri":uri.as_str()}, "position":{"line":1,"character":18}
            }),
        )
        .await
        .unwrap();
    assert_eq!(destinations[0]["targetSelectionRange"]["start"]["line"], 0);
    assert_eq!(destinations[0]["targetUri"], uri.as_str());
}

/// Run explicitly with IWE_TEST_LANGUAGE_SERVER pointing to pyright-langserver.
#[tokio::test]
#[ignore = "requires an installed Pyright language server"]
async fn python_completion_uses_unsaved_document_text() {
    let program = std::env::var_os("IWE_TEST_LANGUAGE_SERVER").expect("server path");
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let path = root.join("example.py");
    let uri = url::Url::from_file_path(&path).unwrap().to_string();
    let mut client = Client::connect(Path::new(&program), &["--stdio".to_owned()], &root)
        .await
        .unwrap();
    client
        .synchronize(&uri, "python", "message = 'hello'\nmessage.")
        .await
        .unwrap();
    let result = client
        .call(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": uri}, "position": {"line": 1, "character": 8}
            }),
        )
        .await
        .unwrap();
    let items = result
        .as_array()
        .or_else(|| result["items"].as_array())
        .unwrap();
    assert!(
        items.iter().any(|item| item["label"] == "upper"),
        "{result}"
    );
    client
        .synchronize(&uri, "python", "message = []\nmessage.")
        .await
        .unwrap();
    let result = client
        .call(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": uri}, "position": {"line": 1, "character": 8}
            }),
        )
        .await
        .unwrap();
    let items = result
        .as_array()
        .or_else(|| result["items"].as_array())
        .unwrap();
    assert!(
        items.iter().any(|item| item["label"] == "append"),
        "{result}"
    );
    client.close(&uri).await.unwrap();
}

#[test]
fn scoped_configuration_resolves_whole_sections_and_nested_keys() {
    let settings = json!({"python":{"pythonPath":"/project/.venv/bin/python"},"gopls":{"templateExtensions":["tmpl"]}});
    assert_eq!(
        configuration(&settings, Some("python.pythonPath")),
        settings["python"]["pythonPath"]
    );
    assert_eq!(configuration(&settings, Some("gopls")), settings["gopls"]);
    assert_eq!(configuration(&settings, None), settings);
    assert_eq!(configuration(&settings, Some("missing")), Value::Null);
}

fn check_diagnostic_uri(editor: &str, server: &str, different_file: &str) {
    let items = json!([{"message":"unknown name"}]);
    let mut diagnostics = Diagnostics::default();
    diagnostics.publish(json!({"uri":server,"version":3,"diagnostics":items}));
    assert_eq!(diagnostics.current(editor, Some(3)), Some(&items));
    assert_eq!(diagnostics.current(editor, Some(4)), None);
    assert_eq!(diagnostics.current(different_file, Some(3)), None);
    assert_eq!(diagnostics.0.values().next().unwrap()["uri"], server);
    diagnostics.remove(editor);
    assert_eq!(diagnostics.current(server, Some(3)), None);
}

#[test]
fn push_diagnostics_decode_equivalent_file_uris_once() {
    let dir = tempfile::tempdir().unwrap();
    let editor = url::Url::from_file_path(dir.path().join("Case space%20.ts"))
        .unwrap()
        .to_string();
    let server = editor.replace("/Case", "/%43ase").replace("%20", " ");
    let different_file = editor.replace("%2520", "%20");
    assert_ne!(editor, server);
    assert_ne!(editor, different_file);
    check_diagnostic_uri(&editor, &server, &different_file);
}

#[cfg(windows)]
#[test]
fn push_diagnostics_match_a_lowercase_percent_encoded_windows_drive() {
    check_diagnostic_uri(
        "file:///D:/work/App.ts",
        "file:///d%3A/work/App.ts",
        "file:///E:/work/App.ts",
    );
}
