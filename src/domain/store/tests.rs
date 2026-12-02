use super::*;

fn package() -> serde_json::Value {
    serde_json::json!({
        "id":"sample","kind":"theme","name":{"en":"Sample"},"description":{"en":"A theme"},
        "author":"QIWE Code","version":"1.0.0","source":"https://github.com/qiwe-code/example",
        "license":"MIT","minAppVersion":"1.0.0","platforms":["all"],"dependencies":{},
        "url":"https://github.com/qiwe-code/example/releases/download/v1/sample.json",
        "sha256":"a".repeat(64)
    })
}

#[test]
fn accepts_compatible_pinned_release() {
    let item: Package = serde_json::from_value(package()).unwrap();
    assert!(item.valid() && item.compatible());
}

#[test]
fn refuses_unrelated_artifact_and_duplicate_identity() {
    let mut value = package();
    value["url"] = "https://github.com/other/example/releases/download/v1/sample.json".into();
    assert!(!serde_json::from_value::<Package>(value).unwrap().valid());
    let duplicate = serde_json::json!({"schemaVersion":1,"packages":[package(),package()]});
    assert!(Catalog::parse(&serde_json::to_vec(&duplicate).unwrap()).is_none());
}

#[test]
fn future_host_requirement_keeps_package_visible_and_disables_installation() {
    let mut value = package();
    value["minAppVersion"] = "999.0.0".into();
    let item: Package = serde_json::from_value(value).unwrap();
    assert!(item.valid());
    assert!(!item.compatible());
}

#[test]
fn conflicting_versions_and_dependency_cycles_never_replace_the_catalog() {
    let mut base = package();
    let mut dependent = base.clone();
    dependent["id"] = "dependent".into();
    dependent["dependencies"] = serde_json::json!({"sample":"1.0.0"});
    let parse = |a: &serde_json::Value, b: &serde_json::Value| {
        Catalog::parse(
            &serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":[a,b]})).unwrap(),
        )
    };
    assert!(parse(&base, &dependent).is_some());
    dependent["dependencies"]["sample"] = "2.0.0".into();
    assert!(parse(&base, &dependent).is_none());
    dependent["dependencies"]["sample"] = "1.0.0".into();
    base["dependencies"] = serde_json::json!({"dependent":"1.0.0"});
    assert!(parse(&base, &dependent).is_none());
}

#[test]
fn release_urls_accept_current_and_legacy_extensions_only_for_their_kind() {
    for (kind, current, legacy) in [
        ("module", "qiwe-module", "iwe-module"),
        ("language", "qiwe-language", "iwe-language"),
    ] {
        for (ext, valid) in [
            (current, true),
            (legacy, true),
            ("json", false),
            ("tar.gz", false),
        ] {
            let mut entry = package();
            entry["kind"] = kind.into();
            entry["url"] =
                format!("https://github.com/qiwe-code/example/releases/download/v1/p.{ext}").into();
            assert_eq!(
                serde_json::from_value::<Package>(entry).unwrap().valid(),
                valid
            );
        }
    }
}
