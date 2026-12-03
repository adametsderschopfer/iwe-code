use super::*;
use serde_json::json;

#[test]
fn finds_custom_properties_and_unicode_without_using_character_counts_as_bytes() {
    let text = "🌍 var(--テーマ);";
    let at = text.find('テ').unwrap();
    assert_eq!(&text[word(text, at, true).unwrap()], "--テーマ");
    assert!(word(text, at + 1, true).is_none());
}

#[test]
fn property_comes_from_the_servers_utf16_declaration_range() {
    let source = "🌍 { outline:\n 3px solid; }";
    let result =
        json!({"range":{"start":{"line":0,"character":5},"end":{"line":1,"character":10}}});
    assert_eq!(property(&result, source), Some("outline"));
    assert_eq!(property(&result, "changed"), None);
}

#[test]
fn distinguishes_plaintext_legacy_code_and_markdown() {
    let result = blocks(
        &json!(["**symbol**", {"language":"ts","value":"x<T>()"}, {"kind":"plaintext","value":"[x](url)"}]),
    );
    assert!(
        matches!(&result[..], [Block::Markdown(s),Block::Code{language,source},Block::Plain(t)] if s=="**symbol**" && language=="ts" && source=="x<T>()" && t=="[x](url)")
    );
    assert!(blocks(&Value::Null).is_empty());
}

#[test]
fn pseudo_classes_are_not_property_value_pairs() {
    let span = json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":7}}});
    assert_eq!(property(&span, "a:hover {}"), None);
}
