use super::*;
use tempfile::tempdir;

fn run(
    root: &Path,
    source: &str,
    marker: &str,
    method: &str,
    buffers: Vec<(PathBuf, Arc<String>)>,
) -> Value {
    let path = root.join("globals.css");
    std::fs::write(&path, source).unwrap();
    let prefix = &source[..source.find(marker).unwrap() + 1];
    let position = Position {
        line: prefix.bytes().filter(|b| *b == b'\n').count() as u32,
        character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
    };
    request(root, &path, source, position, method, buffers).unwrap()
}

#[test]
fn imports_use_drafts_and_exclude_unrelated_output() {
    let project = tempdir().unwrap();
    let root = project.path();
    let theme = root.join("theme.css");
    std::fs::write(
        &theme,
        "@import 'globals.css'; :root { --ui: var(--brand); --brand: red;}",
    )
    .unwrap();
    std::fs::create_dir(root.join("out")).unwrap();
    std::fs::write(root.join("out/copy.css"), ":root{--ui: blue;}").unwrap();
    let source = "@import './theme.css'; .a { color: var(--ui); }";
    let doc = run(root, source, "--ui", "qiwe/cssVariable", Vec::new());
    assert_eq!(doc["color"], "#ff0000");
    assert_eq!(doc["sources"][0], "--ui → --brand → red");
    let draft = Arc::new("/*😀*/\r\n:root { --ui: var(--brand); --brand: #abc; }".into());
    let doc = run(
        root,
        source,
        "--ui",
        "qiwe/cssVariable",
        vec![(theme.clone(), draft)],
    );
    assert_eq!(doc["color"], "#aabbcc");
    assert_eq!(
        doc["locations"][0]["range"]["start"],
        json!({"line":1,"character":8})
    );
    assert_eq!(doc["locations"].as_array().unwrap().len(), 1);
    std::fs::write(theme, ":root{--ui:red;} [data-theme=dark]{--ui:blue}").unwrap();
    let doc = run(root, source, "--ui", "qiwe/cssVariable", Vec::new());
    assert!(doc["color"].is_null());
    assert_eq!(doc["locations"].as_array().unwrap().len(), 2);
    assert_eq!(doc["locations"][1]["context"], "[data-theme=dark]");
}

#[test]
fn only_invalid_or_missing_variables_use_their_fallback() {
    let project = tempdir().unwrap();
    for (definition, expected) in [
        ("", Some("#663399")),
        ("--ui: var(--missing);", Some("#663399")),
        ("--ui: var(--ui, red);", Some("#663399")),
        (
            "--ui: var(--loop, red); --loop:var(--loop);",
            Some("#ff0000"),
        ),
        (
            "--ui: var(--valid, var(--ui)); --valid:green;",
            Some("#663399"),
        ),
        ("--ui: currentColor;", None),
        ("--ui: 12px;", None),
    ] {
        let source =
            format!(".a {{color:var(--ui,var(--missing,rebeccapurple));}} :root {{{definition}}}");
        let doc = run(
            project.path(),
            &source,
            "--ui",
            "qiwe/cssVariable",
            Vec::new(),
        );
        assert_eq!(doc["color"].as_str(), expected, "{definition}");
    }
}

#[test]
fn links_preserve_spaces_and_ignore_fragments_and_external_urls() {
    let project = tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir(root.join("icons")).unwrap();
    std::fs::write(root.join("icons/focus icon.svg"), "<svg/>").unwrap();
    for source in [
        "a{background:url('icons/focus%20icon.svg#shape')}",
        "a{background:url(\"./icons/focus icon.svg#shape\")}",
    ] {
        let location = run(root, source, "focus", "textDocument/definition", Vec::new());
        assert!(
            location[0]["uri"]
                .as_str()
                .unwrap()
                .ends_with("/icons/focus%20icon.svg")
        );
    }
    let missing = run(
        root,
        "@import 'missing.css';",
        "missing",
        "textDocument/definition",
        Vec::new(),
    );
    assert_eq!(missing, json!([]));
    let remote = run(
        root,
        "@import 'https://example.com/style.css';",
        "example",
        "textDocument/definition",
        Vec::new(),
    );
    assert_eq!(remote, json!([]));
}

#[test]
fn disconnected_candidates_belong_to_the_same_package_and_respect_project_exclusions() {
    let project = tempdir().unwrap();
    let root = project.path();
    for path in ["app", "app/out", "other"] {
        std::fs::create_dir(root.join(path)).unwrap();
    }
    for path in ["app/package.json", "other/package.json"] {
        std::fs::write(root.join(path), "{}").unwrap();
    }
    std::fs::write(root.join("app/.gitignore"), "out/\n").unwrap();
    for path in ["app/tokens.css", "app/out/tokens.css", "other/tokens.css"] {
        std::fs::write(root.join(path), ":root{--brand:red}").unwrap();
    }
    let path = root.join("app/app.css");
    let source = ".a{color:var(--brand)}";
    std::fs::write(&path, source).unwrap();
    let answer = request(
        root,
        &path,
        source,
        Position {
            line: 0,
            character: 15,
        },
        "textDocument/definition",
        vec![],
    )
    .unwrap();
    let targets = answer.as_array().unwrap();
    assert_eq!(targets.len(), 1);
    assert!(
        targets[0]["uri"]
            .as_str()
            .unwrap()
            .ends_with("/app/tokens.css")
    );
}

#[test]
fn markers_follow_utf8_glyph_ranges_and_refresh_changed_drafts() {
    let project = tempdir().unwrap();
    let root = project.path();
    let path = root.join("app.css");
    let css = "@import 'theme.css';\r\na::before{content:'😀';color:var(--ink)}";
    let theme = root.join("theme.css");
    std::fs::write(&path, css).unwrap();
    std::fs::write(&theme, ":root{--ink:#afe}").unwrap();
    let result = colors(root, &path, css, vec![]);
    let marker = &result.lines[&1][0];
    assert_eq!(&css.lines().nth(1).unwrap()[marker.bytes.clone()], "--ink");
    assert_eq!(marker.color.css(""), "#aaffee");
    let result = colors(
        root,
        &path,
        css,
        vec![(theme, Arc::new(":root{--ink:red}.dark{--ink:blue}".into()))],
    );
    assert!(result.lines.is_empty());
}

#[test]
fn same_selector_obeys_priority_and_declaration_order() {
    let project = tempdir().unwrap();
    for (source, color) in [
        (":root{--ink:red;--ink:blue} a{color:var(--ink)}", "#0000ff"),
        (
            ":root{--ink:red ! important;--ink:blue} a{color:var(--ink)}",
            "#ff0000",
        ),
        (".button{--ink:red;color:var(--ink)}", "#ff0000"),
    ] {
        let css = source.replacen("var(--ink)", "var(  --ink)", 1);
        let answer = run(project.path(), &css, " --ink)", "qiwe/cssVariable", vec![]);
        assert_eq!(answer["color"], color);
    }
}
