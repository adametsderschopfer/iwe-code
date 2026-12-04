//! Activate installed language profiles when the project or installation changes.

use super::Event;
use crate::{
    app::{App, Message},
    i18n::Key,
    infrastructure::{
        language_server::{
            routing::{self, Installed},
            service::Service,
        },
        store,
    },
};
use iced::Task;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

impl App {
    pub(crate) fn package_build_option(
        &self,
        id: &str,
    ) -> Option<crate::domain::language::build_options::BuildOption> {
        self.editor
            .packs
            .iter()
            .find(|p| p.enabled && p.profile.id == id)
            .and_then(|p| {
                p.profile
                    .routes
                    .iter()
                    .find_map(|route| route.build_option())
            })
    }

    pub(in crate::app) fn apply_project_build_option(
        &mut self,
        option: crate::domain::language::build_options::BuildOption,
    ) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let key = (root.clone(), option);
        let Some(value) = self.language_server_settings.build_inputs.get(&key) else {
            return Task::none();
        };
        let Some(names) = option.parse(value) else {
            return Task::none();
        };
        self.language_server_settings.build_inputs.remove(&key);
        let previous = self
            .workspace
            .preferences
            .build_selections
            .get(&root)
            .and_then(|s| s.get(&option))
            .map(Vec::as_slice)
            .unwrap_or_default();
        if previous == names {
            return Task::none();
        }
        self.editor.test = None;
        let saved = self
            .workspace
            .preferences
            .build_selections
            .entry(root.clone())
            .or_default();
        if names.is_empty() {
            saved.remove(&option);
        } else {
            saved.insert(option, names);
        }
        if saved.is_empty() {
            self.workspace.preferences.build_selections.remove(&root);
        }
        if self.editor.packs_loading {
            return self.save();
        }
        let restart = self.apply_language_packs(
            self.editor.pack_request,
            root,
            Ok(self.editor.packs.as_ref().clone()),
        );
        Task::batch([self.save(), restart])
    }

    pub(in crate::app) fn refresh_language_packs(&mut self) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        self.editor.pack_request += 1;
        self.editor.packs_loading = true;
        self.editor.session_cancel.cancel();
        self.editor.session_revision += 1;
        self.editor.diagnostics_busy = false;
        let request = self.editor.pack_request;
        let path = root.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    store::language_packs(&path).and_then(routing::load)
                })
                .await
                .ok()
                .and_then(Result::ok)
                .ok_or(Key::EditorLanguageUnavailable)
            },
            move |result| Message::Editor(Event::PacksLoaded(request, root.clone(), result)),
        )
    }

    pub(in crate::app) fn reset_project_languages(&mut self) -> Task<Message> {
        self.editor.test = None;
        self.editor.debugger = None;
        self.editor.session_cancel.cancel();
        self.editor.session_revision += 1;
        let idle = Service::default();
        self.editor.session_cancel = idle.cancellation();
        self.editor.languages = Arc::new(tokio::sync::Mutex::new(idle));
        self.editor.diagnostics_busy = false;
        self.editor.packs = Default::default();
        self.editor.packs_loading = false;
        self.editor.recommendation_request += 1;
        self.editor.recommendation_tab = None;
        self.editor.recommended.clear();
        self.editor.invalidate_completion();
        self.editor.suggestions = None;
        self.editor.diagnostics = None;
        self.editor.definitions.clear();
        Task::batch([
            self.refresh_language_packs(),
            self.refresh_pack_recommendations(),
        ])
    }

    pub(super) fn apply_language_packs(
        &mut self,
        request: u64,
        root: PathBuf,
        result: Result<Vec<Installed>, Key>,
    ) -> Task<Message> {
        if self.editor.pack_request != request || self.workspace.directory() != Some(&root) {
            return Task::none();
        }
        self.editor.packs_loading = false;
        let packs = match result {
            Ok(packs) => Arc::new(packs),
            Err(key) => {
                self.notifications.error(key, None);
                return Task::none();
            }
        };
        let interpreter = self
            .workspace
            .preferences
            .python_interpreters
            .get(&root)
            .cloned();
        self.editor.session_cancel.cancel();
        self.editor.session_revision += 1;
        let mut configured = Arc::clone(&packs);
        if let Some(selections) = self.workspace.preferences.build_selections.get(&root) {
            for route in Arc::make_mut(&mut configured)
                .iter_mut()
                .flat_map(|p| &mut p.profile.routes)
            {
                if let Some(option) = route.build_option()
                    && let Some(names) = selections.get(&option)
                {
                    option.configure(&mut route.server, names);
                }
            }
        }
        let service = Service::with_packs(configured, interpreter);
        self.editor.session_cancel = service.cancellation();
        self.editor.languages = Arc::new(tokio::sync::Mutex::new(service));
        self.editor.diagnostics_busy = false;
        if self.editor.test.as_ref().is_some_and(|test| {
            crate::infrastructure::language_server::run_tests::runner(&packs, &test.file, None)
                .is_none()
        }) {
            self.editor.test = None;
        }
        self.editor.packs = packs;
        if let Some(s) = &self.editor.debugger
            && self.debug_adapter(&s.file).is_none()
        {
            self.editor.debugger = None;
        }
        self.editor.invalidate_completion();
        self.editor.suggestions = None;
        self.editor.definitions.clear();
        self.editor.diagnostics = None;
        Task::batch([
            self.refresh_diagnostics(),
            self.refresh_pack_recommendations(),
        ])
    }

    fn recommendation_file(&self) -> Option<(&Path, &Path, &Arc<String>)> {
        let preview = self.preview();
        let (root, path) = preview.working_paths()?;
        let buffer = self.editor_buffer()?;
        if preview.working_comparison()
            || preview.pending_comparison.is_some()
            || preview.error.is_some()
            || !matches!(&buffer.target, super::Target::Local(target) if target == path)
        {
            return None;
        }
        Some((root, path, &buffer.document.text))
    }

    pub(in crate::app) fn sync_file_recommendations(
        &mut self,
        task: Task<Message>,
    ) -> Task<Message> {
        let tab = self
            .recommendation_file()
            .map(|_| (self.generation, self.preview().id));
        if tab == self.editor.recommendation_tab {
            return task;
        }
        Task::batch([task, self.refresh_pack_recommendations()])
    }

    pub(in crate::app) fn refresh_pack_recommendations(&mut self) -> Task<Message> {
        self.editor.recommended.clear();
        self.editor.recommendation_request += 1;
        let request = self.editor.recommendation_request;
        self.editor.recommendation_tab = self
            .recommendation_file()
            .map(|_| (self.generation, self.preview().id));
        let Some((root, path, text)) = self.recommendation_file() else {
            return Task::none();
        };
        let Some(catalog) = self.store.catalog.as_ref() else {
            return Task::none();
        };
        let selectors: Vec<_> = catalog
            .packages
            .iter()
            .filter(|p| {
                p.kind == crate::domain::store::Kind::Language
                    && p.compatible()
                    && !self.store.registry.packages.contains_key(&p.id)
            })
            .filter_map(|p| Some((p.id.clone(), p.detect.clone()?)))
            .collect();
        if selectors.is_empty() {
            return Task::none();
        }
        let (root, path, text) = (root.to_owned(), path.to_owned(), Arc::clone(text));
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    routing::detection::recommendations(&root, &path, &text, selectors)
                })
                .await
                .unwrap_or_default()
            },
            move |ids| Message::Editor(Event::Recommended(request, ids)),
        )
    }

    pub(super) fn update_pack_recommendations(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Recommended(request, ids) if request == self.editor.recommendation_request => {
                self.editor.recommended = ids;
                Task::none()
            }
            Event::DismissLanguageRecommendation(id) => {
                if let Some(tab) = self.tabs.files.iter_mut().find(|tab| tab.id == id) {
                    tab.language_suggestions_dismissed = true;
                }
                Task::none()
            }
            Event::OpenSuggested(id) => self.open_language_store(Some(id)),
            Event::OpenLanguageStore => self.open_language_store(None),
            _ => Task::none(),
        }
    }

    fn open_language_store(&mut self, package: Option<String>) -> Task<Message> {
        self.store.installed_only = false;
        self.store.confirm_remove = false;
        self.store.query = package.clone().unwrap_or_default();
        self.store.expanded = package;
        self.store.category = Some(crate::domain::store::Kind::Language);
        Task::batch([
            self.open_settings(),
            self.update(Message::SelectSettingsTab(crate::app::SettingsTab::Store)),
        ])
    }

    pub(crate) fn language_status(&self) -> Option<(Key, Option<&str>)> {
        use crate::infrastructure::language_server::routing::SetupIssue;
        let report = self.editor.diagnostics.as_ref()?;
        if !report.failed || !report.matches(self) {
            return None;
        }
        Some(match report.issue.as_ref()? {
            SetupIssue::Program(name) => (Key::PackProgramMissing, Some(name.as_str())),
            SetupIssue::Dependency(name) => (Key::PackDependencyMissing, Some(name.as_str())),
            SetupIssue::Version(required) => (Key::PackServerVersion, Some(required.as_str())),
            SetupIssue::TypeScriptSdk => (Key::PackProjectDependencies, None),
            SetupIssue::Interpreter => (Key::PackInterpreterMissing, None),
            SetupIssue::Adapter => (Key::PackAdapterMissing, None),
        })
    }

    pub(crate) fn installed_language_servers(&self) -> impl Iterator<Item = (&str, &str)> {
        self.editor.packs.iter().filter_map(|pack| {
            let program = pack
                .profile
                .routes
                .iter()
                .find_map(|route| route.server.program.as_deref())?;
            if crate::domain::language::compatibility()
                .iter()
                .any(|item| item.program == Some(program) && item.id == pack.profile.id)
            {
                return None;
            }
            Some((pack.profile.id.as_str(), program))
        })
    }
    pub(in crate::app) fn handles_language_file(&self, path: &Path) -> bool {
        if self.editor.packs_loading {
            return false;
        }
        let language = crate::domain::language::Language::for_path(path);
        if self.pack_handles(path) {
            return true;
        }
        language.is_some_and(|l| {
            !self
                .editor
                .packs
                .iter()
                .filter(|pack| !pack.enabled)
                .any(|pack| {
                    pack.profile.routes.iter().any(|route| {
                        route.language(path).is_some()
                            && l.server_command().is_some_and(|(name, _)| {
                                route.server.program.as_deref() == Some(name)
                            })
                    })
                })
        })
    }
    pub(crate) fn pack_handles(&self, path: &Path) -> bool {
        self.editor
            .packs
            .iter()
            .filter(|pack| pack.enabled)
            .any(|pack| {
                pack.profile
                    .routes
                    .iter()
                    .any(|route| route.language(path).is_some())
            })
    }
}
