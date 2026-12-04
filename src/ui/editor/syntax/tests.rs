use super::*;
use crate::ui::theme::iced;
use iced::advanced::text::Highlighter as _;

#[tokio::test]
#[ignore = "Measures native highlighting workers on a generated 6,000-line file"]
async fn measure_first_visible_highlight_on_large_rust_buffer() {
    use iced::futures::StreamExt;
    use std::time::Instant;
    let source = Arc::new(
        (0..3000)
            .map(|n| format!("struct Badge{n} {{ name: String }}\nimpl Badge{n} {{ fn show(&self) -> &str {{ &self.name }} }}\n"))
            .collect::<String>(),
    );
    let mut elapsed = Vec::new();
    for _ in 0..21 {
        let settings = Cache::default().settings(&source, "rs".into());
        let mut editor = Highlighter::new(&settings);
        let start = Instant::now();
        let structure_settings = settings.clone();
        let parsing =
            tokio::spawn(async move { Box::pin(structure(&(1, structure_settings))).next().await });
        editor
            .highlight_line(source.lines().next().unwrap())
            .for_each(drop);
        let mut stream = Box::pin(worker::stream(&(1, settings)));
        let (_, snapshot) = stream.next().await.unwrap();
        assert!(!snapshot.blocks[0].lines[0].is_empty());
        elapsed.push(start.elapsed().as_micros());
        parsing.abort();
        let _ = parsing.await;
    }
    let cold = elapsed.remove(0);
    elapsed.sort_unstable();
    eprintln!(
        "first lexical frame: cold={cold}us median={}us p95={}us samples={}",
        elapsed[9],
        elapsed[18],
        elapsed.len()
    );
}

#[tokio::test]
async fn structure_from_an_old_buffer_or_different_language_never_recolors_the_editor() {
    use iced::futures::StreamExt;
    use std::path::Path;
    let original = Arc::new("type Badge struct{}".to_owned());
    let changed = Arc::new("// 🐦\ntype Badge struct{}".to_owned());
    let mut cache = Cache::default();
    let settings = cache.settings(&original, "go".into());
    let (_, ready) = Box::pin(structure(&(4, settings))).next().await.unwrap();
    cache.accept(ready.clone(), &changed, Some(Path::new("x.go")));
    cache.accept(ready.clone(), &original, Some(Path::new("x.rs")));
    assert!(cache.structure.is_none());
    cache.accept(ready, &original, Some(Path::new("x.go")));
    let settings = cache.settings(&original, "go".into());
    let mut editor = Highlighter::new(&settings);
    assert!(
        editor
            .highlight_line(&original)
            .any(|(range, tone)| &original[range] == "Badge"
                && tone == crate::ui::theme::syntax::TYPE)
    );
    editor.update(&cache.settings(&changed, "go".into()));
    assert_eq!(editor.current_line(), 0);
    assert_eq!(editor.highlight_line("// 🐦").count(), 0);
}

#[tokio::test]
async fn rust_php_and_go_declarations_keep_distinct_roles_in_the_editable_buffer() {
    use crate::ui::theme::syntax;
    use iced::futures::StreamExt;
    type SyntaxCase<'a> = (&'a str, &'a str, &'a [(&'a str, Tone)]);
    let cases: &[SyntaxCase<'_>] = &[
        (
            "sample.rs",
            "trait Render { fn draw(&self, text: &'a str); }",
            &[
                ("Render", syntax::TYPE),
                ("draw", syntax::METHOD),
                ("text", syntax::PARAMETER),
                ("'a", syntax::LIFETIME),
                ("str", syntax::TYPE),
            ],
        ),
        (
            "badge.rs",
            "struct Badge; fn paint() { println!(\"готово\"); }",
            &[
                ("Badge", syntax::TYPE),
                ("paint", syntax::FUNCTION),
                ("println!", syntax::MACRO),
            ],
        ),
        (
            "sample.php",
            "<?php namespace App; interface Render { function draw(): string; }",
            &[
                ("App", syntax::NAMESPACE),
                ("Render", syntax::TYPE),
                ("draw", syntax::METHOD),
                ("string", syntax::TYPE),
            ],
        ),
        (
            "badge.php",
            "<?php class Badge implements Render {}",
            &[("Badge", syntax::TYPE), ("Render", syntax::TYPE)],
        ),
        (
            "sample.go",
            "type Badge struct { Name string }",
            &[
                ("Badge", syntax::TYPE),
                ("Name", syntax::FIELD),
                ("string", syntax::TYPE),
            ],
        ),
        (
            "interface.go",
            "type Render interface { Draw() }",
            &[("Render", syntax::TYPE), ("Draw", syntax::METHOD)],
        ),
        (
            "generic.rs",
            "struct Badge<T> { name: T }",
            &[("T", syntax::TYPE_PARAMETER), ("name", syntax::FIELD)],
        ),
        (
            "generic.go",
            "type Badge[T any] struct { Name T }",
            &[("T", syntax::TYPE_PARAMETER), ("Name", syntax::FIELD)],
        ),
        (
            "calls.php",
            "<?php $badge = new Badge(); $badge?->draw(name: label());",
            &[
                ("Badge", syntax::TYPE),
                ("draw", syntax::METHOD),
                ("name", syntax::PARAMETER),
                ("label", syntax::FUNCTION),
            ],
        ),
    ];
    for &(file, line, expected) in cases {
        let path = std::path::Path::new(file);
        let text = Arc::new(line.to_owned());
        let mut settings = Cache::default().settings(&text, crate::ui::code::syntax_for(path));
        let mut renderer = Highlighter::new(&settings);
        renderer.highlight_line(line).for_each(drop);
        let mut stream = Box::pin(worker::stream(&(1, settings.clone())));
        let (_, snapshot) = stream.next().await.unwrap();
        settings
            .cache
            .accept(Update::Lines(snapshot), &text, Some(path));
        let mut roles = Box::pin(structure(&(1, settings.clone())));
        let (_, roles) = roles.next().await.unwrap();
        settings.cache.accept(roles, &text, Some(path));
        renderer.update(&settings);
        let spans: Vec<_> = renderer.highlight_line(line).collect();
        for &(token, role) in expected {
            let start = line.find(token).unwrap();
            assert!(
                spans.contains(&(start..start + token.len(), role)),
                "{file}: {token}: {spans:?}"
            );
        }
    }
}

#[tokio::test]
async fn renderer_requests_visible_blocks_and_preserves_multiline_state_after_edits() {
    use iced::futures::StreamExt;
    let cache = Cache::default();
    let text = Arc::new(format!(
        "{}/* open\r\n{}end */",
        "let a = 1;\r\n".repeat(BLOCK - 1),
        "continued\r\n".repeat(BLOCK)
    ));
    let mut settings = cache.settings(&text, "rs".into());
    let mut renderer = Highlighter::new(&settings);
    assert_eq!(renderer.highlight_line("let a = 1;").count(), 0);
    let mut stream = Box::pin(worker::stream(&(7, settings.clone())));
    let (_, first) = stream.next().await.unwrap();
    assert_eq!(first.blocks.len(), 1);
    settings.cache.prepared = Some(first.clone());
    renderer.update(&settings);
    assert!(renderer.highlight_line("let a = 1;").count() > 0);
    for _ in 1..=BLOCK {
        renderer.highlight_line("").count();
    }
    let (_, second) = stream.next().await.unwrap();
    assert_eq!(second.blocks.len(), 2);
    let mut retained = Cache::default();
    let path = Some(std::path::Path::new("a.rs"));
    retained.accept(Update::Lines(second.clone()), &text, path);
    retained.accept(Update::Lines(first.clone()), &text, path);
    assert!(Arc::ptr_eq(retained.prepared.as_ref().unwrap(), &second));
    assert_eq!(
        second.blocks[1].lines[0],
        vec![(0..9, crate::ui::theme::syntax::COMMENT)]
    );
    let changed = Arc::new(text.replace("continued", "different"));
    let cache = Cache {
        prepared: Some(second.clone()),
        ..cache
    };
    assert_eq!(cache.settings(&changed, "rs".into()).reusable(), 1);
    let edited = Arc::new(text.replace("/* open", "let b = 1;"));
    let settings = cache.settings(&edited, "rs".into());
    assert_eq!(settings.reusable(), 0);
    let mut pending = Cache::default();
    pending.accept(Update::Lines(second.clone()), &edited, path);
    pending.accept(
        Update::Lines(second.clone()),
        &text,
        Some(std::path::Path::new("a.md")),
    );
    assert!(pending.prepared.is_none());
    renderer.update(&settings);
    assert_eq!(renderer.current_line(), 0);
    assert_eq!(renderer.highlight_line("").count(), 0);
    let mut edited_stream = Box::pin(worker::stream(&(7, settings)));
    let (_, recolored) = edited_stream.next().await.unwrap();
    assert_ne!(
        recolored.blocks[0].lines[BLOCK - 1],
        first.blocks[0].lines[BLOCK - 1]
    );
}

#[tokio::test]
async fn sass_stylus_and_postcss_render_stylesheet_tokens_in_the_editor() {
    use iced::futures::StreamExt;
    use std::path::Path;
    for (file, expected, sample) in [
        ("palette.sass", "Sass", "$brand: #abc"),
        ("palette.styl", "Stylus", "brand = #abc"),
        ("theme.pcss", "CSS", ".card { color: red; }"),
        ("theme.postcss", "CSS", ".card { color: red; }"),
    ] {
        let language = crate::ui::code::syntax_for(Path::new(file));
        let grammar = crate::ui::code::SYNTAXES
            .find_syntax_by_token(&language)
            .unwrap();
        assert_eq!(grammar.name, expected);
        let cache = Cache::default();
        let text = Arc::new(sample.to_owned());
        let mut settings = cache.settings(&text, language);
        let mut renderer = Highlighter::new(&settings);
        let _ = renderer.highlight_line(sample).count();
        let mut stream = Box::pin(worker::stream(&(3, settings.clone())));
        let (_, prepared) = stream.next().await.unwrap();
        settings.cache.prepared = Some(prepared);
        renderer.update(&settings);
        assert!(renderer.highlight_line(sample).count() > 0, "{file}");
    }
}

#[tokio::test]
async fn scrolling_past_a_multiline_jsx_attribute_highlights_late_component_exports() {
    use crate::ui::theme::syntax;
    use iced::futures::StreamExt;
    let export = "export const Preview = () => <Swatch />;";
    let text = Arc::new(format!(
        "const panel = () => (\r\n{}  <Panel\r\n    className={{colors['акцент']}}\r\n  />\r\n);\r\n{}{export}",
        "\r\n".repeat(BLOCK - 2),
        "\r\n".repeat(272),
    ));
    let mut settings = Cache::default().settings(&text, "tsx".into());
    let mut renderer = Highlighter::new(&settings);
    let mut stream = Box::pin(worker::stream(&(5, settings.clone())));
    let _ = renderer
        .highlight_line(text.lines().next().unwrap())
        .count();
    let (_, first) = stream.next().await.unwrap();
    assert_eq!(first.blocks.len(), 1);
    settings.cache.prepared = Some(first);
    renderer.update(&settings);
    assert!(
        renderer
            .highlight_line(text.lines().next().unwrap())
            .any(|(range, tone)| range.contains(&0) && tone == syntax::KEYWORD)
    );

    // Scrolling asks Iced to highlight through the last visible line.
    for line in text.lines().skip(renderer.current_line()) {
        let _ = renderer.highlight_line(line).count();
    }
    let (_, last) = stream.next().await.unwrap();
    settings.cache.prepared = Some(last);
    renderer.update(&settings);
    let mut last_spans = Vec::new();
    for line in text.lines().skip(renderer.current_line()) {
        last_spans = renderer.highlight_line(line).collect();
        assert!(
            last_spans
                .iter()
                .all(|(range, _)| line.get(range.clone()).is_some())
        );
    }
    for (token, expected) in [
        ("export", syntax::KEYWORD),
        ("Preview", syntax::FUNCTION),
        ("Swatch", syntax::FIELD),
    ] {
        let byte = export.find(token).unwrap();
        assert!(
            last_spans
                .iter()
                .any(|(range, tone)| range.contains(&byte) && *tone == expected),
            "{token}: {last_spans:?}"
        );
    }
}
