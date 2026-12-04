use super::*;

#[tokio::test]
#[ignore = "starts Cargo and a test process and checks that stopping also terminates the child"]
async fn stopping_a_test_also_stops_the_test_executable() {
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='stop_test'\nversion='0.1.0'\nedition='2021'",
    )
    .unwrap();
    let file = root.join("src/lib.rs");
    std::fs::write(
        &file,
        r#"#[test]
fn waits() {
    std::fs::write("started", "").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    std::fs::write("finished", "").unwrap();
}"#,
    )
    .unwrap();
    let test = Test {
        name: "waits".into(),
        program: "cargo".into(),
        format: Format::Libtest,
        file,
        directory: root.clone(),
        workspace: root.clone(),
        environment: Default::default(),
        choices: vec![],
        arguments: ["test", "--lib", "--", "waits", "--exact"]
            .map(String::from)
            .to_vec(),
    };
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let running = tokio::spawn(async move { run(&test, cancel).await.unwrap() });
    tokio::time::timeout(Duration::from_secs(35), async {
        while !root.join("started").exists() {
            assert!(
                !running.is_finished(),
                "test exited before signalling readiness"
            );
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .unwrap();
    stop.cancel();
    assert_eq!(running.await.unwrap().outcome, Outcome::Stopped);
    tokio::time::sleep(Duration::from_millis(2200)).await;
    assert!(!root.join("finished").exists());
}

#[test]
fn rustdoc_filters_exclude_colliding_lines_and_reject_ambiguous_harness_names() {
    let file = std::path::Path::new("repository/src/lib.rs");
    let list = "src/lib.rs - label (line 3): test\nsrc/other.rs - other::label (line 3): test\nsrc/lib.rs - label (line 13): test\n3 tests, 0 benchmarks\n";
    assert_eq!(
        super::rustdoc::exclude_other_cases(list, file, "label (line 3)").unwrap(),
        ["src/other.rs", "13)"]
    );
    let ambiguous =
        "some dir/src/lib.rs - label (line 3): test\nsrc/lib.rs - label (line 3): test\n";
    assert!(
        super::rustdoc::exclude_other_cases(
            ambiguous,
            std::path::Path::new("some dir/src/lib.rs"),
            "label (line 3)"
        )
        .is_none()
    );
}
