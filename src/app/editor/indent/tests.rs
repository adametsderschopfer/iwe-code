use crate::{
    app::{App, Message, editor::Event},
    i18n::{I18n, Language},
    infrastructure::language_server::routing,
};
use iced::{
    Task,
    futures::StreamExt,
    keyboard::key::Named,
    widget::{Id, text_editor},
};
use iced_test::runtime::{Action, task};
use std::{fs, path::PathBuf, rc::Rc};

async fn finish(app: &mut App, first: Task<Message>) {
    let mut tasks = vec![first];
    while let Some(task) = tasks.pop() {
        let Some(mut stream) = task::into_stream(task) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(message) = action
                && matches!(
                    message,
                    Message::FileLoaded(..)
                        | Message::FilePrepared(..)
                        | Message::EditorFileRead(..)
                        | Message::Editor(
                            Event::Autosave(..) | Event::Saved(..) | Event::SessionResult(..)
                        )
                )
            {
                tasks.push(app.update(message));
            }
        }
    }
}

fn press(app: &App, key: Named) -> Message {
    let tab = app.preview().id;
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(Id::from(format!("text-editor-{tab}"))).unwrap();
    ui.tap_key(key);
    ui.into_messages().find(|message| {
        matches!(message, Message::Editor(Event::Action(id, text_editor::Action::Edit(_))) if *id == tab)
    }).expect("editor produced a text edit")
}

#[tokio::test]
#[ignore = "requires IWE_LANGUAGE_PACK_SOURCES and vscode-css-language-server"]
async fn css_tab_enter_and_autosave_work_with_the_pack_disabled_before_requesting_format() {
    let project = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(project.path()).unwrap();
    let path = root.join("theme.css");
    let original = ".outer{\r\n.inner{}\r\n}\r\n.other{color:red;}\r\n";
    fs::write(&path, original).unwrap();
    fs::write(
        root.join(".editorconfig"),
        "root = true\n[*.css]\nindent_style = tab\nindent_size = tab\ntab_width = 4\n",
    )
    .unwrap();
    let source = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/css/language.json");
    let mut profiles = routing::load(vec![(source, PathBuf::new(), false)]).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Styles".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.apply_language_packs(0, root.clone(), Ok(profiles.clone()));
    assert!(!app.handles_language_file(&path));
    let open = app.open_file(path.clone());
    finish(&mut app, open).await;
    let place = |app: &mut App, column| {
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .content
            .move_to(text_editor::Cursor {
                position: text_editor::Position { line: 1, column },
                selection: None,
            });
    };
    place(&mut app, 0);
    let tab = press(&app, Named::Tab);
    let _ = app.update(tab);
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        original.replace(".inner", "\t.inner")
    );
    place(&mut app, "\t.inner{".len());
    let enter = press(&app, Named::Enter);
    let pending = app.update(enter);
    let expected = ".outer{\r\n\t.inner{\r\n\t\t\r\n\t}\r\n}\r\n.other{color:red;}\r\n";
    let editor = app.editor_buffer().unwrap();
    assert_eq!(editor.document.text.as_str(), expected);
    assert_eq!(
        editor.content.cursor().position,
        text_editor::Position { line: 2, column: 2 }
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    finish(&mut app, pending).await;
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert!(!app.editor_buffer().unwrap().document.dirty());

    profiles[0].enabled = true;
    let _ = app.apply_language_packs(0, root, Ok(profiles));
    assert!(app.handles_language_file(&path));
    let format = app.update_editor(Event::Format);
    finish(&mut app, format).await;
    let formatted = app.editor_buffer().unwrap().document.text.as_str();
    assert!(formatted.contains(".other {"), "{formatted:?}");
    assert!(formatted.contains("color: red;"), "{formatted:?}");
}
