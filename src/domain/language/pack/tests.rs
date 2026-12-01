use super::*;
use serde_json::json;

#[test]
fn profile_rejects_unsafe_commands_and_unknown_versions() {
    let mut value = json!({"schema":1,"id":"vue","version":"1.0.0","routes":[
        {"languages":{"vue":"vue"},"rootFiles":["package.json"],
        "server":{"program":"vue-language-server","npmPackage":"@vue/language-server"}}
    ]});
    let parse = |value: &Value| super::parse(&serde_json::to_vec(value).unwrap());
    let profile = parse(&value).unwrap();
    assert_eq!(
        profile.routes[0].language(Path::new("Card.VUE")),
        Some("vue")
    );
    value["routes"][0]["server"]["program"] = json!("../server");
    assert!(parse(&value).is_err());
    value["routes"][0]["server"]["program"] = Value::Null;
    value["schema"] = json!(2);
    assert!(parse(&value).is_err());
}
