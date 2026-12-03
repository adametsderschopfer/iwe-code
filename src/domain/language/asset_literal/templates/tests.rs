use super::*;

fn at(source: &str, needle: &str) -> Option<String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    let offset = source.rfind(needle).unwrap();
    let leaf = tree
        .root_node()
        .named_descendant_for_byte_range(offset, offset + 1)?;
    let template = std::iter::successors(Some(leaf), |n| n.parent())
        .find(|n| n.kind() == "template_string")?;
    expand(source, template, offset)
}

#[test]
fn resolves_the_static_part_of_a_jsx_template_with_document_constants() {
    let text = r#"const ASSETS = '/assets/login'; const EXT = '.svg';
        function Login() { return <Image src={`${ASSETS}/brand${EXT}`} /> }"#;
    assert_eq!(
        at(text, "brand").as_deref(),
        Some("/assets/login/brand.svg")
    );
    assert_eq!(at(text, "ASSETS"), None);
    assert_eq!(at(text, "${EXT}"), None);
}

#[test]
fn the_nearest_binding_shadows_module_constants_and_ignores_sibling_scopes() {
    let text = r#"import { BASE as alternative } from './paths'; const BASE = '/public';
        function sibling(BASE) { return BASE; }
        function outer() {
            { const BASE = '/inner'; return `${BASE}/inner.svg` }
        }
        const outerPath = `${BASE}/outer.svg`;"#;
    assert_eq!(at(text, "inner.svg").as_deref(), Some("/inner/inner.svg"));
    assert_eq!(at(text, "outer.svg").as_deref(), Some("/public/outer.svg"));
}

#[test]
fn rejects_parameters_mutable_bindings_destructuring_imports_and_nonliteral_expressions() {
    for text in [
        "const X = '/a'; function f(X) {return `${X}/bad.svg`}",
        "const X = '/a'; const f = X => `${X}/bad.svg`;",
        "const X = '/a'; function f({src: X = '/b'}) {return `${X}/bad.svg`}",
        "const X = '/a'; function f() { if (active) { var X; } return `${X}/bad.svg` }",
        "const X = '/a'; {let X = '/b'; const image = `${X}/bad.svg`;}",
        "const X = '/a'; {const image = `${X}/bad.svg`; const X = '/b';}",
        "const X = '/a'; for (const X of values) {const image = `${X}/bad.svg`}",
        "const X = '/a'; try {} catch (X) {const image = `${X}/bad.svg`}",
        "import { X } from './paths'; const image = `${X}/bad.svg`;",
        "const X = prefix + '/a'; const image = `${X}/bad.svg`;",
        "const X = '/a'; const image = `${X.toUpperCase()}/bad.svg`;",
        "const X = '/a'; const X = '/b'; const image = `${X}/bad.svg`;",
    ] {
        assert_eq!(at(text, "bad.svg"), None, "{text}");
    }
}
