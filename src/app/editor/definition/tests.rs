use super::*;
use crate::ui::theme::{self, iced::Theme};

#[tokio::test]
async fn usage_rows_share_syntax_across_equal_lines_and_preserve_each_match() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("page.tsx");
    let line = "if (Login) return <Login />;\n";
    let source = line.repeat(128);
    let mut targets = Vec::new();
    for row in 0..128 {
        for character in [4, 19] {
            targets.push(Definition {
                path: path.clone(),
                range: Range {
                    start: Position {
                        line: row,
                        character,
                    },
                    end: Position {
                        line: row,
                        character: character + 5,
                    },
                },
                context: None,
                excerpt: None,
            });
        }
    }
    targets.push(targets[0].clone());
    let found = Locations::usages(
        targets,
        "Login".into(),
        vec![(path, Arc::new(source))],
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(found.targets.len(), 256);
    let colors = &found.targets[0].excerpt.as_ref().unwrap().colors;
    let started = std::time::Instant::now();
    for theme in [Theme::Dark, Theme::Light] {
        for target in &found.targets {
            let excerpt = target.excerpt.as_ref().unwrap();
            assert!(Arc::ptr_eq(colors, &excerpt.colors));
            let spans = code::emphasized_spans(
                &excerpt.colors,
                std::slice::from_ref(&excerpt.highlight),
                theme::CODE_SELECTION.resolve(&theme),
                &theme,
            );
            assert_eq!(
                spans
                    .iter()
                    .filter(|span| span.highlight.is_some())
                    .map(|span| span.text.as_ref())
                    .collect::<String>(),
                "Login"
            );
            assert_eq!(
                spans
                    .iter()
                    .map(|span| span.text.as_ref())
                    .collect::<String>(),
                line.trim_end()
            );
            let keyword = spans.iter().find(|span| span.text == "return").unwrap();
            assert_ne!(keyword.color, Some(theme::syntax::TEXT.resolve(&theme)));
        }
    }
    eprintln!(
        "Rendered 256 cached usage rows in two themes in {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn cancelled_usage_search_stops_before_reading_previews() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = Locations::usages(vec![], "Unused".into(), vec![], cancel).await;
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::Interrupted);
}
