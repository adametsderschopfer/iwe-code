use super::*;

#[test]
fn pages_preserve_each_changed_byte_across_unicode_boundaries_and_crlf() {
    let inserted = format!("{}\r\n{}", "🚀".repeat(180), "é".repeat(280));
    let source = format!("unrelated\r\ncall({inserted});\r\nother");
    let start = source.find("🚀").unwrap();
    let change = start..start + inserted.len();
    let mut joined = String::new();
    for page in 0..change.len().div_ceil(PAGE_BYTES) {
        let part = excerpt(&source, &change, page);
        joined.push_str(&part.text[part.changed]);
        assert!(!part.text.contains("unrelated"));
        assert!(!part.text.contains("other"));
    }
    assert_eq!(joined, inserted);
    let point = excerpt(&source, &(start..start), 0);
    assert!(point.changed.is_empty());
    assert!(point.text.starts_with("call("));
}
