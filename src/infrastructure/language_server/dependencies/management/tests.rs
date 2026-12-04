use super::*;

#[tokio::test]
async fn a_changed_lockfile_invalidates_the_confirmation_before_execution() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let file = root.join("Cargo.lock");
    let before = b"original".to_vec();
    std::fs::write(&file, b"updated by another editor").unwrap();
    let plan = Arc::new(Plan {
        directory: root.clone(),
        root,
        command: Command {
            program: "unused-manager".into(),
            arguments: vec!["update".into()],
            files: vec![file.clone()],
        },
        snapshots: vec![Some(before)],
    });
    let report = apply(plan).await;
    assert_eq!(report.result, Err(Failure::Storage));
    assert!(report.changes.is_empty());
    assert_eq!(std::fs::read(file).unwrap(), b"updated by another editor");
}

#[cfg(unix)]
#[tokio::test]
async fn package_snapshots_reject_symlinks_and_external_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let workspace = root.join("project");
    std::fs::create_dir(&workspace).unwrap();
    let outside = root.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("secret"), "unrelated file").unwrap();
    std::os::unix::fs::symlink(&outside, workspace.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret"), workspace.join("package.json")).unwrap();
    assert_eq!(
        snapshot(&workspace, &workspace.join("link/secret")).await,
        Err(Failure::Access)
    );
    assert_eq!(
        snapshot(&workspace, &workspace.join("package.json")).await,
        Err(Failure::Read)
    );
    assert!(
        snapshot(&workspace, &workspace.join("missing.lock"))
            .await
            .unwrap()
            .is_none()
    );
}
