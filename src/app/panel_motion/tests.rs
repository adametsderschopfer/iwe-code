use super::*;
use crate::i18n::{I18n, Language};
use std::rc::Rc;

#[test]
fn spaces_sidebar_moves_between_widths_without_changing_the_saved_width() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let start = std::time::Instant::now();
    let duration = theme::PANEL_SLIDE_TRANSITION;
    app.workspace.preferences.spaces_sidebar_width = 320.;
    app.workspace.preferences.show_spaces_sidebar = false;
    app.panel_motion.slots[Slot::Spaces as usize] = Some(Slide {
        item: (),
        start,
        from: 1.,
        opening: false,
    });
    assert_eq!(app.panel_progress_at(Slot::Spaces, start), 1.);
    let halfway = app.panel_progress_at(Slot::Spaces, start + duration / 2);
    assert!((0.45..0.55).contains(&halfway));
    assert!(!app.can_resize_spaces_sidebar());

    app.workspace.preferences.show_spaces_sidebar = true;
    let restart = start + duration / 2;
    change(
        &mut app.panel_motion.slots[Slot::Spaces as usize],
        None,
        Some(()),
        restart,
    );
    assert_eq!(app.panel_progress_at(Slot::Spaces, restart), halfway);
    let _ = app.update(Message::PanelMotionFrame(restart + duration));
    assert_eq!(app.panel_progress_at(Slot::Spaces, restart + duration), 1.);
    assert!(app.can_resize_spaces_sidebar());
    assert_eq!(app.workspace.preferences.spaces_sidebar_width, 320.);
}

#[test]
fn spaces_sidebar_slides_at_full_content_width() {
    use iced_test::selector::Target;

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.preferences.spaces_sidebar_width = 320.;
    let viewport = |app: &App| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.find(iced::widget::Id::new("spaces-slide-viewport"))
            .unwrap()
    };
    let Target::Scrollable {
        content_bounds: open,
        ..
    } = viewport(&app)
    else {
        panic!("Expected a sidebar viewport");
    };
    app.workspace.preferences.show_spaces_sidebar = false;
    app.panel_motion.slots[Slot::Spaces as usize] = Some(Slide {
        item: (),
        start: Instant::now() + Duration::from_secs(2),
        from: 0.5,
        opening: false,
    });
    let Target::Scrollable {
        bounds,
        content_bounds,
        translation,
        ..
    } = viewport(&app)
    else {
        panic!("Expected a sidebar viewport during the transition");
    };
    assert_eq!(content_bounds.size(), open.size());
    assert_eq!(bounds.width, open.width / 2.);
    assert_eq!(translation.x, open.width - bounds.width);
}

#[test]
fn switching_a_panel_finishes_closing_it_before_revealing_its_replacement() {
    let start = Instant::now();
    let duration = theme::PANEL_SLIDE_TRANSITION;
    let mut slide = None;
    change(
        &mut slide,
        Some(FilePanel::Project),
        Some(FilePanel::Changes),
        start,
    );
    let closing = slide.unwrap();
    assert_eq!(closing.item, FilePanel::Project);
    assert_eq!(closing.progress(start + duration / 2), 0.5);

    advance(&mut slide, Some(FilePanel::Changes), start + duration);
    let opening = slide.unwrap();
    assert_eq!(opening.item, FilePanel::Changes);
    assert_eq!(opening.progress(start + duration), 0.);
    assert_eq!(opening.progress(start + duration + duration / 2), 0.5);

    advance(&mut slide, Some(FilePanel::Changes), start + duration * 2);
    assert!(slide.is_none());
}

#[test]
fn file_and_deployment_viewports_slide_in_opposite_directions_at_full_width() {
    use iced_test::selector::Target;

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    app.file_panel_visible = true;
    app.modules.deployment.open = true;
    let start = Instant::now() + Duration::from_secs(2);
    app.panel_motion.files = Some(Slide {
        item: FilePanel::Project,
        start,
        from: 0.5,
        opening: true,
    });
    app.panel_motion.slots[Slot::Deployment as usize] = Some(Slide {
        item: (),
        start,
        from: 0.5,
        opening: true,
    });

    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
    for (id, translate) in [
        ("file-panel-slide-viewport", true),
        ("deployment-slide-viewport", false),
    ] {
        let Target::Scrollable {
            bounds,
            content_bounds,
            translation,
            ..
        } = ui.find(iced::widget::Id::new(id)).unwrap()
        else {
            panic!("Expected a panel viewport");
        };
        assert!((bounds.width * 2. - content_bounds.width).abs() < 1.);
        if translate {
            assert!((translation.x - bounds.width).abs() < 1.);
        } else {
            assert_eq!(translation.x, 0.);
        }
    }
}

#[test]
fn closing_a_bottom_panel_keeps_its_full_layout_until_the_split_reaches_the_edge() {
    use iced_test::selector::Target;

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    app.modules.docker.open = true;
    app.sync_panels();
    let previous = app.bottom_target();
    app.modules.docker.open = false;
    app.sync_panels();
    let start = Instant::now();
    let duration = theme::PANEL_SLIDE_TRANSITION;
    change(
        &mut app.panel_motion.bottom,
        Some(ModuleId::Docker),
        None,
        start,
    );
    app.update_bottom_view(previous, None, start + duration / 2);
    assert_eq!(app.panes.len(), 1);
    assert_eq!(app.animated_bottom_panes().unwrap().0.len(), 2);

    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let Target::Container { bounds, .. } = ui
        .find(iced::widget::Id::new("module-slide-viewport"))
        .unwrap()
    else {
        panic!("Expected the outgoing module viewport");
    };
    let Target::Container {
        bounds: content, ..
    } = ui
        .find(iced::widget::Id::new("module-slide-content"))
        .unwrap()
    else {
        panic!("Expected the outgoing module content");
    };
    assert!((bounds.height * 2. - content.height).abs() < 2.);
    assert_eq!(bounds.y, content.y);
    drop(ui);

    app.advance_panel_motion(start + duration);
    assert!(app.animated_bottom_panes().is_none());
}

#[test]
fn toggling_panels_in_the_workspace_starts_the_shared_transition() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.window_id = Some(iced::window::Id::unique());
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    app.file_panel_visible = true;
    let animate = !windows::reduce_motion();

    let _ = app.update(Message::ToggleFilePanel(FilePanel::Project));
    let _ = app.update(Message::Module(super::super::modules::Event::Toggle(
        ModuleId::Deployment,
    )));
    let _ = app.update(Message::Module(super::super::modules::Event::Toggle(
        ModuleId::Docker,
    )));

    assert!(!app.file_panel_visible);
    assert!(app.module_open(ModuleId::Deployment));
    assert!(app.module_open(ModuleId::Docker));
    assert_eq!(app.file_panel_slide().2, animate);
    assert_eq!(app.panel_moving(Slot::Deployment), animate);
    assert_eq!(app.animated_bottom_panes().is_some(), animate);
}

#[test]
fn the_top_edge_keeps_the_bottom_of_the_panel_in_view_while_closing() {
    use crate::ui::panel_slide::{Edge, viewport};
    use iced::{
        Length,
        widget::{Id, space},
    };
    use iced_test::selector::Target;

    let panel = viewport::<Message>(space().height(200), Edge::Top, 200., 80.)
        .id("top-panel")
        .width(Length::Fill);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (560., 480.), panel);
    let Target::Scrollable {
        bounds,
        content_bounds,
        translation,
        ..
    } = ui.find(Id::new("top-panel")).unwrap()
    else {
        panic!("Expected an anchored viewport");
    };
    assert_eq!(bounds.height, 80.);
    assert_eq!(content_bounds.height, 200.);
    assert_eq!(translation.y, 120.);
}

#[test]
fn external_zones_do_not_move_the_workspace_toolbar() {
    use iced::widget::Id;

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    let bounds = |app: &App| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        ui.find(Id::new("file-toolbar-divider"))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let baseline = bounds(&app);
    for slot in [Slot::Top, Slot::Left, Slot::Bottom] {
        app.panel_motion.slots[slot as usize] = Some(Slide {
            item: (),
            start: Instant::now() + Duration::from_secs(2),
            from: 0.5,
            opening: true,
        });
        assert_eq!(bounds(&app), baseline);
    }
}
