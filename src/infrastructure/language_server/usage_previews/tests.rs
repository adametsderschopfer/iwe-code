use super::*;

#[test]
fn excerpts_follow_utf16_locations_and_prefer_open_drafts() {
    let project = tempfile::tempdir().unwrap();
    let draft = project.path().join("view.tsx");
    let closed = project.path().join("barrel.ts");
    std::fs::write(&draft, "old text").unwrap();
    std::fs::write(&closed, "\nexport { Widget };\r\n").unwrap();
    let range = |line, start, end| SourceRange {
        start: Position {
            line,
            character: start,
        },
        end: Position {
            line,
            character: end,
        },
    };
    let locations = vec![
        (closed, range(1, 9, 15)),
        (draft.clone(), range(0, 9, 15)),
        (draft.clone(), range(0, 17, 22)),
        (draft.clone(), range(4, 0, 1)),
    ];
    let previews = read(
        locations,
        vec![(draft, Arc::new("  /*🌱*/ Widget; Alias".into()))],
        &tokio_util::sync::CancellationToken::new(),
    )
    .unwrap();
    for (preview, expected) in previews[..3].iter().zip(["Widget", "Widget", "Alias"]) {
        let preview = preview.as_ref().unwrap();
        assert_eq!(&preview.text[preview.highlight.clone()], expected);
    }
    assert!(previews[3].is_none());
}
