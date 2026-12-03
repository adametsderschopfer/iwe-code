use super::*;

#[test]
fn existing_profiles_keep_their_data_and_empty_directories_do_not_select_a_profile() {
    let root = tempfile::tempdir().unwrap();
    let old = root.path().join("iwe");
    let new = root.path().join("qiwe");
    let legacy = || select_legacy([&new, &new], [&old, &old]);
    assert!(!legacy());
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join(".DS_Store"), []).unwrap();
    assert!(!legacy());
    std::fs::write(old.join("workspace.json"), b"{}").unwrap();
    assert!(legacy());
    std::fs::create_dir(&new).unwrap();
    assert!(legacy());
    std::fs::write(new.join("workspace.json"), b"{}").unwrap();
    assert!(!legacy());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_migrates_a_whole_profile_without_touching_active_or_conflicting_profiles() {
    use std::{fs, os::unix::net::UnixListener};

    let root = tempfile::tempdir().unwrap();
    let old = root.path().join("iwe");
    let new = root.path().join("qiwe");
    fs::create_dir_all(old.join("secrets")).unwrap();
    fs::write(old.join("workspace.json"), b"workspace").unwrap();
    fs::write(old.join("secrets/provider"), b"secret").unwrap();

    let active = UnixListener::bind(old.join("external.sock")).unwrap();
    migrate_profile(&old, &new);
    assert!(old.is_dir());
    assert!(!new.exists());
    drop(active);

    fs::create_dir(&new).unwrap();
    migrate_profile(&old, &new);
    assert!(old.is_dir());
    assert!(!new.join("workspace.json").exists());
    fs::remove_dir(&new).unwrap();
    migrate_profile(&old, &new);
    assert!(!old.exists());
    assert_eq!(fs::read(new.join("workspace.json")).unwrap(), b"workspace");
    assert_eq!(fs::read(new.join("secrets/provider")).unwrap(), b"secret");
}
