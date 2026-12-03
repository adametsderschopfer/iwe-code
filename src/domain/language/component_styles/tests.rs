use super::*;

#[test]
fn projects_only_preprocessor_content_and_preserves_utf16_columns() {
    let source = "<div>😀style</div><style lang = 'scss'>$ink: red; a {color:$ink}</style>";
    let position = |word: &str| Position {
        line: 0,
        character: source[..source.find(word).unwrap()].encode_utf16().count() as u32,
    };
    let cursor = position("$ink}");
    let projected = at(source, cursor).unwrap();
    assert_eq!(projected.extension, "scss");
    let start = byte_offset(&projected.text, cursor).unwrap();
    assert!(projected.text[start..].starts_with("$ink"));
    assert!(!projected.text.contains("<div>"));
    assert!(at(source, position("😀")).is_none());
    assert!(at(source, position("scss")).is_none());
    assert!(
        at(
            "<!-- <style lang='less'>@x</style> -->",
            Position {
                line: 0,
                character: 25
            }
        )
        .is_none()
    );
}
