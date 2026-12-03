use super::iced::{event, widget::canvas::Program};
use super::*;

#[test]
fn symbol_range_preserves_byte_positions_and_custom_element_names() {
    let line = "🌱 <my-card> élève-left, $item";
    for word in ["my-card", "élève", "left", "$item"] {
        let start = line.find(word).unwrap();
        for (offset, _) in word.char_indices() {
            assert_eq!(
                symbol_range(line, start + offset),
                Some(start..start + word.len())
            );
        }
    }
    assert!(symbol_range(line, line.find("ève-").unwrap() + "ève".len()).is_none());
    assert!(symbol_range(line, line.find(',').unwrap()).is_none());
}

#[test]
fn command_hits_the_same_asset_on_its_slash_space_and_extension() {
    let line = r#"<img src="./icons/dark logo.svg">"#;
    let buffer = Buffer::new(line.into(), Target::Local("page.html".into()));
    let bounds = Rectangle::with_size(Size::new(550., 100.));
    let _ui: iced_test::Simulator<'_, Message, Theme> = iced_test::Simulator::with_size(
        iced::Settings::default(),
        bounds.size(),
        iced::widget::text_editor(&buffer.content)
            .padding(TEXT_PADDING)
            .on_action(|action| Message::Editor(Event::Action(1, action))),
    );
    let link = Link {
        buffer: &buffer,
        tab: 1,
        enabled: true,
        command: true,
        resolved: None,
    };
    let start = line.find("./").unwrap();
    let end = line.rfind('"').unwrap();
    for (index, ch) in line
        .char_indices()
        .filter(|(byte, _)| (start..end).contains(byte))
    {
        let cursor = buffer.content.with_editor(|editor| {
            let run = editor.buffer().layout_runs().next().unwrap();
            let glyph = run.glyphs.iter().find(|g| g.start == index).unwrap();
            mouse::Cursor::Available(Point::new(
                TEXT_PADDING + glyph.x + glyph.w / 2.,
                TEXT_PADDING + run.line_top + run.line_height / 2.,
            ))
        });
        assert_eq!(link.hit(bounds, cursor, true).unwrap().0.bytes, start..end);
        if matches!(ch, '.' | '/' | ' ') {
            assert!(link.hit(bounds, cursor, false).is_none());
        }
    }
}

#[test]
fn native_glyph_hit_underlines_only_a_confirmed_target_while_command_is_held() {
    let buffer = Buffer::new("call(other)".into(), Target::Local("source.ts".into()));
    let bounds = Rectangle::with_size(Size::new(360., 110.));
    // The real text editor shapes the glyphs before the overlay handles input.
    let _ui: iced_test::Simulator<'_, Message, Theme> = iced_test::Simulator::with_size(
        iced::Settings::default(),
        bounds.size(),
        iced::widget::text_editor(&buffer.content)
            .padding(TEXT_PADDING)
            .on_action(|action| Message::Editor(Event::Action(1, action))),
    );
    let cursor = |index: usize| {
        buffer.content.with_editor(|editor| {
            let run = editor.buffer().layout_runs().next().unwrap();
            let glyph = &run.glyphs[index];
            mouse::Cursor::Available(Point::new(
                TEXT_PADDING + glyph.x + glyph.w / 2.,
                TEXT_PADDING + run.line_top + run.line_height / 2.,
            ))
        })
    };
    let symbol = Symbol {
        line: 0,
        bytes: 0..4,
    };
    let mut link = Link {
        buffer: &buffer,
        tab: 1,
        enabled: true,
        command: false,
        resolved: None,
    };
    let mut state = State::default();
    let modifiers = |m| iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m));
    let moved = iced::Event::Mouse(mouse::Event::CursorMoved {
        position: Point::ORIGIN,
    });
    let pressed = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    assert!(
        link.update(&mut state, &pressed, bounds, cursor(1))
            .is_none()
    );
    let (message, _, status) = link
        .update(
            &mut state,
            &modifiers(keyboard::Modifiers::COMMAND),
            bounds,
            cursor(1),
        )
        .unwrap()
        .into_inner();
    assert!(
        matches!(message, Some(Message::Editor(Event::PointAtDefinition(1, Some(ref hit)))) if hit == &symbol)
    );
    assert_eq!(status, event::Status::Ignored);
    assert!(link.update(&mut state, &moved, bounds, cursor(3)).is_none());
    assert_eq!(
        link.mouse_interaction(&state, bounds, cursor(2)),
        mouse::Interaction::None
    );
    link.resolved = Some(&symbol);
    let area = link.underline(&state, bounds, cursor(2)).unwrap();
    assert_eq!(area.x, TEXT_PADDING);
    assert!(area.width > 0.);
    assert_eq!(
        link.mouse_interaction(&state, bounds, cursor(2)),
        mouse::Interaction::Pointer
    );
    assert_eq!(
        link.mouse_interaction(&state, bounds, cursor(5)),
        mouse::Interaction::None
    );
    assert!(
        link.hit(
            bounds,
            mouse::Cursor::Available(Point::new(310., 19.)),
            true
        )
        .is_none()
    );
    let (message, _, status) = link
        .update(&mut state, &pressed, bounds, cursor(2))
        .unwrap()
        .into_inner();
    assert!(
        matches!(message, Some(Message::Editor(Event::ClickDefinition(1, ref clicked))) if clicked == &symbol)
    );
    assert_eq!(status, event::Status::Captured);
    for leave in [
        iced::Event::Mouse(mouse::Event::CursorLeft),
        iced::Event::Window(window::Event::Unfocused),
        modifiers(keyboard::Modifiers::empty()),
    ] {
        link.update(
            &mut state,
            &modifiers(keyboard::Modifiers::COMMAND),
            bounds,
            cursor(1),
        );
        let (message, _, _) = link
            .update(&mut state, &leave, bounds, mouse::Cursor::Unavailable)
            .unwrap()
            .into_inner();
        assert!(matches!(
            message,
            Some(Message::Editor(Event::PointAtDefinition(1, None)))
        ));
        assert!(
            link.underline(&state, bounds, mouse::Cursor::Unavailable)
                .is_none()
        );
    }
    assert!(link.underline(&state, bounds, cursor(1)).is_none());
    assert!(
        link.update(&mut state, &pressed, bounds, cursor(1))
            .is_none()
    );
}
