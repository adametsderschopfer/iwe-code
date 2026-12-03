use super::*;
use serde_json::json;

fn fixture() -> (tempfile::TempDir, Plan) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let a = root.join("one.ts");
    let b = root.join("two.ts");
    fs::write(&a, "🚀old").unwrap();
    fs::write(&b, "old").unwrap();
    let replace = |start, end| json!([{"range":{"start":{"line":0,"character":start},"end":{"line":0,"character":end}},"newText":"next"}]);
    let uri = |p: &Path| url::Url::from_file_path(p).unwrap().to_string();
    let changes = json!({"changes":{(uri(&a)):replace(2,5),(uri(&b)):replace(0,3)}});
    let buffers = [(
        a.clone(),
        (
            Arc::new("🚀old draft".to_owned()),
            Arc::new("🚀old".to_owned()),
        ),
    )]
    .into_iter()
    .collect();
    let plan = prepare(&root, &buffers, &changes, "old").unwrap();
    (temp, plan)
}

#[test]
fn commits_drafts_and_closed_files_and_undoes_the_entire_rename() {
    let (_root, plan) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let apply = |direction| storage::commit_at(directory.path(), &plan, direction, |_| Ok(()));
    apply(Direction::Apply).unwrap();
    assert_eq!(
        fs::read_to_string(&plan.files[0].path).unwrap(),
        "🚀next draft"
    );
    assert_eq!(fs::read_to_string(&plan.files[1].path).unwrap(), "next");
    apply(Direction::Undo).unwrap();
    assert_eq!(
        fs::read_to_string(&plan.files[0].path).unwrap(),
        "🚀old draft"
    );
    assert_eq!(fs::read_to_string(&plan.files[1].path).unwrap(), "old");
    apply(Direction::Redo).unwrap();
    assert_eq!(fs::read_to_string(&plan.files[1].path).unwrap(), "next");
}

#[test]
fn rolls_back_preceding_replacements_on_write_failure_or_concurrent_change() {
    let (_root, plan) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let result = storage::commit_at(directory.path(), &plan, Direction::Apply, |index| {
        if index == 1 {
            fs::write(&plan.files[1].path, "a newer edit").unwrap();
        }
        Ok(())
    });
    assert_eq!(result, Err(Error::Changed));
    assert_eq!(fs::read_to_string(&plan.files[0].path).unwrap(), "🚀old");
    assert_eq!(
        fs::read_to_string(&plan.files[1].path).unwrap(),
        "a newer edit"
    );
    assert!(!directory.path().join("pending.json").exists());
}

#[test]
fn invalid_closed_spelling_or_ranges_leave_all_files_unchanged() {
    let (_root, plan) = fixture();
    let file = &plan.files[1];
    let uri = url::Url::from_file_path(&file.path).unwrap().to_string();
    let change = json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"newText":"n"});
    let overlap = json!({"changes":{uri:[change.clone(),change]}});
    assert_eq!(
        prepare(&plan.root, &Buffers::new(), &overlap, "o").unwrap_err(),
        Error::Changed
    );
    assert_eq!(fs::read_to_string(&file.path).unwrap(), "old");
}

pub(super) fn directory() -> Result<PathBuf, Error> {
    static STORE: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    Ok(STORE
        .get_or_init(|| tempfile::tempdir().expect("isolated editor test storage"))
        .path()
        .to_owned())
}

#[test]
fn interrupted_transaction_restores_only_validated_preimages() {
    let (_root, plan) = fixture();
    let state = tempfile::tempdir().unwrap();
    let pending = state.path().join("pending.json");
    let journal = json!({"version":1,"id":"0123456789abcdef0123456789abcdef","root":plan.root,"files":plan.files.iter().map(|file|
        json!({"path":file.path,"original":file.saved.as_str(),"replacement":file.after.as_str()})).collect::<Vec<_>>()});
    fs::write(&pending, serde_json::to_vec(&journal).unwrap()).unwrap();
    fs::write(&plan.files[0].path, plan.files[0].after.as_bytes()).unwrap();
    fs::write(&plan.files[1].path, "surprise").unwrap();
    assert_eq!(storage::recover_locked(state.path()), Err(Error::Changed));
    assert!(pending.exists());
    assert_eq!(
        fs::read_to_string(&plan.files[0].path).unwrap(),
        *plan.files[0].after
    );
    fs::write(&plan.files[1].path, plan.files[1].saved.as_bytes()).unwrap();
    storage::recover_locked(state.path()).unwrap();
    assert!(!pending.exists());
    assert_eq!(
        fs::read_to_string(&plan.files[0].path).unwrap(),
        *plan.files[0].saved
    );
}

#[test]
fn committed_rename_recovery_removes_only_its_own_staging_files() {
    let (_root, plan) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    let journal = json!({"version":1,"id":id,"root":plan.root,"files":plan.files.iter().map(|file|json!({"path":file.path,"original":file.saved.as_str(),"replacement":file.after.as_str()})).collect::<Vec<_>>()});
    fs::write(
        directory.path().join("committed.json"),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    let backup = plan.root.join(format!(".qiwe-rename-{id}-0-backup"));
    fs::write(&backup, plan.files[0].saved.as_bytes()).unwrap();
    let unrelated = plan.root.join(".some-other-temporary-file");
    fs::write(&unrelated, "keep").unwrap();
    fs::write(&plan.files[0].path, "later external edit").unwrap();
    storage::recover_locked(directory.path()).unwrap();
    assert!(!backup.exists());
    assert!(!directory.path().join("committed.json").exists());
    assert_eq!(fs::read_to_string(unrelated).unwrap(), "keep");
    assert_eq!(
        fs::read_to_string(&plan.files[0].path).unwrap(),
        "later external edit"
    );
}
