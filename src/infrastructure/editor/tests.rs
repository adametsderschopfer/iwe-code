use super::*;

#[test]
fn save_preserves_line_endings_and_rejects_external_changes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.txt");
    fs::write(&path, "one\r\n").unwrap();
    save(&path, "one\r\n", "two\r\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"two\r\n");
    fs::write(&path, "external").unwrap();
    assert_eq!(save(&path, "two\r\n", "draft"), Err(Error::Changed));
    assert_eq!(fs::read(&path).unwrap(), b"external");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn failed_save_keeps_existing_file_and_does_not_create_missing_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.txt");
    assert_eq!(save(&path, "", "draft"), Err(Error::Access));
    assert!(!path.exists());
    fs::write(&path, "original").unwrap();
    assert_eq!(
        save(&path, "original", &"x".repeat(LIMIT + 1)),
        Err(Error::TooLarge)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
}

#[cfg(unix)]
#[test]
fn save_preserves_permissions_and_refuses_symlink_replacement() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("run.sh");
    let link = directory.path().join("link");
    fs::write(&path, "old").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();
    symlink(&path, &link).unwrap();
    assert_eq!(save(&link, "old", "new"), Err(Error::Symlink));
    save(&path, "old", "new").unwrap();
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o750
    );
}

#[test]
fn editorconfig_combines_matching_scopes_and_respects_root() {
    let project = tempfile::tempdir().unwrap();
    let nested = project.path().join("package/styles");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(
        project.path().join(".editorconfig"),
        "root = true\n[*]\nindent_style = space\nindent_size = 7\n",
    )
    .unwrap();
    let config = nested.parent().unwrap().join(".editorconfig");
    std::fs::write(
        &config,
        "[*.{css,scss}]\nindent_style = tab\ntab_width = 3\n",
    )
    .unwrap();
    let css = nested.join("theme.css");
    let style = indentation(&css);
    assert!(style.tabs);
    assert_eq!(style.width, 7);
    assert_eq!(style.tab_width, 3);
    assert_eq!(indentation(&nested.join("index.ts")).width, 7);
    std::fs::write(
        config,
        "root = true\n[*.css]\nindent_style = tab\nindent_size = tab\ntab_width = 5\n",
    )
    .unwrap();
    let style = indentation(&css);
    assert!(style.tabs);
    assert_eq!(style.unit(""), "\t");
    assert_eq!(style.width, 5);
    assert_eq!(indentation(&nested.join("index.ts")).width, 2);
}
