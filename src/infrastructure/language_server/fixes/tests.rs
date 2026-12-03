use super::*;

#[test]
fn file_fixes_reject_other_documents_resource_changes_and_mixed_forms() {
    let uri = "file:///project/sheet.css";
    let edit = json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"newText":"a"});
    assert_eq!(
        local_edits(&json!({"changes":{uri:[edit]}}), uri),
        Some(vec![edit.clone()])
    );
    let changes = json!([{"textDocument":{"uri":uri,"version":2},"edits":[edit]}]);
    assert_eq!(
        local_edits(&json!({"documentChanges":changes}), uri),
        Some(vec![edit.clone()])
    );
    for invalid in [
        json!({"changes":{uri:[edit],"file:///project/other.css":[edit]}}),
        json!({"changes":{"file:///project/other.css":[edit]}}),
        json!({"documentChanges":[{"kind":"delete","uri":uri}]}),
        json!({"documentChanges":changes,"changes":{uri:[edit]}}),
    ] {
        assert!(local_edits(&invalid, uri).is_none());
    }
}
