use super::*;

#[test]
fn contextual_breaks_respect_syntax_and_closing_tokens() {
    for (file, left, right, expected) in [
        ("a.css", "  .card {", "  }", "\n    \n  "),
        ("a.tsx", "<View>", "</View>", "\n  \n"),
        ("a.vue", "  <input>", "", "\n  "),
        ("a.ts", "const title = `prefix {", "}`;", "\n"),
        ("a.js", "/* multiline\n  example {", "}", "\n  "),
        ("a.css", ".x {\n  content: \"{\"", ";", "\n  "),
        ("a.py", "if ready:", "", "\n    "),
        ("a.py", "if ready:  # open", "", "\n    "),
        ("a.js", "if (ready) { // open", "", "\n  "),
        ("a.js", "  // example {", "}", "\n  "),
        ("a.js", "  run();", "next();", "\n  "),
        ("a.js", "  if (ready) {", "run();", "\n    "),
        ("a.css", "", "}", "\n"),
        ("a.css", "  }", "", "\n  "),
        ("a.py", "  \"\"\"Example\n  if ready:", "", "\n  "),
        ("a.rs", "fn run() {", "}", "\n    \n"),
        ("a.go", "func run() {", "}", "\n\t\n"),
        ("a.styl", ".card", "", "\n  "),
        ("a.html", "<section>", "</section>", "\n  \n"),
        ("a.component.html", "@if (visible) {", "}", "\n  \n"),
        ("a.svelte", "{#if ready}", "{/if}", "\n  \n"),
        ("a.vue", "  <template #menu>", "</template>", "\n    \n  "),
        ("a.jsx", "const label = `raw ${", "}`", "\n  \n"),
        ("a.tsx", "const value = fn<Props>", "", "\n"),
        ("a.ts", "const label = `${id} raw {", "}`", "\n"),
        ("a.rs", "impl<'a> Widget {", "}", "\n    \n"),
        ("a.rs", "/* outer /* inner */ {", "}", "\n"),
        ("a.go", "label := `raw\nraw {", "}", "\n"),
        ("a.styl", "  color red", "", "\n  "),
        ("a.sass", "=panel($accent)", "", "\n  "),
        ("a.sass", "  color: red", "", "\n  "),
        ("a.txt", "    literal {", "}", "\n    "),
    ] {
        let p = Path::new(file);
        assert_eq!(
            newline(
                left,
                right,
                "\n",
                Syntax::for_path(p),
                Indentation::for_path(p)
            )
            .insertion,
            expected,
            "{file}: {left}"
        );
    }
}

#[test]
fn mixed_tab_and_space_indentation_uses_real_tab_stops() {
    let settings = Indentation {
        tabs: true,
        width: 2,
        tab_width: 4,
    };
    assert_eq!(settings.unit(""), "  ");
    assert_eq!(settings.unit("  "), "\t");
    assert_eq!(settings.unit("\t"), "  ");
}

#[test]
fn paired_break_places_the_caret_after_indentation_and_consumes_only_right_padding() {
    let style = Indentation {
        tabs: true,
        width: 4,
        tab_width: 4,
    };
    let plan = newline(
        "\t.component {",
        "  } /* preserve */",
        "\r\n",
        Syntax::Css,
        style,
    );
    assert_eq!(plan.insertion, "\r\n\t\t\r\n\t");
    assert_eq!(plan.trim_right, 2);
    assert_eq!(plan.column, 2);
    let unpaired = newline("\t.component {", " value", "\r\n", Syntax::Css, style);
    assert_eq!(unpaired.trim_right, 0);
    assert_eq!(unpaired.column, 2);
}
