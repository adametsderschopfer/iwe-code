use super::*;

#[test]
fn deduplicates_equivalent_edits_and_preserves_different_imports_and_defaults() {
    let mut results = Collection::default();
    let range = json!({"start":{"line":0,"character":0},"end":{"line":0,"character":1}});
    results.add(json!({"items":[{"label":"@layer","kind":14,"textEdit":{"range":range,"newText":"@layer"}},{"label":"Widget","detail":"./one"}]}),None);
    results.add(json!({"isIncomplete":true,"itemDefaults":{"editRange":range},"items":[{"label":"@layer","kind":14,"documentation":"other documentation"},{"label":"@theme"},{"label":"Widget","detail":"./two","textEditText":"Widget()"}]}),None);
    let (value, _) = results.finish();
    let items = value["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items.iter().filter(|i| i["label"] == "@layer").count(), 1);
    assert_eq!(items.iter().filter(|i| i["label"] == "Widget").count(), 2);
    assert_eq!(items[3]["textEdit"]["newText"], "Widget()");
    assert_eq!(value["isIncomplete"], true);
}

#[test]
fn deferred_edits_route_to_the_candidate_owner_after_sorting() {
    use crate::domain::language::Language;
    use std::path::Path;
    let key = |suffix, language| {
        routing::providers(
            &[],
            &mut routing::Roots::default(),
            Path::new("project"),
            &Path::new("project").join(suffix),
            "textDocument/completion",
            Some(language),
        )
        .remove(0)
        .key
    };
    let styles = key("base.css", Language::Css);
    let types = key("app.ts", Language::TypeScript);
    let mut results = Collection::default();
    results.add(
        json!([{"label":"z","data":{"cacheId":0}}, {"label":"Widget","kind":7,"data":{"cacheId":1}}]),
        Some(&styles),
    );
    results.add(
        json!([{"label":"a","data":{"cacheId":0}}, {"label":"Widget","kind":7,"data":{"cacheId":1}}]),
        Some(&types),
    );
    let (mut values, resolver) = results.finish();
    let resolver = resolver.unwrap();
    let entries = values.as_array_mut().unwrap();
    entries.sort_by(|a, b| a["label"].as_str().cmp(&b["label"].as_str()));
    // Identical Widget candidates use separate server caches and may add different imports.
    assert_eq!(entries.len(), 4);
    for (item, (label, id, expected)) in entries.iter_mut().zip([
        ("Widget", 1, &styles),
        ("Widget", 1, &types),
        ("a", 0, &types),
        ("z", 0, &styles),
    ]) {
        assert_eq!(item["label"], label);
        assert!(Resolver::needs_resolution(item));
        assert_eq!(resolver.provider(item), Some(expected));
        assert_eq!(item["data"], json!({"cacheId":id}));
        assert!(item.get(OWNER).is_none());
    }
}
