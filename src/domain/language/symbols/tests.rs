use super::*;
use serde_json::json;

#[test]
fn outline_preserves_source_order_and_uses_nested_name_ranges() {
    let position = |character| json!({"line": 2, "character": character});
    let range = |start, end| json!({"start":position(start),"end":position(end)});
    let input = json!([{"name":"Badge","selectionRange":range(6,11),"range":range(0,70),
        "children":[{"name":"draw","selectionRange":range(20,24),"range":range(15,69)}]},
        {"name":"incomplete"},{"name":"invalid","selectionRange":range(15,10)}]);
    let results = read(&input, Some(Path::new("editor.rs")));
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].name, "Badge");
    assert_eq!(results[1].container, "Badge");
    assert_eq!(results[1].range.start.character, 20);
    assert_eq!(results[1].path, Path::new("editor.rs"));
}

#[test]
fn workspace_symbols_require_a_real_file_location_and_range() {
    let root = std::env::temp_dir().join("space and звёзды.go");
    let uri = url::Url::from_file_path(&root).unwrap();
    let cursor = json!({"line":1,"character":5});
    let input = json!([{"name":"Badge","containerName":"ui","location":{
        "uri":uri.as_str(),"range":{"start":cursor,"end":cursor}}},
        {"name":"missing","location":{"uri":uri.as_str()}},
        {"name":"remote","location":{"uri":"https://example.invalid","range":{"start":cursor,"end":cursor}}}]);
    let results = read(&input, None);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].container, "ui");
    assert_eq!(results[0].path, root);
}
