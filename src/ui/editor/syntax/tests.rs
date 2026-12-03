use super::*;
use crate::ui::theme::iced;
use iced::advanced::text::Highlighter as _;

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
    retained.accept(second.clone(), &text, path);
    retained.accept(first.clone(), &text, path);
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
    pending.accept(second.clone(), &edited, path);
    pending.accept(second.clone(), &text, Some(std::path::Path::new("a.md")));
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
