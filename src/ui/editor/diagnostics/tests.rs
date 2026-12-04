use super::{Underlines, view};
use crate::{
    domain::language::{Diagnostic, Position, Range},
    ui::theme::iced,
};
use iced::{
    Length, Point, Vector, mouse,
    widget::{Id, container, stack, text_editor},
};

#[test]
fn real_hover_keeps_wrapped_diagnostic_text_inside_the_editor() {
    let content = text_editor::Content::with_text(
        "package main\n\n\n\n\n\n\n\n\n\n                                    main",
    );
    let message = format!(
        "No packages found for open file /workspace/{}/main.go: consider opening a new workspace folder containing it.",
        "ДлинныйКаталог".repeat(11)
    );
    let diagnostics = [(0, 8, 12), (10, 36, 40)].map(|(line, start, end)| Diagnostic {
        source: None,
        code: None,
        range: Range {
            start: Position {
                line,
                character: start,
            },
            end: Position {
                line,
                character: end,
            },
        },
        severity: Some(2),
        message: message.clone(),
    });
    let underlines = Underlines {
        content: &content,
        diagnostics: &diagnostics,
    };
    let editor = container(stack![
        text_editor(&content)
            .padding(super::super::TEXT_PADDING)
            .height(Length::Fill)
            .size(16),
        view::<()>(&content, &diagnostics, true),
    ])
    .id("test-editor")
    .width(Length::Fill)
    .height(Length::Fill);
    let mut ui = iced_test::Simulator::with_size(
        Default::default(),
        (540., 350.),
        container(editor).padding([30, 45]),
    );
    let pane = ui.find(Id::new("test-editor")).unwrap().bounds();
    let mut anchors = Vec::new();
    underlines.regions(None, |_, r| anchors.push(r + Vector::new(pane.x, pane.y)));
    assert_eq!(anchors.len(), 2);
    let output = tempfile::tempdir().unwrap();
    for (index, anchor) in anchors.into_iter().enumerate() {
        ui.point_at(anchor.center());
        ui.simulate([iced::Event::Mouse(mouse::Event::CursorMoved {
            position: anchor.center(),
        })]);
        let shot = ui.snapshot(&iced::Theme::Dark).unwrap();
        let bounds = ui
            .find(Id::new("editor-diagnostic-hover"))
            .unwrap()
            .bounds();
        assert_eq!(pane.intersection(&bounds), Some(bounds));
        if index == 0 {
            assert!(bounds.y >= anchor.y + anchor.height);
        } else {
            assert!(bounds.y + bounds.height <= anchor.y);
        }
        assert!(bounds.height > 64.);
        let stamp = format!("diagnostic-{index}");
        shot.matches_image(output.path().join(&stamp)).unwrap();
        if let Some(folder) = crate::infrastructure::paths::render_dir() {
            shot.matches_image(std::path::PathBuf::from(folder).join(&stamp))
                .unwrap();
        }
        let png = std::fs::read_dir(output.path())
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().starts_with(&stamp))
            .unwrap();
        let image = image::open(png.path()).unwrap().to_rgb8();
        let scale = image.width() as f32 / 540.;
        let visible_ink = |top: f32, bottom: f32| {
            ((top * scale) as u32..(bottom * scale) as u32).any(|y| {
                (((bounds.x + 8.) * scale) as u32..((bounds.x + bounds.width - 8.) * scale) as u32)
                    .any(|x| image.get_pixel(x, y).0.iter().all(|channel| *channel > 150))
            })
        };
        assert!(
            visible_ink(bounds.y + 9., bounds.y + 28.),
            "first line is missing"
        );
        assert!(
            visible_ink(
                bounds.y + bounds.height - 29.,
                bounds.y + bounds.height - 9.
            ),
            "last line is missing"
        );
        assert!(
            !visible_ink(bounds.y + 2., bounds.y + 8.),
            "text escapes its top padding"
        );
        ui.point_at(Point::ORIGIN);
        ui.snapshot(&iced::Theme::Dark).unwrap();
        assert!(ui.find(Id::new("editor-diagnostic-hover")).is_err());
    }
}

#[test]
fn a_long_diagnostic_scrolls_in_place_inside_a_short_editor() {
    let content = text_editor::Content::with_text("package main");
    let diagnostics = [Diagnostic {
        source: None,
        code: None,
        range: Range {
            start: Position {
                line: 0,
                character: 8,
            },
            end: Position {
                line: 0,
                character: 12,
            },
        },
        severity: Some(1),
        message: (0..32)
            .map(|line| format!("Diagnostic line {line}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }];
    let editor = stack![
        text_editor(&content)
            .padding(super::super::TEXT_PADDING)
            .size(16)
            .height(Length::Fill),
        view::<()>(&content, &diagnostics, true),
    ];
    let mut ui = iced_test::Simulator::with_size(Default::default(), (260., 145.), editor);
    let mut anchor = None;
    Underlines {
        content: &content,
        diagnostics: &diagnostics,
    }
    .regions(None, |_, region| anchor = Some(region));
    ui.point_at(anchor.unwrap().center());
    ui.snapshot(&iced::Theme::Dark).unwrap();
    let bounds = ui
        .find(Id::new("editor-diagnostic-hover"))
        .unwrap()
        .bounds();
    ui.point_at(bounds.center());
    let before = ui.snapshot(&iced::Theme::Dark).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let hash = temp.path().join("before-scroll");
    assert!(before.matches_hash(&hash).unwrap());
    let statuses = ui.simulate([iced::Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0., y: -8. },
    })]);
    assert_eq!(statuses, [iced::event::Status::Captured]);
    assert!(
        !ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_hash(&hash)
            .unwrap()
    );
    assert_eq!(
        ui.find(Id::new("editor-diagnostic-hover"))
            .unwrap()
            .bounds(),
        bounds
    );
}
