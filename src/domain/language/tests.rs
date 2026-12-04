use super::*;

#[test]
fn dependency_explanations_prefer_the_importing_package_and_keep_shared_source_ambiguity() {
    let root = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(root.path()).unwrap();
    let edge = |name: &str, indirect: bool| serde_json::json!({"package":name,"alias":name,"kind":"normal","optional":false,"indirect":indirect});
    let package = |name: &str, dir: &str, edges: Vec<serde_json::Value>| {
        serde_json::json!({
        "name":name,"origin":"local","version":"1","manifest":root.join(dir).join("package.json"),"dependencies":edges})
    };
    let model = serde_json::json!({"schema":1,"members":["app"],"packages":{
        "app":package("app","",vec![edge("leaf",true),edge("dependency",false)]),
        "dependency":package("dependency","node_modules/tool",vec![edge("leaf",false)]),
        "leaf":package("leaf","node_modules/leaf",vec![edge("app",false)]),
        "also-leaf":package("leaf","node_modules/leaf",vec![]),
    }});
    let graph = dependencies::Graph::read(&serde_json::to_vec(&model).unwrap()).unwrap();
    assert_eq!(graph.parents("app").get("leaf"), Some(&"dependency"));
    assert_eq!(
        graph.packages_for(&root.join("node_modules/leaf/src/lib.ts")),
        ["also-leaf", "leaf"]
    );
    assert_eq!(graph.member_for(&root.join("src/main.ts")), Some("app"));
}

#[test]
fn recognizes_language_variants_and_configuration_files() {
    for (path, language) in [
        ("src/main.py", Language::Python),
        ("index.d.ts", Language::TypeScript),
        ("index.mjs", Language::JavaScript),
        ("view.tsx", Language::TypeScriptReact),
        ("README.MD", Language::Markdown),
        (".env.production", Language::Env),
        ("compose.yml", Language::Yaml),
        ("Cargo.toml", Language::Toml),
        (".eslintrc", Language::JsonComments),
    ] {
        assert_eq!(Language::for_path(Path::new(path)), Some(language));
        assert!(!language.id().is_empty());
    }
    assert_eq!(Language::for_path(Path::new("picture.png")), None);
}

#[test]
fn resolves_utf16_positions_with_crlf_and_trailing_empty_line() {
    let text = "a🦀б\r\nx\n";
    for (line, character, offset) in [
        (0, 0, 0),
        (0, 1, 1),
        (0, 3, 5),
        (0, 4, 7),
        (1, 0, 9),
        (2, 0, 11),
    ] {
        assert_eq!(
            byte_offset(text, Position { line, character }),
            Some(offset)
        );
    }
    assert_eq!(
        byte_offset(
            text,
            Position {
                line: 0,
                character: 2
            }
        ),
        None
    );
    assert_eq!(
        byte_offset(
            text,
            Position {
                line: 3,
                character: 0
            }
        ),
        None
    );
}

fn edit(start: u32, end: u32, value: &str) -> TextEdit {
    TextEdit {
        range: Range {
            start: Position {
                line: 0,
                character: start,
            },
            end: Position {
                line: 0,
                character: end,
            },
        },
        new_text: value.to_owned(),
    }
}

#[test]
fn applies_completion_and_import_edits_against_the_same_snapshot() {
    assert_eq!(
        apply_edits("foo bar", &[edit(4, 7, "baz"), edit(0, 0, "import x; ")]).as_deref(),
        Some("import x; foo baz")
    );
}

#[test]
fn same_position_inserts_preserve_server_order_before_a_replacement() {
    let edits = [edit(2, 2, "A"), edit(2, 2, "B"), edit(2, 3, "C")];
    let mut changes = Vec::new();
    let result = apply_edits_with("🚀x!", &edits, |old, new| changes.push((old, new)));
    assert_eq!(result.as_deref(), Some("🚀ABC!"));
    assert_eq!(changes, [(4..4, 4..5), (4..4, 5..6), (4..5, 6..7)]);
    assert!(apply_edits("🚀x!", &[edit(2, 3, "C"), edit(2, 2, "B")]).is_none());
}

#[test]
fn rejects_overlapping_reversed_and_invalid_edits_atomically() {
    for edits in [
        vec![edit(0, 3, "x"), edit(2, 4, "y")],
        vec![edit(3, 1, "x")],
        vec![edit(0, 99, "x")],
    ] {
        assert_eq!(apply_edits("hello", &edits), None);
    }
}
#[test]
fn project_build_options_accept_names_and_preserve_unrelated_server_settings() {
    use super::build_options::BuildOption::{CargoFeatures, GoBuildTags};
    use serde_json::json;
    assert_eq!(
        CargoFeatures.parse("badges/alternate, fast fast").unwrap(),
        ["badges/alternate", "fast"]
    );
    assert_eq!(
        GoBuildTags.parse("netgo custom.v2,").unwrap(),
        ["netgo", "custom.v2"]
    );
    assert!(GoBuildTags.parse("a -race").is_none());
    assert!(GoBuildTags.parse("package/feature").is_none());
    assert!(CargoFeatures.parse("--all-targets").is_none());
    let mut server: super::pack::Server = serde_json::from_value(json!({
        "program":"gopls", "initializationOptions":{"buildFlags":["-mod=vendor"]},
        "settings":{"gopls":{"semanticTokens":true}}
    }))
    .unwrap();
    GoBuildTags.configure(&mut server, &["netgo".into()]);
    assert_eq!(
        server.initialization_options["buildFlags"],
        json!(["-mod=vendor", "-tags=netgo"])
    );
    assert_eq!(server.settings["gopls"]["semanticTokens"], true);
    assert_eq!(
        server.settings["gopls"]["buildFlags"],
        json!(["-tags=netgo"])
    );
}
