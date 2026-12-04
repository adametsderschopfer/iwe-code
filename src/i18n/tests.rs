use super::*;
use fluent_syntax::ast::Entry;
use std::collections::BTreeSet;

const LANGUAGES: [Language; 3] = [Language::English, Language::Russian, Language::Spanish];
#[test]
fn locale_selection_accepts_explicit_languages_and_defaults_to_english() {
    for (locale, expected) in [
        (Some("es-MX"), Language::Spanish),
        (Some(" RU_ru.UTF-8 "), Language::Russian),
        (Some("EN-us"), Language::English),
        (Some("auto"), Language::English),
        (Some("  "), Language::English),
        (Some("de-DE"), Language::English),
        (Some("C"), Language::English),
        (None, Language::English),
    ] {
        assert_eq!(Language::select(locale), expected);
    }
}

#[test]
fn all_catalogs_have_the_complete_key_set_and_resolve_without_errors() {
    // Installer-only messages are exported by installer-messages.py, without Rust Key variants.
    let expected: BTreeSet<_> = Key::ALL
        .iter()
        .map(|key| key.id().to_owned())
        .chain(
            [
                "installer-welcome-title",
                "installer-welcome-description",
                "installer-launch",
            ]
            .map(str::to_owned),
        )
        .collect();
    for language in LANGUAGES {
        let sources = language.sources();
        let mut keys = Vec::new();
        for source in sources {
            let resource = FluentResource::try_new(source.to_owned()).expect("Catalog must parse");
            keys.extend(resource.entries().filter_map(|entry| match entry {
                Entry::Message(message) => Some(message.id.name.to_owned()),
                _ => None,
            }));
        }
        assert_eq!(
            keys.len(),
            expected.len(),
            "Missing, duplicate, or extra keys: {language:?}"
        );
        assert_eq!(keys.into_iter().collect::<BTreeSet<_>>(), expected);
        let bundle = bundle_catalogs(language, &sources)
            .expect("Catalogs must have no duplicate identifiers");

        for &key in Key::ALL {
            let mut args = FluentArgs::new();
            match key {
                Key::WindowZoomPercentage => args.set("zoom", 110),
                Key::StoreCount | Key::LanguageServerCount | Key::EditorUsageLocations => {
                    args.set("count", 3)
                }
                Key::StoreRemovePrompt | Key::StoreWorkingPackage => args.set("name", "Vue"),
                Key::DependencyFeatures | Key::DependencyRequiredFeatures => {
                    args.set("features", "accent")
                }
                Key::DependencyCargoTarget => {
                    args.set("kind", "example");
                    args.set("name", "badge");
                    args.set("edition", "2021");
                }
                Key::StoreInstalledVersion
                | Key::DependencyInstalledVersion
                | Key::DependencyRequirement => args.set("version", "1.0.0"),
                Key::DockerProjectGraph => args.set("project", "demo-stack"),
                Key::DockerProgress => {
                    args.set("operation", "Docker");
                    args.set("seconds", 1);
                }
                Key::DockerServiceCount => {
                    args.set("running", 1);
                    args.set("total", 2);
                }
                Key::ExplainFile | Key::ExplainDirectory => args.set("path", "/tmp/project"),
                Key::ExplainCommit => args.set("commit", "abc123"),
                Key::ExplainBranch => args.set("branch", "main"),
                Key::ExplainProject | Key::FileTrashPrompt | Key::RecommendedPacks => {
                    args.set("name", "project")
                }
                Key::ExplainSpace => {
                    args.set("name", "Work");
                    args.set("projects", "project");
                }
                Key::ExplainPipeline => {
                    args.set("id", "12");
                    args.set("title", "build");
                    args.set("branch", "main");
                    args.set("commit", "abc123");
                    args.set("status", "failed");
                    args.set("url", "https://example.com");
                    args.set("jobs", "tests");
                }
                Key::ExplainJob => {
                    args.set("id", "42");
                    args.set("pipeline", "12");
                    args.set("name", "tests");
                    args.set("status", "failed");
                    args.set("url", "https://example.com");
                }
                Key::TerminalTab => {
                    args.set("number", 1);
                }
                Key::TerminalMatchCount => {
                    args.set("current", 1);
                    args.set("total", 3);
                }
                Key::PipelineStageTitle | Key::PipelineJobTitle => {
                    args.set("name", "build");
                }
                Key::GitNewBranchFrom => {
                    args.set("branch", "main");
                }
                Key::ConfirmInstallTitle => {
                    args.set("name", "Sample");
                }
                Key::UpdateAvailable | Key::UpdateWhatsNew => {
                    args.set("version", "0.1.11");
                }
                Key::FileCount
                | Key::BranchesSelected
                | Key::ProjectsSelected
                | Key::DeploymentQueued => {
                    args.set("count", 3);
                }
                Key::GitBulkResult => {
                    args.set("success", 2);
                    args.set("failed", 1);
                }
                Key::UnchangedLines => {
                    args.set("start", 1);
                    args.set("end", 42);
                }
                Key::GraphicsTrying => {
                    args.set("backend", "Metal");
                }
                Key::StartFailed | Key::GraphicsInitializationFailed | Key::ApplicationFailed => {
                    args.set("error", "E_TEST");
                }
                Key::CliProjectAdded | Key::CliProjectAlreadyPresent | Key::CliProjectRemoved => {
                    args.set("name", "repo");
                }
                Key::CliHumanSpace => {
                    args.set("name", "Work");
                }
                Key::CliHumanProject => {
                    args.set("name", "repo");
                    args.set("directory", "/tmp/repo");
                }
                Key::CliProjectsRemoved => {
                    args.set("count", 3);
                }
                Key::CliErrorDirectoryNotFound => {
                    args.set("path", "/tmp/missing");
                }
                Key::CliErrorProjectNotFound => {
                    args.set("target", "repo");
                }
                Key::CliErrorSpaceNotFound | Key::CliErrorAmbiguousName => {
                    args.set("name", "Work");
                }
                Key::CliErrorUnknownArgument | Key::CliErrorUnknownCommand => {
                    args.set("value", "--space");
                }
                Key::CliErrorMissingArgument => {
                    args.set("value", "--space");
                }
                Key::CliDeploymentHumanProfile => {
                    args.set("root", "/var/www");
                }
                Key::CliDeploymentHumanMapping => {
                    args.set("local", "web");
                    args.set("root", "/var/www");
                    args.set("remote", "assets");
                }
                Key::CliConnectionAdded
                | Key::CliConnectionUpdated
                | Key::CliConnectionRemoved
                | Key::CliKeyAdded
                | Key::CliKeyRemoved
                | Key::CliProfileAdded
                | Key::CliProfileUpdated
                | Key::CliProfileRemoved
                | Key::CliDeploymentConnected
                | Key::CliErrorConnectionNotFound
                | Key::CliErrorKeyNotFound
                | Key::CliErrorProfileNotFound
                | Key::CliErrorAmbiguousConnection
                | Key::CliErrorAmbiguousKeyName
                | Key::CliErrorAmbiguousProfile
                | Key::CliErrorConnectionInUse
                | Key::CliErrorKeyInUse => {
                    args.set("name", "server");
                }
                Key::CliDeploymentTransferred => {
                    args.set("count", 3);
                    args.set("bytes", 1024);
                }
                Key::CliDeploymentUnknownHost => {
                    args.set("fingerprint", "SHA256:abcd");
                }
                Key::CliErrorInvalidProtocol
                | Key::CliErrorInvalidPort
                | Key::CliErrorInvalidAuth
                | Key::CliErrorInvalidMapping
                | Key::CliErrorInvalidPath => {
                    args.set("value", "sftpx");
                }
                Key::CliErrorPathNotFound => {
                    args.set("path", "/tmp/missing");
                }
                _ => {}
            }
            let value = format(&bundle, key, &args)
                .unwrap_or_else(|| panic!("Translation must resolve without fallback: {key:?}"));
            assert!(!value.trim().is_empty());
            if key == Key::DockerProjectGraph {
                assert!(value.contains("demo-stack"));
            }
            if matches!(key, Key::GraphicsTrying) {
                assert!(value.contains("Metal"));
            }
            if matches!(
                key,
                Key::StartFailed | Key::GraphicsInitializationFailed | Key::ApplicationFailed
            ) {
                assert!(value.contains("E_TEST"));
            }
        }
    }
}

#[test]
fn missing_or_invalid_translations_fall_back_to_english() {
    for source in [
        "app-title = Título",
        "greeting = { $missing }",
        "greeting = {",
    ] {
        let i18n = I18n {
            language: Language::Spanish,
            selected: bundle(Language::Spanish, source),
            english: bundle(Language::English, Language::English.source()),
        };
        assert_eq!(i18n.text(Key::Greeting), "What are you working on?");
    }
}

#[test]
fn unavailable_catalogs_do_not_expose_internal_keys() {
    let i18n = I18n {
        language: Language::English,
        selected: None,
        english: None,
    };
    assert!(i18n.text(Key::Greeting).is_empty());
}

#[test]
fn missing_message_uses_nontechnical_text_in_the_selected_language() {
    for (language, expected) in [
        (Language::English, "This text is unavailable."),
        (Language::Russian, "Этот текст недоступен."),
        (Language::Spanish, "Este texto no está disponible."),
    ] {
        let source: String = language
            .source()
            .lines()
            .filter(|line| !line.starts_with("greeting ="))
            .map(|line| format!("{line}\n"))
            .collect();
        let i18n = I18n {
            language,
            selected: bundle(language, &source),
            english: None,
        };
        assert_eq!(i18n.text(Key::Greeting), expected);
    }
}

#[test]
fn separate_localizers_do_not_change_each_others_language() {
    let russian = I18n::new(Language::Russian);
    let spanish = I18n::new(Language::Spanish);
    assert_eq!(russian.text(Key::Greeting), "С чего начнём?");
    assert_eq!(spanish.text(Key::Greeting), "¿En qué vas a trabajar?");
    assert_eq!(russian.text(Key::Greeting), "С чего начнём?");
}

#[test]
fn module_messages_stay_in_module_catalogs_and_resolve_in_every_language() {
    let expected: BTreeSet<_> = Key::ALL
        .iter()
        .map(|key| key.id())
        .filter(|id| *id == "terminal" || id.starts_with("terminal-"))
        .map(str::to_owned)
        .collect();
    for language in LANGUAGES {
        let [shared, terminal, ..] = language.sources();
        let message_keys = |source: &str| {
            let resource = FluentResource::try_new(source.to_owned()).unwrap();
            resource
                .entries()
                .filter_map(|entry| match entry {
                    Entry::Message(message) => Some(message.id.name.to_owned()),
                    _ => None,
                })
                .collect::<BTreeSet<_>>()
        };
        let shared = message_keys(shared);
        let terminal = message_keys(terminal);
        assert!(!terminal.is_empty());
        assert!(
            terminal
                .iter()
                .all(|key| key == "terminal" || key.starts_with("terminal-"))
        );
        assert!(shared.is_disjoint(&terminal));
        assert_eq!(terminal, expected);
        let i18n = I18n::new(language);
        let mut args = FluentArgs::new();
        args.set("number", 7);
        assert!(i18n.format(Key::TerminalTab, &args).contains('7'));
        assert!(!i18n.text(Key::TerminalRenameTab).is_empty());
        assert!(!i18n.text(Key::TerminalHide).is_empty());
    }
}

#[test]
fn duplicate_or_invalid_module_catalogs_cannot_replace_shared_messages() {
    let shared = Language::English.source();
    assert!(bundle_catalogs(Language::English, &[shared, "app-title = Override"]).is_none());
    assert!(bundle_catalogs(Language::English, &[shared, "broken = {"]).is_none());
    let i18n = I18n {
        language: Language::Russian,
        selected: bundle(Language::Russian, Language::Russian.source()),
        english: bundle_catalogs(Language::English, &Language::English.sources()),
    };
    assert_eq!(i18n.text(Key::TerminalHide), "Hide terminal panel");
    assert_eq!(i18n.text(Key::Greeting), "С чего начнём?");
}
