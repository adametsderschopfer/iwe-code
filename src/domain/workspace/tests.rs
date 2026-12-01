use super::*;

#[test]
fn file_panel_width_restores_and_normalizes_legacy_preferences() {
    let mut legacy: Workspace = serde_json::from_str(r#"{"spaces":[],"preferences":{}}"#).unwrap();
    legacy.normalize();
    assert_eq!(
        legacy.preferences.file_panel_width,
        Preferences::DEFAULT_FILE_PANEL_WIDTH
    );
    for (stored, expected) in [
        (400., 400.),
        (-1., Preferences::MIN_FILE_PANEL_WIDTH),
        (5000., Preferences::MAX_FILE_PANEL_WIDTH),
        (f32::NAN, Preferences::DEFAULT_FILE_PANEL_WIDTH),
        (f32::INFINITY, Preferences::DEFAULT_FILE_PANEL_WIDTH),
    ] {
        legacy.preferences.file_panel_width = stored;
        legacy.normalize();
        assert_eq!(legacy.preferences.file_panel_width, expected);
        let restored: Workspace =
            serde_json::from_value(serde_json::to_value(&legacy).unwrap()).unwrap();
        assert_eq!(restored.preferences.file_panel_width, expected);
    }
}

#[test]
fn project_reordering_preserves_metadata_and_every_active_selection() {
    for selected in 0..4 {
        for (from, to) in [(0, 3), (3, 0), (1, 2), (2, 1)] {
            let mut workspace = Workspace::default();
            workspace.create_space(
                "Team".to_owned(),
                ["api", "web", "docs", "tools"].map(PathBuf::from).to_vec(),
            );
            workspace.spaces[0].projects[1].name = "Website".to_owned();
            workspace.select_project(0, selected);
            let directory = workspace.directory().cloned();
            let moved = workspace.spaces[0].projects[from].directory.clone();
            assert!(workspace.move_project(0, from, to));
            assert_eq!(workspace.spaces[0].projects[to].directory, moved);
            assert_eq!(workspace.directory(), directory.as_ref());
            assert_eq!(
                workspace.spaces[0]
                    .projects
                    .iter()
                    .find(|project| project.directory == PathBuf::from("web"))
                    .unwrap()
                    .name,
                "Website"
            );
            let mut restored: Workspace =
                serde_json::from_value(serde_json::to_value(&workspace).unwrap()).unwrap();
            restored.normalize();
            assert_eq!(restored.directory(), directory.as_ref());
            assert_eq!(restored.spaces[0].projects[to].directory, moved);
        }
    }
}

#[test]
fn invalid_moves_and_reordering_another_space_preserve_selection() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "Team".to_owned(),
        ["api", "web"].map(PathBuf::from).to_vec(),
    );
    workspace.create_space("Other".to_owned(), vec![PathBuf::from("notes")]);
    let before = serde_json::to_value(&workspace).unwrap();
    for (space, from, to) in [(99, 0, 1), (0, 2, 0), (0, 0, 2), (0, 0, 0)] {
        assert!(!workspace.move_project(space, from, to));
        assert_eq!(serde_json::to_value(&workspace).unwrap(), before);
    }
    assert!(workspace.move_project(0, 0, 1));
    assert_eq!(workspace.selected_space, Some(1));
    assert_eq!(workspace.selected_project, Some(0));
    assert_eq!(workspace.directory(), Some(&PathBuf::from("notes")));
}

#[test]
fn editing_spaces_keeps_selection_valid_when_projects_are_removed() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "First".to_owned(),
        vec![PathBuf::from("a"), PathBuf::from("b")],
    );
    workspace.create_space("Other".to_owned(), vec![PathBuf::from("c")]);
    workspace.select_project(0, 1);
    assert!(workspace.update_space(
        0,
        "Renamed".to_owned(),
        vec![PathBuf::from("a"), PathBuf::from("a")]
    ));
    assert_eq!(workspace.spaces[0].projects.len(), 1);
    assert_eq!(workspace.directory(), Some(&PathBuf::from("a")));
    assert!(workspace.update_space(0, "Empty".to_owned(), Vec::new()));
    assert_eq!(workspace.directory(), Some(&PathBuf::from("c")));
    assert!(workspace.spaces[0].projects.is_empty());
    assert!(workspace.update_space(1, "Other".to_owned(), Vec::new()));
    assert!(workspace.directory().is_none());
}

#[test]
fn spaces_are_named_containers_and_projects_are_directories() {
    let mut workspace = Workspace::default();
    assert_eq!(workspace.create_space("  ".to_owned(), Vec::new()), None);
    assert_eq!(
        workspace.create_space(" Work ".to_owned(), Vec::new()),
        Some(0)
    );
    assert_eq!(workspace.spaces[0].name, "Work");
    assert!(workspace.spaces[0].projects.is_empty());
    assert!(workspace.directory().is_none());
    assert!(!workspace.select_project(0, 0));
    assert!(workspace.add_project(0, PathBuf::from("/first")));
    assert!(workspace.add_project(0, PathBuf::from("/second")));
    assert!(workspace.add_project(0, PathBuf::from("/first")));
    assert_eq!(workspace.spaces[0].projects.len(), 2);
    assert_eq!(workspace.directory(), Some(&PathBuf::from("/first")));
    assert!(workspace.select_directory(&PathBuf::from("/second")));
    assert_eq!(workspace.selected_project, Some(1));
    assert!(!workspace.add_project(99, PathBuf::from("/missing")));
    assert_eq!(workspace.spaces.len(), 1);
    assert_eq!(workspace.spaces[0].projects[1].name, "second");
    workspace.create_space("Personal".to_owned(), vec![PathBuf::from("/second")]);
    assert!(workspace.select_directory(&PathBuf::from("/second")));
    assert_eq!(workspace.selected_space, Some(1));
}

#[test]
fn empty_spaces_survive_roundtrip_and_keep_the_current_project() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "Work".to_owned(),
        vec![PathBuf::from("code"), PathBuf::from("code")],
    );
    workspace.create_space("Personal".to_owned(), Vec::new());
    let serialized = serde_json::to_value(&workspace).unwrap();
    assert!(serialized.get("spaces").is_some());
    assert!(serialized.get("projects").is_none());
    let mut restored: Workspace = serde_json::from_value(serialized).unwrap();
    restored.normalize();
    assert_eq!(restored.spaces.len(), 2);
    assert_eq!(restored.spaces[0].projects.len(), 1);
    assert!(restored.spaces[1].projects.is_empty());
    assert_eq!(restored.directory(), Some(&PathBuf::from("code")));
}

#[test]
fn legacy_groups_keep_names_directories_and_selection() {
    let mut workspace: Workspace = serde_json::from_str(r#"{"projects":[{"name":"empty","directories":[]},{"name":"Team","directories":["frontend","backend"]}],"selected_project":1,"selected_directory":1,"preferences":{"language":"es","code_size":18}}"#).unwrap();
    workspace.normalize();
    assert_eq!(workspace.spaces.len(), 2);
    assert_eq!(workspace.spaces[1].name, "Team");
    assert_eq!(
        workspace.spaces[1].projects[0].directory,
        PathBuf::from("frontend")
    );
    assert_eq!(workspace.spaces[1].projects[1].name, "backend");
    assert_eq!(workspace.directory(), Some(&PathBuf::from("backend")));
    assert_eq!(workspace.preferences.language.as_deref(), Some("es"));
    assert_eq!(workspace.preferences.code_size, 18);
}

#[test]
fn restored_state_recovers_invalid_selections_and_old_preferences() {
    let mut workspace: Workspace = serde_json::from_str(r#"{"projects":[{"name":"empty","directories":[]},{"name":"project","directories":["src"]}],"selected_project":99,"selected_directory":7,"preferences":{"code_size":100}}"#).unwrap();
    workspace.normalize();
    assert_eq!(workspace.spaces.len(), 2);
    assert_eq!(workspace.directory(), Some(&PathBuf::from("src")));
    assert_eq!(workspace.preferences.code_size, 32);
    assert!(!workspace.preferences.show_git);
    assert!(!workspace.preferences.show_pipelines);
}

#[test]
fn legacy_panel_preferences_keep_only_one_panel_open() {
    let mut workspace: Workspace = serde_json::from_str(
        r#"{"spaces":[],"preferences":{"show_git":true,"show_pipelines":true}}"#,
    )
    .unwrap();
    workspace.normalize();
    assert!(workspace.preferences.show_git);
    assert!(!workspace.preferences.show_pipelines);
    workspace.preferences.show_git = false;
    workspace.preferences.show_pipelines = true;
    workspace.normalize();
    assert!(workspace.preferences.show_pipelines);
}

#[test]
fn removing_spaces_preserves_other_selections_and_selects_a_remaining_project() {
    let mut workspace = Workspace::default();
    workspace.create_space("First".into(), vec![PathBuf::from("first")]);
    workspace.create_space("Second".into(), vec![PathBuf::from("second")]);
    workspace.create_space("Third".into(), vec![PathBuf::from("third")]);
    assert!(workspace.remove_space(0));
    assert_eq!(workspace.selected_space, Some(1));
    assert_eq!(workspace.directory(), Some(&PathBuf::from("third")));
    assert!(workspace.remove_space(1));
    assert_eq!(workspace.directory(), Some(&PathBuf::from("second")));
    assert!(workspace.remove_space(0));
    assert!(workspace.spaces.is_empty());
    assert_eq!(workspace.selected_space, None);
    assert_eq!(workspace.selected_project, None);
    assert!(!workspace.remove_space(0));
}

#[test]
fn moving_spaces_in_both_directions_keeps_each_selected_project_and_metadata() {
    for selected in 0..3 {
        for from in 0..3 {
            for to in 0..3 {
                let mut workspace = Workspace::default();
                for index in 0..3 {
                    workspace.create_space(
                        format!("Space {index}"),
                        vec![PathBuf::from(format!("project-{index}"))],
                    );
                }
                workspace.spaces[selected].projects[0].pinned = true;
                workspace.select_project(selected, 0);
                let directory = workspace.directory().cloned();
                assert_eq!(workspace.move_space(from, to), from != to);
                assert_eq!(workspace.directory(), directory.as_ref());
                assert!(workspace.project().unwrap().pinned);
                assert_eq!(workspace.spaces.len(), 3);
            }
        }
    }
}

#[test]
fn project_for_path_prefers_the_most_specific_project() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "Work".to_owned(),
        ["/repo", "/repo/crates/app"].map(PathBuf::from).to_vec(),
    );
    workspace.create_space("Home".to_owned(), ["/notes"].map(PathBuf::from).to_vec());
    assert_eq!(
        workspace.project_for_path(Path::new("/repo/crates/app/src/main.rs")),
        Some((0, 1))
    );
    assert_eq!(
        workspace.project_for_path(Path::new("/repo/src/main.rs")),
        Some((0, 0))
    );
    assert_eq!(
        workspace.project_for_path(Path::new("/notes/todo.md")),
        Some((1, 0))
    );
}

#[test]
fn project_for_path_requires_a_directory_prefix() {
    let mut workspace = Workspace::default();
    workspace.create_space("Work".to_owned(), vec![PathBuf::from("/repo")]);
    assert_eq!(
        workspace.project_for_path(Path::new("/repository/file")),
        None
    );
    assert_eq!(workspace.project_for_path(Path::new("/other/file")), None);
    assert_eq!(workspace.project_for_path(Path::new("/repo")), Some((0, 0)));
}

#[test]
fn project_for_path_handles_empty_workspaces() {
    assert_eq!(
        Workspace::default().project_for_path(Path::new("/repo/file")),
        None
    );
}

#[test]
fn removing_projects_removes_every_occurrence_and_selects_a_remaining_project() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "Work".to_owned(),
        vec![PathBuf::from("/repo"), PathBuf::from("/web")],
    );
    workspace.create_space("Home".to_owned(), vec![PathBuf::from("/repo")]);
    workspace.select_project(1, 0);
    let removed = workspace.remove_projects(&PathBuf::from("/repo"));
    assert_eq!(removed.len(), 2);
    assert!(
        removed
            .iter()
            .all(|project| project.directory == PathBuf::from("/repo"))
    );
    assert_eq!(workspace.spaces[0].projects.len(), 1);
    assert!(workspace.spaces[1].projects.is_empty());
    assert_eq!(workspace.directory(), Some(&PathBuf::from("/web")));
    assert!(
        workspace
            .remove_projects(&PathBuf::from("/missing"))
            .is_empty()
    );
    assert_eq!(workspace.spaces.len(), 2);
    assert_eq!(workspace.directory(), Some(&PathBuf::from("/web")));
}

#[test]
fn removing_the_selected_project_selects_the_next_remaining_project() {
    let mut workspace = Workspace::default();
    workspace.create_space(
        "Work".to_owned(),
        vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")],
    );
    workspace.select_project(0, 1);
    let removed = workspace.remove_projects(&PathBuf::from("b"));
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].name, "b");
    assert_eq!(workspace.spaces[0].projects.len(), 2);
    assert_eq!(workspace.directory(), Some(&PathBuf::from("a")));
}

#[test]
fn transferring_a_project_preserves_selection_and_pin() {
    let mut workspace = Workspace::default();
    let first = PathBuf::from("/first");
    let second = PathBuf::from("/second");
    workspace.create_space("Source".into(), vec![first.clone(), second.clone()]);
    workspace.create_space("Target".into(), vec![second.clone()]);
    assert!(workspace.select_project(0, 0));
    workspace.spaces[0].projects[0].pinned = true;

    assert!(!workspace.move_or_remove_projects(
        &ProjectSelection::single(0, second.clone()),
        Some(1),
        None
    ));
    assert!(workspace.move_or_remove_projects(
        &ProjectSelection::single(0, first.clone()),
        Some(1),
        None
    ));
    assert_eq!(workspace.directory(), Some(&first));
    assert_eq!(workspace.selected_space, Some(1));
    assert!(workspace.spaces[1].projects[1].pinned);
    assert_eq!(workspace.spaces[0].projects[0].directory, second);
}

#[test]
fn typography_preferences_restore_defaults_and_clamp_independently() {
    let mut workspace: Workspace = serde_json::from_str(r#"{"preferences":{"code_size":18,"terminal_size":99,"code_line_height":5,"terminal_line_height":500,"window_zoom":400,"code_font":"JetBrainsMono"}}"#).unwrap();
    workspace.normalize();
    assert_eq!(workspace.preferences.code_size, 18);
    assert_eq!(workspace.preferences.terminal_size, 32);
    assert_eq!(workspace.preferences.code_line_height, 110);
    assert_eq!(workspace.preferences.terminal_line_height, 220);
    assert_eq!(workspace.preferences.window_zoom, 200);
    assert_eq!(workspace.preferences.code_font, CodeFont::JetBrainsMono);
    assert_eq!(workspace.preferences.terminal_font, CodeFont::System);
    let restored: Workspace =
        serde_json::from_str(&serde_json::to_string(&workspace).unwrap()).unwrap();
    assert_eq!(restored.preferences.window_zoom, 200);
    assert_eq!(restored.preferences.code_font, CodeFont::JetBrainsMono);
}

#[test]
fn batch_project_moves_validate_every_entry_and_keep_source_order() {
    let mut workspace = Workspace::default();
    workspace.create_space("First".into(), ["c", "a", "b"].map(PathBuf::from).to_vec());
    workspace.create_space("Second".into(), ["d", "copy"].map(PathBuf::from).to_vec());
    workspace.create_space("Conflict".into(), vec![PathBuf::from("a")]);
    workspace.create_space("Target".into(), vec![PathBuf::from("existing")]);
    workspace.select_project(0, 1);
    workspace.spaces[0].projects[0].pinned = true;
    let mut selected = ProjectSelection::single(0, "a".into());
    selected.toggle(0, "c".into());
    selected.toggle(1, "d".into());
    selected.toggle(3, "existing".into());
    let before = serde_json::to_value(&workspace).unwrap();
    assert!(!workspace.move_or_remove_projects(&selected, Some(2), None));
    let mut stale = selected.clone();
    stale.toggle(0, "missing".into());
    assert!(!workspace.move_or_remove_projects(&stale, Some(3), None));
    assert!(!workspace.move_or_remove_projects(&stale, None, None));
    let mut duplicate = selected.clone();
    duplicate.toggle(2, "a".into());
    assert!(duplicate.destinations(&workspace).is_empty());
    assert_eq!(serde_json::to_value(&workspace).unwrap(), before);

    assert!(workspace.move_or_remove_projects(&selected, Some(3), None));
    assert_eq!(
        workspace.spaces[3]
            .projects
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["existing", "c", "a", "d"]
    );
    assert!(workspace.spaces[3].projects[1].pinned);
    assert_eq!(
        (workspace.selected_space, workspace.selected_project),
        (Some(3), Some(2))
    );
    assert_eq!(workspace.spaces[0].projects[0].name, "b");
    assert_eq!(workspace.spaces[1].projects[0].name, "copy");
    assert_eq!(workspace.spaces[2].projects[0].name, "a");
}

#[test]
fn terminal_preferences_load_older_and_unknown_profiles() {
    for raw in [r#"{}"#, r#"{"terminal_shell":{"profile":"future"}}"#] {
        let preferences: Preferences = serde_json::from_str(raw).unwrap();
        assert_eq!(preferences.terminal_shell.profile, TerminalProfile::System);
    }
    let shell = TerminalShell {
        profile: TerminalProfile::Custom,
        executable: "my shell".into(),
        arguments: r#"--config 'a directory/config' ''"#.into(),
    };
    let preferences = Preferences {
        terminal_shell: shell.clone(),
        ..Default::default()
    };
    let restored: Preferences =
        serde_json::from_value(serde_json::to_value(preferences).unwrap()).unwrap();
    assert_eq!(restored.terminal_shell, shell);
    assert_eq!(
        shell.custom_arguments().unwrap(),
        ["--config", "a directory/config", ""]
    );
    assert!(
        TerminalShell {
            arguments: "'unfinished".into(),
            ..shell
        }
        .custom_arguments()
        .is_none()
    );
}
#[test]
fn existing_server_paths_survive_project_interpreter_selection() {
    let mut preferences: Preferences = serde_json::from_value(serde_json::json!({
        "language_servers": {"python":"custom/server"}
    }))
    .unwrap();
    assert!(preferences.python_interpreters.is_empty());
    preferences
        .python_interpreters
        .insert("project".into(), "project/.venv/python".into());
    let restored: Preferences =
        serde_json::from_value(serde_json::to_value(&preferences).unwrap()).unwrap();
    assert_eq!(restored.language_servers["python"], "custom/server");
    assert_eq!(
        restored.python_interpreters,
        preferences.python_interpreters
    );
}
