use super::*;

#[test]
fn projected_locations_keep_the_server_uri_and_opaque_data_for_later_requests() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("example.md");
    let uri = url::Url::from_file_path(root.path().join("example.md.iwe-block-2.ts")).unwrap();
    let origins = HashMap::from([(uri.to_string(), source.clone())]);
    let raw = json!({
        "name": "bridge", "kind": 12, "uri": uri.as_str(),
        "selectionRange": { "start": {"line":3,"character":7}, "end": {"line":3,"character":13} },
        "data": {"provider": 2, "uri": uri.as_str()}
    });
    let result = item(raw.clone(), vec![], &origins).unwrap();
    assert_eq!(result.path, source);
    assert_eq!(result.selection.start.character, 7);
    assert_eq!(result.raw, raw);
    let mut reversed = raw;
    reversed["selectionRange"]["start"]["line"] = json!(9);
    assert!(item(reversed, vec![], &origins).is_none());
}
