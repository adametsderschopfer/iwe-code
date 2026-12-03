use super::*;

#[test]
fn stylesheet_tokens_preserve_locations_and_nested_fallbacks() {
    let text = "/* --x:red; */ @import url('a b.css') screen;\r\n/*😀*/:root { --цвет: var(--a, var(--b, red)); } a{content:'var(--no)';background:url(x.svg#id)}";
    let sheet = Sheet::parse(text);
    assert_eq!(sheet.declarations.len(), 1);
    let declaration = &sheet.declarations[0];
    assert_eq!(
        declaration.range.start,
        Position {
            line: 1,
            character: 14
        }
    );
    assert_eq!(declaration.dependencies, ["--b", "--a"]);
    assert_eq!(
        sheet.variables[1].fallback.as_deref(),
        Some("var(--b, red)")
    );
    assert_eq!(sheet.links[0].path, "a b.css");
    assert!(sheet.links[0].conditional);
    assert_eq!(sheet.links[1].path, "x.svg#id");
}
