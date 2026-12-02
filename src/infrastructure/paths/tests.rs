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
