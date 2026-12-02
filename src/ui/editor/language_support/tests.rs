use super::*;
use crate::{
    domain::store::Catalog,
    i18n::{I18n, Language},
};
use ::iced::widget::Id;
use std::rc::Rc;

fn recommendations_app(language: Language) -> App {
    let mut app = App::new(Rc::new(I18n::new(language)));
    app.tabs.files[0].path = Some("project/main.go".into());
    let packages = [("go", "Go"), ("typescript", "TypeScript")].map(|(id, name)| {
        serde_json::json!({
            "id":id, "kind":"language", "name":{"en":name}, "description":{"en":"Language tools"},
            "author":"Example", "version":"1.0.0", "minAppVersion":"1.0.0", "platforms":["all"],
            "dependencies":{}, "source":"https://github.com/example/tools", "license":"MIT",
            "url":format!("https://github.com/example/tools/releases/download/v1/{id}.qiwe-language"),
            "sha256":"0".repeat(64)
        })
    });
    app.store.catalog = Some(
        Catalog::parse(
            &serde_json::to_vec(&serde_json::json!({"schemaVersion":1, "packages":packages}))
                .unwrap(),
        )
        .unwrap(),
    );
    app
}

#[test]
fn recommendations_open_the_selected_package_and_fit_in_small_editors() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        for width in [245., 700.] {
            let mut app = recommendations_app(language);
            app.editor.recommended = vec!["go".into(), "unlisted".into()];
            let mut ui =
                iced_test::Simulator::with_size(Default::default(), (width, 320.), view(&app));
            assert!(ui.find("Go").is_ok());
            if let Some(folder) = crate::infrastructure::paths::render_dir() {
                ui.snapshot(&app.theme())
                    .unwrap()
                    .matches_image(
                        std::path::PathBuf::from(folder)
                            .join(format!("language-suggestion-{}-{width}", language.code())),
                    )
                    .unwrap();
            }
            let button = ui.click(Id::new("editor-view-package")).unwrap().bounds();
            assert!(button.x >= 0. && button.x + button.width <= width);
            assert!(ui.into_messages().any(|message| {
                matches!(message, Message::Editor(Event::OpenSuggested(id)) if id == "go")
            }));
            app.editor.recommended.push("typescript".into());
            let mut ui =
                iced_test::Simulator::with_size(Default::default(), (width, 320.), view(&app));
            let selector = ui.click(Id::new("editor-choose-package")).unwrap().bounds();
            assert!(selector.x >= 0. && selector.x + selector.width <= width);
            let position =
                iced::Point::new(selector.center_x(), selector.y + selector.height + 12.);
            ui.point_at(position);
            ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                position,
            })]);
            ui.simulate(iced_test::simulator::click());
            assert!(ui.into_messages().any(|message| {
                matches!(message, Message::Editor(Event::OpenSuggested(id)) if id == "go")
            }));
        }
    }
}

#[test]
fn missing_catalog_entries_and_nonactionable_statuses_leave_the_editor_clear() {
    let mut app = recommendations_app(Language::English);
    let installed = app.store.catalog.as_ref().unwrap().packages[0].clone();
    app.store.registry = serde_json::from_value(serde_json::json!({
        "packages": {"go": {"package": installed, "enabled": true}}
    }))
    .unwrap();
    app.editor.recommended = vec!["absent".into(), "go".into()];
    let mut ui = iced_test::Simulator::with_size(Default::default(), (300., 200.), view(&app));
    assert!(ui.find(Id::new("editor-language-notices")).is_err());
    assert!(setup_action(&app, Key::EditorLanguageUnavailable, None).is_none());
}
