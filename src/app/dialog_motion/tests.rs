use super::*;
use crate::{
    app::{Navigation, spaces},
    domain::workspace::Preferences,
    i18n::{I18n, Key, Language},
};
use std::rc::Rc;

#[test]
fn leaving_a_dialog_waits_for_its_animation_when_enabled() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.window_id = Some(iced::window::Id::unique());
    app.space_draft = Some(spaces::Draft::default());
    let animate = app.animations_enabled();
    let _ = app.update(Message::Space(spaces::Message::Cancel));
    assert_eq!(app.space_draft.is_some(), animate);
    assert_eq!(app.motion_presentation().dialog_closing.is_some(), animate);
    let _ = app.update(Message::FinishDialogDismissal(app.dialog_motion.generation));
    assert!(app.space_draft.is_none());

    let _ = app.update(Message::SetInterfaceAnimations(false));
    app.space_draft = Some(spaces::Draft::default());
    let _ = app.update(Message::Space(spaces::Message::Cancel));
    assert!(app.space_draft.is_none());
    assert!(app.motion_presentation().dialog_closing.is_none());
}

#[test]
fn general_settings_show_the_animation_switch_and_save_its_value() {
    use iced::widget::Id;

    let old: Preferences = serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(old.interface_animations);
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.navigation = Navigation::Settings;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(
            ui.find(app.i18n.text(Key::InterfaceAnimations).as_str())
                .is_ok()
        );
        ui.click(Id::new("settings-interface-animations")).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, Message::SetInterfaceAnimations(false)))
        );
        for message in messages {
            let _ = app.update(message);
        }
        let restored: Preferences =
            serde_json::from_value(serde_json::to_value(&app.workspace.preferences).unwrap())
                .unwrap();
        assert!(!restored.interface_animations);
    }
}
