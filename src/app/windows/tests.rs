use super::*;
use crate::ui::theme::iced;
use crate::{
    app::Navigation,
    i18n::{I18n, Language},
};
use std::rc::Rc;

fn render_language_servers(
    app: &App,
) -> iced_test::Simulator<'_, Message, crate::ui::theme::Theme> {
    iced_test::Simulator::with_size(
        Default::default(),
        settings_settings().min_size.unwrap(),
        app.view_window(app.windows.settings.unwrap()),
    )
}

#[test]
fn language_server_search_matches_programs_and_custom_paths_in_each_locale() {
    for locale in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(locale)));
        let _ = app.open_settings();
        app.settings_tab = crate::app::SettingsTab::LanguageServers;
        app.workspace
            .preferences
            .language_servers
            .insert("go".into(), "/tools/work/gopls".into());
        let _ = app.update(Message::SearchLanguageServers("  PYRIGHT  ".into()));
        let mut ui = render_language_servers(&app);
        assert!(ui.find("Python").is_ok());
        assert!(ui.find("Go").is_err());
        let _ = ui
            .click(iced::widget::Id::new("language-server-custom-filter"))
            .unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = render_language_servers(&app);
        assert!(ui.find(app.i18n.text(Key::LanguageServerNoMatches)).is_ok());
        ui.click(app.i18n.text(Key::StoreResetFilters)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = render_language_servers(&app);
        assert!(ui.find("Go").is_ok() && ui.find("Python").is_ok());
        drop(ui);
        let _ = app.update(Message::FilterCustomServerPaths(true));
        let _ = app.update(Message::SearchLanguageServers(" WORK Go ".into()));
        let mut ui = render_language_servers(&app);
        assert!(ui.find("Go").is_ok());
        assert!(ui.find("Python").is_err());
        ui.click(iced::widget::Id::new("language-server-path-go"))
            .unwrap();
        assert!(matches!(
            ui.into_messages().next(),
            Some(Message::ChooseLanguageServer(
                crate::domain::language::Language::Go
            ))
        ));
    }
}

#[test]
fn language_server_diagnostic_opens_the_matching_program_even_after_filtering_custom_paths() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.update(Message::FilterCustomServerPaths(true));
    let _ = app.update(Message::ShowLanguageServer("gopls".into()));
    assert_eq!(app.settings_tab, crate::app::SettingsTab::LanguageServers);
    let mut ui = render_language_servers(&app);
    assert!(ui.find("Go").is_ok());
    assert!(ui.find("Python").is_err());
}

#[test]
fn language_server_interpreter_appears_for_python_projects_files_and_explicit_searches() {
    use crate::domain::workspace::FileEntry;
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.open_settings();
    app.settings_tab = crate::app::SettingsTab::LanguageServers;
    let root = std::path::PathBuf::from("react-workspace");
    app.workspace
        .create_space("Work".into(), vec![root.clone()])
        .unwrap();
    let interpreter = || iced::widget::Id::new("language-server-path-project-interpreter");
    assert!(render_language_servers(&app).find(interpreter()).is_err());
    app.preview_mut().path = Some(root.join("component.jsx"));
    assert!(render_language_servers(&app).find(interpreter()).is_err());
    let _ = app.update(Message::SearchLanguageServers("python".into()));
    assert!(render_language_servers(&app).find(interpreter()).is_ok());
    let _ = app.update(Message::SearchLanguageServers(String::new()));
    app.preview_mut().path = Some(root.join("settings.py"));
    assert!(render_language_servers(&app).find(interpreter()).is_ok());
    app.preview_mut().path = None;
    app.tree.insert(
        root.clone(),
        vec![FileEntry {
            path: root.join("pyproject.toml"),
            name: "pyproject.toml".into(),
            directory: false,
        }],
    );
    assert!(render_language_servers(&app).find(interpreter()).is_ok());
    app.tree.clear();
    app.workspace
        .preferences
        .python_interpreters
        .insert(root, "/tools/python".into());
    assert!(render_language_servers(&app).find(interpreter()).is_ok());
}

#[test]
fn language_server_actions_fit_in_each_language_and_target_their_row() {
    use crate::domain::language::Language as DocumentLanguage;

    for locale in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(locale)));
        let id = window::Id::unique();
        app.windows.settings = Some(id);
        app.settings_tab = super::super::SettingsTab::LanguageServers;
        app.workspace
            .preferences
            .language_servers
            .insert("python".into(), "/tools/pyright-langserver".into());
        let size = settings_settings().min_size.unwrap();
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), size, app.view_window(id));
        for control in ["detect", "path", "install", "automatic"] {
            let bounds = ui
                .click(iced::widget::Id::from(format!(
                    "language-server-{control}-python"
                )))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(bounds.x + bounds.width <= size.width && bounds.width > 24.);
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(messages.as_slice(), [
            Message::DetectLanguageServer(DocumentLanguage::Python),
            Message::ChooseLanguageServer(DocumentLanguage::Python),
            Message::OpenUrl(url),
            Message::ResetLanguageServer(DocumentLanguage::Python),
        ] if url == "https://microsoft.github.io/pyright/#/installation"));
    }
}

#[tokio::test]
async fn language_server_detection_and_paths_stay_scoped_to_the_chosen_language() {
    use crate::domain::language::Language as DocumentLanguage;
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};

    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_path_buf();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.save_blocked = true;
    let check = app.update(Message::LanguageServerChosen(
        DocumentLanguage::Python,
        Some(path.clone()),
    ));
    assert_eq!(
        app.workspace.preferences.language_servers["python"],
        path.to_str().unwrap()
    );
    let duplicate = app.update(Message::DetectLanguageServer(DocumentLanguage::Python));
    assert!(task::into_stream(duplicate).is_none());
    let mut result = task::into_stream(check).unwrap();
    let Some(Action::Output(
        message @ Message::LanguageServerDetected(DocumentLanguage::Python, _, true),
    )) = result.next().await
    else {
        panic!("Expected detection to find the selected path");
    };
    let _ = app.update(message.clone());
    assert_eq!(app.editor.server_checks.get("python"), Some(&true));
    let _ = app.update(Message::ResetLanguageServer(DocumentLanguage::Python));
    let _ = app.update(message);
    assert!(
        !app.workspace
            .preferences
            .language_servers
            .contains_key("python")
    );
    assert!(app.editor.server_checks.is_empty());
}

#[test]
fn window_zoom_slider_previews_during_drag_and_applies_on_release() {
    use iced::{Event, Point, keyboard, mouse};

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        settings_settings().min_size.unwrap(),
        app.view_window(id),
    );
    let slider = ui
        .find(iced::widget::Id::new("settings-window-zoom"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    ui.point_at(slider.center());
    ui.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0., y: 1. },
        }),
        Event::Keyboard(keyboard::Event::ModifiersChanged(
            keyboard::Modifiers::empty(),
        )),
    ]);
    let end = Point::new(slider.x + slider.width * 0.75, slider.center_y());
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    ui.point_at(end);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: end }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        messages.as_slice(),
        [
            Message::PreviewWindowZoom(_),
            Message::PreviewWindowZoom(_),
            Message::ApplyWindowZoom
        ]
    ));
    for message in messages.into_iter().take(2) {
        let _ = app.update(message);
        assert_eq!(app.workspace.preferences.window_zoom, 100);
        assert!(!app.saving);
    }
    let preview = app.window_zoom_preview();
    assert!(preview > 100);
    let _ = app.update(Message::ApplyWindowZoom);
    assert_eq!(app.workspace.preferences.window_zoom, preview);
    assert!(app.saving);
}

#[test]
fn zoom_feedback_shows_the_applied_percentage_in_the_center_of_each_window() {
    for (locale, label) in [
        (Language::English, "110%"),
        (Language::Russian, "110\u{a0}%"),
        (Language::Spanish, "110\u{a0}%"),
    ] {
        let mut app = App::new(Rc::new(I18n::new(locale)));
        let main = window::Id::unique();
        let settings = window::Id::unique();
        app.window_id = Some(main);
        app.windows.settings = Some(settings);
        let _ = app.update(Message::PreviewWindowZoom(115));
        assert!(app.window_zoom_feedback.is_none());
        let _ = app.update(Message::Zoom(10));

        for (id, size) in [
            (main, Size::new(1440., 920.)),
            (settings, Size::new(800., 650.)),
        ] {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                size,
                app.view_window(id),
            );
            let bounds = ui
                .find(iced::widget::Id::new("window-zoom-feedback"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!((bounds.center_x() - size.width / 2.).abs() < 1.);
            assert!((bounds.center_y() - size.height / 2.).abs() < 1.);
            assert!(ui.find(label).is_ok());
        }
    }
}

#[test]
fn zoom_feedback_reappears_immediately_and_ignores_previous_timers() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.update(Message::Zoom(0));
    assert!(app.window_zoom_feedback.is_none());

    let _ = app.update(Message::SetWindowZoom(200));
    let first = app.window_zoom_feedback.unwrap();
    let _ = app.update(Message::Zoom(10));
    assert_eq!(app.window_zoom_feedback, Some(first));

    let animate = app.animations_enabled();
    let _ = app.update(Message::WindowZoomFeedbackElapsed(first));
    assert_eq!(
        matches!(app.window_zoom_feedback, Some(ZoomFeedback::Fade(_))),
        animate
    );
    let fade = app
        .window_zoom_feedback
        .unwrap_or(ZoomFeedback::Fade(Instant::now()));

    let _ = app.update(Message::Zoom(0));
    let latest = app.window_zoom_feedback.unwrap();
    assert_eq!(latest.opacity(Instant::now(), true), 1.);
    for previous in [first, fade] {
        let _ = app.update(Message::WindowZoomFeedbackElapsed(previous));
        assert_eq!(app.window_zoom_feedback, Some(latest));
    }
    assert_eq!(app.workspace.preferences.window_zoom, 100);
}

#[test]
fn zoom_feedback_fades_to_transparent() {
    let start = Instant::now();
    let fade = ZoomFeedback::Fade(start);
    assert_eq!(fade.opacity(start, true), 1.);
    assert_eq!(fade.opacity(start + ZOOM_FEEDBACK_FADE / 2, true), 0.5);
    assert_eq!(fade.opacity(start + ZOOM_FEEDBACK_FADE, true), 0.);
    assert_eq!(fade.opacity(start, false), 0.);
}

#[test]
fn zoom_feedback_hides_after_the_hold_with_animations_off() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.update(Message::SetInterfaceAnimations(false));
    let _ = app.update(Message::Zoom(10));
    let hold = app.window_zoom_feedback.unwrap();
    assert_eq!(hold.opacity(Instant::now(), false), 1.);

    let _ = app.update(Message::WindowZoomFeedbackElapsed(hold));
    assert!(app.window_zoom_feedback.is_none());
}

#[test]
fn code_and_terminal_each_offer_a_font_family_select() {
    use crate::domain::workspace::CodeFont;

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    for (tab, terminal) in [
        (super::super::SettingsTab::Code, false),
        (super::super::SettingsTab::Terminal, true),
    ] {
        app.settings_tab = tab;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            settings_settings().min_size.unwrap(),
            app.view_window(id),
        );
        assert!(
            ui.find(iced::widget::Id::new("settings-tab-panels"))
                .is_err()
        );
        let dropdown = ui
            .click(iced::widget::Id::new("settings-font-family-select"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let fira = iced::Point::new(dropdown.center_x(), dropdown.y + dropdown.height * 3.5);
        ui.point_at(fira);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: fira,
        })]);
        ui.simulate(iced_test::simulator::click());
        assert!(matches!(ui.into_messages().collect::<Vec<_>>().as_slice(),
            [Message::SetFont(target, CodeFont::FiraCode)] if *target == terminal));
    }
}

#[test]
fn settings_moves_spaces_and_its_toggle_to_the_same_side() {
    use crate::domain::workspace::Preferences;
    use iced::widget::Id;

    let legacy: Preferences = serde_json::from_str(r#"{"spaces_sidebar_width":300}"#).unwrap();
    assert!(!legacy.spaces_sidebar_right);
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.workspace.preferences = legacy.clone();
        let _ = app.open_settings();
        for right in [true, false] {
            let mut settings = iced_test::Simulator::with_size(
                Default::default(),
                settings_settings().min_size.unwrap(),
                app.view_window(app.windows.settings.unwrap()),
            );
            assert!(
                settings
                    .find(app.i18n.text(Key::SpacesSidebarRight))
                    .is_ok()
            );
            settings
                .click(Id::new("settings-spaces-sidebar-right"))
                .unwrap();
            let message = settings.into_messages().next().unwrap();
            assert!(matches!(message, Message::SetSpacesSidebarRight(value) if value == right));
            let _ = app.update(message);
            let restored: Preferences =
                serde_json::from_value(serde_json::to_value(&app.workspace.preferences).unwrap())
                    .unwrap();
            assert_eq!(restored.spaces_sidebar_right, right);
            assert_eq!(restored.spaces_sidebar_width, 300.);
            for shown in [true, false] {
                let size = main_settings().min_size.unwrap();
                let mut ui = iced_test::Simulator::with_size(Default::default(), size, app.view());
                let mut bounds = |id| ui.find(Id::new(id)).unwrap().visible_bounds().unwrap();
                let toggle = bounds("toggle-spaces-sidebar");
                let gear = bounds("nav-settings");
                if right {
                    assert!(
                        toggle.x >= gear.x + gear.width && toggle.x - gear.x - gear.width <= 12.
                    );
                } else {
                    assert!(toggle.x + toggle.width < gear.x);
                }
                if shown {
                    let panel = bounds("spaces-slide-viewport");
                    assert_eq!(panel.width, 300.);
                    assert_eq!(panel.center_x() > size.width / 2., right);
                } else {
                    assert!(ui.find(Id::new("spaces-heading")).is_err());
                }
                ui.click(Id::new("toggle-spaces-sidebar")).unwrap();
                let event = ui.into_messages().next().unwrap();
                assert!(matches!(event, Message::ToggleSpacesSidebar));
                let _ = app.update(event);
            }
        }
    }
}

#[test]
fn dragging_the_spaces_divider_saves_the_width_on_release() {
    use iced::{Event, Point, mouse};

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    for right in [false, true] {
        app.workspace.preferences.spaces_sidebar_right = right;
        let width = app.workspace.preferences.spaces_sidebar_width;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            main_settings().min_size.unwrap(),
            app.view(),
        );
        let panel = ui
            .find(iced::widget::Id::new("spaces-slide-viewport"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let edge = Point::new(
            if right {
                panel.x + 1.
            } else {
                panel.x + panel.width + 1.
            },
            160.,
        );
        let end = Point::new(edge.x + if right { -56. } else { 56. }, edge.y);
        ui.point_at(edge);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        ui.point_at(end);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: end }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(matches!(
            messages.as_slice(),
            [
                Message::ResizeSpacesSidebar(_, false),
                Message::ResizeSpacesSidebar(_, true)
            ]
        ));
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.saving);
        assert_eq!(app.workspace.preferences.spaces_sidebar_width, width + 56.);
        let saved = serde_json::to_value(&app.workspace).unwrap();
        let mut restored: crate::domain::workspace::Workspace =
            serde_json::from_value(saved).unwrap();
        restored.normalize();
        assert_eq!(restored.preferences.spaces_sidebar_width, width + 56.);
    }
}

#[cfg(not(target_os = "windows"))]
#[test]
fn workspace_header_separates_window_controls_from_the_project_title() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec![std::path::PathBuf::from("project")]);
    app.workspace.select_project(0, 0);
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings {
            default_font: theme::font(),
            ..Default::default()
        },
        main_settings().min_size.unwrap(),
        app.view(),
    );
    let mut bounds = |id| {
        ui.find(iced::widget::Id::new(id))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let toggle = bounds("toggle-spaces-sidebar");
    let separator = bounds("workspace-header-separator");
    let folder = bounds("workspace-heading-folder");
    let title = bounds("workspace-heading");
    let files = bounds("file-panel-project");
    let toolbar_divider = bounds("file-toolbar-divider");
    let header = bounds("window-header-drag-area");
    let toolbar_width =
        toolbar_divider.x + toolbar_divider.width - (files.x - theme::FILE_PANEL_TOOL_INSET);
    assert!((header.height - toolbar_width).abs() < 0.5);
    assert!(toggle.x + toggle.width <= separator.x);
    assert!((separator.x + separator.width + theme::FILE_PANEL_TOOL_INSET - files.x).abs() < 0.5);
    assert!(separator.x + separator.width < folder.x);
    assert!(folder.x + folder.width < title.x);
    assert!((toggle.center_y() - folder.center_y()).abs() < 0.5);
    assert!((folder.center_y() - title.center_y()).abs() < 0.5);
    assert!(
        (bounds("nav-settings").center_x() - bounds("deployment-toggle").center_x()).abs() < 0.5
    );
}

#[test]
fn workspace_header_hides_and_restores_the_spaces_sidebar() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        let root = std::path::PathBuf::from("project");
        app.workspace
            .create_space("Work".into(), vec![root.clone()]);
        let _ = app.open_file(root.join("readme.md"));
        let tab = app.preview().id;
        let size = main_settings().min_size.unwrap();
        let toggle = iced::widget::Id::new("toggle-spaces-sidebar");
        let spaces = iced::widget::Id::new("spaces-heading");
        let source = iced::widget::Id::new("source-preview");
        let settings = iced::Settings {
            default_font: theme::font(),
            ..Default::default()
        };
        let mut widths = Vec::new();

        for shown in [true, false, true] {
            assert_eq!(app.workspace.preferences.show_spaces_sidebar, shown);
            assert_eq!(app.workspace.directory(), Some(&root));
            assert_eq!(app.preview().id, tab);
            let mut ui = iced_test::Simulator::with_size(settings.clone(), size, app.view());
            assert_eq!(ui.find(spaces.clone()).is_ok(), shown);
            widths.push(
                ui.find(source.clone())
                    .unwrap()
                    .visible_bounds()
                    .unwrap()
                    .width,
            );
            if cfg!(target_os = "macos") {
                let button = ui.find(toggle.clone()).unwrap().visible_bounds().unwrap();
                assert_eq!(button.x, theme::MACOS_WINDOW_CONTROLS_WIDTH);
                assert!((button.center_y() - theme::WORKSPACE_HEADER_HEIGHT / 2.).abs() < 0.5);
                assert_eq!(button.height, 40.);
            }
            ui.click(toggle.clone()).unwrap();
            let messages: Vec<_> = ui
                .into_messages()
                .map(crate::app::modules::host_message)
                .collect();
            assert!(matches!(
                messages.as_slice(),
                [Message::ToggleSpacesSidebar]
            ));
            let _ = app.update(Message::ToggleSpacesSidebar);
        }

        assert!(widths[1] > widths[0]);
        assert_eq!(widths[2], widths[0]);
        let json = serde_json::to_string(&app.workspace).unwrap();
        let restored: crate::domain::workspace::Workspace = serde_json::from_str(&json).unwrap();
        assert!(!restored.preferences.show_spaces_sidebar);
    }
}

#[test]
fn settings_reuses_one_window_and_preserves_workspace_navigation() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.window_id = Some(window::Id::unique());
    app.navigation = Navigation::Files;
    assert!(app.update(Message::Navigate(Navigation::Settings)).units() > 0);
    let id = app.windows.settings.unwrap();
    assert_ne!(Some(id), app.window_id);
    assert_eq!(app.navigation, Navigation::Files);
    assert!(app.update(Message::Navigate(Navigation::Settings)).units() > 0);
    assert_eq!(app.windows.settings, Some(id));
    let _ = app.update(Message::Window(Event::Closed(id)));
    assert!(app.windows.settings.is_none());
    assert!(app.window_id.is_some());
    let _ = app.update(Message::Navigate(Navigation::Settings));
    assert_ne!(app.windows.settings, Some(id));
}

#[test]
fn settings_shortcuts_never_close_source_tabs_or_open_workspace_dialogs() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.window_id = Some(window::Id::unique());
    let _ = app.open_settings();
    let id = app.windows.settings.unwrap();
    let tabs = app.tabs.files.len();
    let _ = app.update(Message::WindowShortcut(
        id,
        Box::new(Message::CloseActiveTab),
    ));
    assert_eq!(app.tabs.files.len(), tabs);
    let _ = app.update(Message::WindowShortcut(
        id,
        Box::new(Message::GoToLine(
            super::super::line_navigation::Event::Open,
        )),
    ));
    assert!(app.line_navigation.is_none());
    assert!(app.window_id.is_some());
}

#[test]
fn settings_window_fits_all_languages_without_the_project_sidebar() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let _ = app.open_settings();
        let id = app.windows.settings.unwrap();
        assert_eq!(app.window_title(id), app.i18n.text(Key::Settings));
        for size in [
            settings_settings().size,
            settings_settings().min_size.unwrap(),
        ] {
            for tab in [
                super::super::SettingsTab::General,
                super::super::SettingsTab::Code,
                super::super::SettingsTab::Terminal,
                super::super::SettingsTab::LanguageServers,
                super::super::SettingsTab::Modules,
                super::super::SettingsTab::Shortcuts,
                super::super::SettingsTab::About,
            ] {
                app.settings_tab = tab;
                let mut ui = iced_test::Simulator::with_size(
                    iced::Settings {
                        default_font: theme::font(),
                        ..Default::default()
                    },
                    size,
                    app.view_window(id),
                );
                assert!(ui.find(iced::widget::Id::new("nav-settings")).is_err());
                let title = ui
                    .find(iced::widget::Id::new("settings-section-heading"))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!(title.x >= 0. && title.y >= 0.);
                assert!(title.x + title.width <= size.width);
                assert!(title.y + title.height <= size.height);
                let navigation = ui
                    .find(iced::widget::Id::new("settings-navigation"))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                let heading = ui
                    .find(iced::widget::Id::new("settings-section-heading"))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!(heading.x >= navigation.x + navigation.width);
                let first_label = match tab {
                    super::super::SettingsTab::General => Key::Language,
                    super::super::SettingsTab::Code => Key::FontFamily,
                    super::super::SettingsTab::Terminal => Key::TerminalProfile,
                    super::super::SettingsTab::LanguageServers => Key::LanguageServersDescription,
                    super::super::SettingsTab::Modules => Key::ModulesDescription,
                    super::super::SettingsTab::Shortcuts => Key::GoToLine,
                    super::super::SettingsTab::About => Key::AppTitle,
                    _ => unreachable!(),
                };
                let label = ui
                    .find(app.i18n.text(first_label))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!((label.x - heading.x - theme::SETTINGS_CONTENT_INSET).abs() < 1.);
                assert!(
                    label.y < heading.y + heading.height + 80.,
                    "{tab:?}: {label:?}, {heading:?}"
                );
                if tab == super::super::SettingsTab::Code {
                    for key in [Key::RestoreProjectTabs, Key::RestoreProjectTabsDescription] {
                        let bounds = ui
                            .find(app.i18n.text(key))
                            .unwrap()
                            .visible_bounds()
                            .unwrap();
                        assert!(bounds.x >= heading.x);
                        assert!(bounds.x + bounds.width <= size.width);
                    }
                }
                if let Some(output) =
                    std::env::var_os("IWE_SETTINGS_RENDER_DIR").map(std::path::PathBuf::from)
                {
                    std::fs::create_dir_all(&output).unwrap();
                    ui.snapshot(&app.theme())
                        .unwrap()
                        .matches_image(
                            output.join(format!("settings-{language:?}-{tab:?}-{}", size.width)),
                        )
                        .unwrap();
                }
                let mut previous = None;
                for name in ["general", "code", "modules", "shortcuts", "about"] {
                    let bounds = ui
                        .find(iced::widget::Id::from(format!("settings-tab-{name}")))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    assert!(
                        bounds.x >= navigation.x
                            && bounds.x + bounds.width <= navigation.x + navigation.width
                    );
                    if let Some(previous) = previous {
                        assert!(bounds.y > previous);
                    }
                    previous = Some(bounds.y);
                }
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                {
                    let header = ui
                        .find(iced::widget::Id::new("settings-window-header"))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    assert_eq!(header.y, 0.);
                    assert_eq!(header.height, theme::SETTINGS_HEADER_HEIGHT);
                    assert!(navigation.y >= header.y + header.height);
                }
                ui.click(iced::widget::Id::new("settings-tab-about"))
                    .unwrap();
                assert!(ui.into_messages().any(|message| matches!(
                    message,
                    Message::SelectSettingsTab(super::super::SettingsTab::About)
                )));
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn settings_content_covers_the_native_titlebar_without_hiding_system_controls() {
    let settings = settings_settings();
    assert!(settings.decorations);
    assert!(!settings.transparent);
    assert!(settings.platform_specific.fullsize_content_view);
    assert!(settings.platform_specific.titlebar_transparent);
    assert!(settings.platform_specific.title_hidden);
}

#[cfg(target_os = "windows")]
#[test]
fn windows_caption_controls_center_in_both_headers_and_reach_the_resize_strip() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    let _ = app.open_settings();
    let id = app.windows.settings.unwrap();

    for maximized in [false, true] {
        app.window_maximized = maximized;
        app.windows.maximized = maximized;
        for (view, size, header_id) in [
            (app.view(), main_settings().size, "window-header-drag-area"),
            (
                app.view_window(id),
                settings_settings().size,
                "settings-window-header",
            ),
        ] {
            let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, view);
            let mut bounds = |id| {
                ui.find(iced::widget::Id::new(id))
                    .unwrap()
                    .visible_bounds()
                    .unwrap()
            };
            let header = bounds(header_id);
            let caption = bounds("windows-caption-controls");
            let right_edge = if maximized {
                0.
            } else {
                theme::WINDOW_RESIZE_GRIP
            };
            assert!((caption.center_y() - header.center_y()).abs() < 0.5);
            assert!(caption.y >= right_edge);
            assert!((size.width - caption.x - caption.width - right_edge).abs() < 0.5);
            if header_id == "window-header-drag-area" {
                let settings = bounds("nav-settings");
                assert!(settings.x + settings.width < caption.x);
            }
        }
    }
}

#[cfg(target_os = "windows")]
#[test]
fn secondary_windows_draw_a_visible_frame() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.open_settings();
    let id = app.windows.settings.unwrap();
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        settings_settings().size,
        app.view_window(id),
    );
    assert!(
        ui.find(iced::widget::Id::new("settings-window-frame"))
            .is_ok()
    );
    let frame = theme::window_frame(&iced::Theme::Dark);
    assert_eq!(frame.border.width, 1.);
    assert_ne!(frame.border.color, iced::Color::TRANSPARENT);
    assert!(frame.background.is_some());
}

#[test]
fn deployment_editors_fit_the_settings_window_and_keep_keys_inside_connections() {
    use crate::{
        app::SettingsTab,
        domain::deployment::{Authentication, Connection, Mapping, Profile},
    };
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let project = std::env::temp_dir().join("sample-shop");
        app.workspace
            .create_space("Example".into(), vec![project.clone()]);
        let directory = app.workspace.directory().cloned();
        app.modules
            .deployment
            .sync_context(app.workspace.selected_space, directory.as_deref());
        let connection = Connection {
            id: "staging".into(),
            name: "Staging".into(),
            host: "staging.example.invalid".into(),
            port: 22,
            username: "deploy".into(),
            authentication: Authentication::Agent,
            ..Default::default()
        };
        app.workspace
            .deployment
            .connections
            .push(connection.clone());
        app.modules.deployment.connection = Some(connection);
        app.modules.deployment.port = "22".into();
        let profile = Profile {
            id: "development".into(),
            name: "Development".into(),
            project,
            connection: "staging".into(),
            root: "/srv/shop".into(),
            mappings: vec![Mapping {
                local: "public".into(),
                remote: "www".into(),
            }],
            excluded: vec!["cache".into()],
            default: true,
        };
        app.workspace.spaces[0].deployments.push(profile.clone());
        app.modules.deployment.profile = Some(profile);
        app.modules.deployment.operation_label = Some(Key::DeploymentCompare);
        app.modules.deployment.operation_path = "/sample-shop/index.html".into();
        app.modules.deployment.status = Some(Key::DeploymentComparisonReady);
        let _ = app.open_deployment_settings(false);
        let _ = app.open_deployment_settings(true);
        for tab in [SettingsTab::Connections, SettingsTab::Deployment] {
            let id = if tab == SettingsTab::Connections {
                app.windows.connections.unwrap()
            } else {
                app.windows.deployment.unwrap()
            };
            for size in [
                settings_settings().size,
                settings_settings().min_size.unwrap(),
            ] {
                let mut ui = iced_test::Simulator::with_size(
                    iced::Settings {
                        default_font: theme::font(),
                        ..Default::default()
                    },
                    size,
                    app.view_window(id),
                );
                assert!(
                    ui.find(iced::widget::Id::new("settings-tab-deployment-keys"))
                        .is_err()
                );
                assert!(
                    ui.find(iced::widget::Id::new("settings-navigation"))
                        .is_err()
                );
                assert!(ui.find(app.i18n.text(Key::SettingsSaved)).is_err());
                let save = ui
                    .find(app.i18n.text(Key::DeploymentSave))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                let name = ui
                    .find(app.i18n.text(Key::DeploymentName))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!(name.x >= 176.);
                assert!(save.x + save.width <= size.width && save.y + save.height <= size.height);
                if tab == SettingsTab::Connections {
                    assert!(ui.find(app.i18n.text(Key::DeploymentKeys)).is_err());
                    let warning = ui
                        .find(app.i18n.text(Key::DeploymentConnectionsHelp))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    assert!(warning.y > name.y && warning.y + warning.height <= save.y);
                }
            }
            if tab == SettingsTab::Deployment {
                for key in [Key::DeploymentMappings, Key::DeploymentExclusions] {
                    let mut ui = iced_test::Simulator::with_size(
                        iced::Settings::default(),
                        settings_settings().size,
                        app.view_window(id),
                    );
                    ui.click(app.i18n.text(key)).unwrap();
                    for message in ui.into_messages() {
                        let _ = app.update(message);
                    }
                    let mut ui = iced_test::Simulator::with_size(
                        iced::Settings::default(),
                        settings_settings().size,
                        app.view_window(id),
                    );
                    assert!(ui.find("/sample-shop/index.html").is_err());
                    assert!(
                        ui.find(app.i18n.text(Key::DeploymentComparisonReady))
                            .is_err()
                    );
                }
                app.modules.deployment.profile_tab = Default::default();
            }
            if let Some(output) =
                std::env::var_os("IWE_DEPLOYMENT_RENDER_DIR").map(std::path::PathBuf::from)
            {
                std::fs::create_dir_all(&output).unwrap();
                let mut ui = iced_test::Simulator::with_size(
                    iced::Settings {
                        default_font: theme::font(),
                        ..Default::default()
                    },
                    settings_settings().size,
                    app.view_window(id),
                );
                ui.snapshot(&iced::Theme::Dark)
                    .unwrap()
                    .matches_image(output.join(format!("deployment-{language:?}-{tab:?}")))
                    .unwrap();
                drop(ui);
                if tab == SettingsTab::Deployment {
                    for key in [Key::DeploymentMappings, Key::DeploymentExclusions] {
                        let mut ui = iced_test::Simulator::with_size(
                            iced::Settings {
                                default_font: theme::font(),
                                ..Default::default()
                            },
                            settings_settings().min_size.unwrap(),
                            app.view_window(id),
                        );
                        ui.click(app.i18n.text(key)).unwrap();
                        for message in ui.into_messages() {
                            let _ = app.update(message);
                        }
                        let mut capture = iced_test::Simulator::with_size(
                            iced::Settings {
                                default_font: theme::font(),
                                ..Default::default()
                            },
                            settings_settings().min_size.unwrap(),
                            app.view_window(id),
                        );
                        capture
                            .snapshot(&iced::Theme::Dark)
                            .unwrap()
                            .matches_image(output.join(format!("deployment-{language:?}-{key:?}")))
                            .unwrap();
                    }
                } else {
                    let _ = app.update_module(crate::app::modules::Event::Deployment(
                        crate::modules::deployment::Event::OpenKeys,
                    ));
                    let _ = app.update_module(crate::app::modules::Event::Deployment(
                        crate::modules::deployment::Event::NewKey,
                    ));
                    let mut capture = iced_test::Simulator::with_size(
                        iced::Settings {
                            default_font: theme::font(),
                            ..Default::default()
                        },
                        settings_settings().min_size.unwrap(),
                        app.view_window(id),
                    );
                    capture
                        .snapshot(&iced::Theme::Dark)
                        .unwrap()
                        .matches_image(output.join(format!("deployment-{language:?}-KeyDialog")))
                        .unwrap();
                    drop(capture);
                    let _ = app.update_module(crate::app::modules::Event::Deployment(
                        crate::modules::deployment::Event::CloseDialog,
                    ));
                    let _ = app.update_module(crate::app::modules::Event::Deployment(
                        crate::modules::deployment::Event::CloseDialog,
                    ));
                }
            }
        }
    }
}

#[test]
fn deployment_window_is_separate_reused_and_closes_independently() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let _ = app.open_settings();
    let settings = app.windows.settings.unwrap();
    let _ = app.open_deployment_settings(false);
    let deployment = app.windows.deployment.unwrap();
    let _ = app.open_deployment_settings(true);
    let connections = app.windows.connections.unwrap();
    assert_ne!(settings, deployment);
    assert_ne!(connections, deployment);
    assert_ne!(connections, settings);
    assert_eq!(
        app.window_title(deployment),
        app.i18n.text(Key::DeploymentProfiles)
    );
    let _ = app.open_deployment_settings(false);
    assert_eq!(app.windows.deployment, Some(deployment));
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (1120., 760.),
        app.view_window(settings),
    );
    assert!(
        ui.find(iced::widget::Id::new("settings-tab-deployment"))
            .is_err()
    );
    assert!(
        ui.find(iced::widget::Id::new("settings-tab-connections"))
            .is_err()
    );
    drop(ui);
    let _ = app.update(Message::Window(Event::Closed(settings)));
    assert_eq!(app.windows.deployment, Some(deployment));
    assert!(app.windows.settings.is_none());
    let _ = app.update(Message::Window(Event::Closed(deployment)));
    assert!(app.windows.deployment.is_none());
    assert_eq!(app.windows.connections, Some(connections));
}

#[test]
fn server_editor_lists_other_spaces_and_saves_project_moves() {
    use crate::{
        app::modules::deployment_message,
        domain::deployment::{Connection, Mapping, Profile},
        modules::deployment::Event as DeploymentEvent,
    };
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let first = std::env::temp_dir().join("first-project");
    let second = std::env::temp_dir().join("second-project");
    app.workspace
        .create_space("First".into(), vec![first.clone()]);
    app.workspace
        .create_space("Second".into(), vec![second.clone()]);
    app.workspace.selected_space = Some(0);
    app.workspace.selected_project = Some(0);
    app.workspace.deployment.connections.push(Connection {
        id: "connection".into(),
        ..Connection::default()
    });
    app.workspace.spaces[1].deployments.push(Profile {
        id: "server".into(),
        name: "Shared server".into(),
        project: second,
        connection: "connection".into(),
        root: "/site".into(),
        mappings: vec![Mapping {
            local: "public".into(),
            remote: "www".into(),
        }],
        default: true,
        ..Profile::default()
    });
    let _ = app.update(Message::SelectSettingsTab(
        crate::app::SettingsTab::Deployment,
    ));
    let id = app.windows.deployment.unwrap();
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        settings_settings().size,
        app.view_window(id),
    );
    assert!(ui.find("Shared server").is_ok());
    assert!(ui.find("second-project").is_ok());
    drop(ui);
    let _ = app.update(deployment_message(DeploymentEvent::ProfileProject(
        0,
        first.clone(),
    )));
    assert_eq!(app.workspace.spaces[1].deployments.len(), 1);
    let _ = app.update(deployment_message(DeploymentEvent::SaveProfile));
    assert!(app.workspace.spaces[1].deployments.is_empty());
    let saved = &app.workspace.spaces[0].deployments[0];
    assert_eq!(saved.id, "server");
    assert_eq!(saved.project, first);
    assert_eq!(saved.mappings[0].local, std::path::Path::new("public"));
    assert!(!saved.default);
}

#[test]
fn escape_in_secondary_window_closes_only_the_top_dialog() {
    use iced::keyboard::{self, key::Named};
    for nested in [false, true] {
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        let _ = app.open_deployment_settings(true);
        let id = app.windows.connections.unwrap();
        app.modules.deployment.key_dialog = nested;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (1120., 760.),
            app.view_window(id),
        );
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            modified_key: keyboard::Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::NONE,
            repeat: false,
            text: None,
        })]);
        let events: Vec<_> = ui.into_messages().collect();
        assert_eq!(events.len(), 1);
        if nested {
            assert!(matches!(
                events[0],
                Message::Module(crate::app::modules::Event::Deployment(
                    crate::modules::deployment::Event::CloseDialog
                ))
            ));
            for event in events {
                let _ = app.update(event);
            }
            assert!(!app.modules.deployment.key_dialog);
            // The captured keyboard subscription must not close the parent after dismissal.
            let _ = app.update_shortcuts(crate::app::shortcuts::Event::Key(
                id,
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(Named::Escape),
                    modified_key: keyboard::Key::Named(Named::Escape),
                    physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::NONE,
                    repeat: false,
                    text: None,
                },
                iced::event::Status::Captured,
            ));
            assert_eq!(app.windows.connections, Some(id));
        } else {
            assert!(
                matches!(&events[0], Message::WindowShortcut(window, message) if *window == id && matches!(**message, Message::DismissDialog))
            );
        }
    }
}

#[test]
fn terminal_settings_show_custom_fields_in_every_language() {
    use crate::domain::workspace::TerminalProfile;
    use iced::widget::Id;

    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let _ = app.open_settings();
        app.settings_tab = super::super::SettingsTab::Terminal;
        let window = app.windows.settings.unwrap();
        let size = settings_settings().min_size.unwrap();
        for profile in [
            TerminalProfile::System,
            TerminalProfile::Fast,
            TerminalProfile::Custom,
        ] {
            app.workspace.preferences.terminal_shell.profile = profile;
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                size,
                app.view_window(window),
            );
            for id in [
                "settings-terminal-executable",
                "settings-terminal-arguments",
            ] {
                let field = ui.find(Id::new(id));
                if profile == TerminalProfile::Custom {
                    let bounds = field.unwrap().visible_bounds().unwrap();
                    assert!(bounds.x >= 0. && bounds.x + bounds.width <= size.width);
                } else {
                    assert!(field.is_err());
                }
            }
            assert!(ui.find(Id::new("settings-terminal-profile")).is_ok());
        }
    }
}
