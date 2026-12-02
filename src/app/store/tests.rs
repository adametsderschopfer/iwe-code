use super::*;
use crate::i18n::{I18n, Language};
use std::rc::Rc;

fn catalog() -> Catalog {
    let make = |kind: &str, id: &str, ext: &str| {
        serde_json::json!({
            "id":id,"kind":kind,"name":{"en":format!("{id} sample")},"description":{"en":"Package"},
            "author":"Editor","version":"1.0.0","source":"https://github.com/org/store",
            "license":"MIT","minAppVersion":"1.0.0","platforms":["all"],"dependencies":{},
            "url":format!("https://github.com/org/store/releases/download/v1/{id}.{ext}"),"sha256":"0".repeat(64)
        })
    };
    Catalog::parse(&serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":[make("theme","tide","json"),make("language","vue","iwe-language")]})).unwrap()).unwrap()
}

#[test]
fn browsing_filters_packages_in_three_languages() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.store.catalog = Some(catalog());
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_ok());
        ui.click(app.i18n.text(Key::StoreLanguages)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("vue sample").is_ok() && ui.find("tide sample").is_err());
        drop(ui);
        let _ = app.update(Message::Store(Event::Query("unknown".into())));
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("vue sample").is_err());
    }
}

#[test]
fn removing_a_store_theme_clears_only_its_selection() {
    let tide = catalog().packages.remove(0);
    for selected in ["tide", "local-theme"] {
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace.preferences.theme = Some(selected.to_owned());
        app.store.registry = serde_json::from_value(serde_json::json!({
            "packages":{"tide":{"package":tide,"enabled":true}}
        }))
        .unwrap();
        let _ = app.update_store(Event::Changed(Box::new(Ok(InstalledChange {
            registry: Registry::default(),
            kind: Kind::Theme,
            activate: None,
        }))));
        assert_eq!(
            app.workspace.preferences.theme.as_deref(),
            (selected == "local-theme").then_some(selected)
        );
    }
}

#[test]
fn narrow_store_filters_and_reviews_installed_packages_in_each_language() {
    use iced::widget::Id;
    fn render(app: &App) -> iced_test::Simulator<'_, Message, crate::ui::theme::Theme> {
        iced_test::Simulator::with_size(
            Default::default(),
            (320., 490.),
            crate::ui::store::view(app),
        )
    }
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let catalog = catalog();
        app.store.registry = serde_json::from_value(serde_json::json!({
            "packages":{"tide":{"package":catalog.packages[0],"enabled":true}}
        }))
        .unwrap();
        app.store.catalog = Some(catalog);
        let mut ui = render(&app);
        ui.click(Id::new("store-installed-filter")).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_err());
        ui.click(Id::new("store-details-tide")).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find(app.i18n.text(Key::StoreDisable)).is_ok());
        ui.click(app.i18n.text(Key::StoreRemove)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        assert!(app.store.registry.packages.contains_key("tide"));
        let mut ui = render(&app);
        ui.click(app.i18n.text(Key::Cancel)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        assert!(!app.store.confirm_remove);
        assert!(app.store.registry.packages.contains_key("tide"));
        let _ = app.update_store(Event::Query("unknown".into()));
        let mut ui = render(&app);
        assert!(ui.find(app.i18n.text(Key::StoreNoMatches)).is_ok());
        ui.click(app.i18n.text(Key::StoreResetFilters)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find("vue sample").is_ok());
    }
}

#[test]
fn verified_downloads_are_reviewed_together_before_installation() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let file = Download {
            path: std::sync::Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
            manifest: None,
        };
        let _ = app.update_store(Event::Downloaded(Box::new(Ok(catalog()
            .packages
            .into_iter()
            .map(|p| (p, file.clone()))
            .collect()))));
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (320., 320.),
            crate::ui::store::review(&app, crate::ui::store::view(&app)),
        );
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_ok());
        assert!(ui.find(app.i18n.text(Key::StoreReview)).is_ok());
        assert!(ui.find(app.i18n.text(Key::StoreInstall)).is_ok());
        ui.click(app.i18n.text(Key::Cancel)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.store.pending.is_empty());
        assert!(app.store.registry.packages.is_empty());
    }
}
