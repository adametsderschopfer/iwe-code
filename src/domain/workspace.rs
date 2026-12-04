use super::repository::Provider;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub directory: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Project {
    pub name: String,
    pub directory: PathBuf,
    #[serde(default)]
    pub pinned: bool,
}

impl Project {
    /// Identify a project by its stored directory across all spaces.
    pub(crate) fn id(&self) -> String {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(self.directory.as_os_str().as_encoded_bytes());
        format!("{hash:x}")
    }

    pub(crate) fn from_directory(directory: PathBuf) -> Self {
        let name = directory
            .file_name()
            .unwrap_or(directory.as_os_str())
            .to_string_lossy()
            .into_owned();
        Self {
            name,
            directory,
            pinned: false,
        }
    }
}

/// Sidebar selection identifies each membership by its space and directory.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProjectSelection(BTreeMap<usize, BTreeSet<PathBuf>>);

impl ProjectSelection {
    pub(crate) fn single(space: usize, path: PathBuf) -> Self {
        Self(BTreeMap::from([(space, BTreeSet::from([path]))]))
    }

    pub(crate) fn contains(&self, space: usize, path: &Path) -> bool {
        self.0.get(&space).is_some_and(|paths| paths.contains(path))
    }

    pub(crate) fn toggle(&mut self, space: usize, path: PathBuf) {
        let paths = self.0.entry(space).or_default();
        if !paths.remove(&path) {
            paths.insert(path);
        } else if paths.is_empty() {
            self.0.remove(&space);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.0.values().map(BTreeSet::len).sum()
    }

    pub(crate) fn destinations(&self, workspace: &Workspace) -> Vec<usize> {
        let paths: BTreeSet<_> = self.0.values().flatten().collect();
        if paths.len() != self.len() {
            return Vec::new();
        }
        workspace
            .spaces
            .iter()
            .enumerate()
            .filter_map(|(index, space)| {
                let incoming = self.0.keys().any(|&source| source != index);
                let conflict = space
                    .projects
                    .iter()
                    .any(|p| paths.contains(&p.directory) && !self.contains(index, &p.directory));
                (incoming && !conflict).then_some(index)
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Space {
    pub name: String,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub deployments: Vec<super::deployment::Profile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub python_interpreters: BTreeMap<PathBuf, PathBuf>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub build_selections: BTreeMap<PathBuf, super::language::build_options::BuildSelections>,
    pub language_servers: std::collections::BTreeMap<String, String>,
    pub language: Option<String>,
    pub shortcuts: super::shortcuts::Shortcuts,
    pub appearance: Appearance,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    pub code_size: u16,
    pub code_line_height: u16,
    pub code_font: CodeFont,
    pub terminal_size: u16,
    pub terminal_line_height: u16,
    pub terminal_font: CodeFont,
    pub terminal_shell: TerminalShell,
    pub window_zoom: u16,
    pub show_git: bool,
    pub show_pipelines: bool,
    pub line_numbers: bool,
    pub type_hints: bool,
    pub parameter_hints: bool,
    pub preview_tab: bool,
    pub interface_animations: bool,
    pub markdown_view_mode: MarkdownViewMode,
    pub restore_project_tabs: bool,
    pub show_spaces_sidebar: bool,
    pub spaces_sidebar_right: bool,
    pub spaces_sidebar_width: f32,
    pub collapse_unchanged: bool,
    pub diff_view: DiffView,
    pub file_panels: Vec<FilePanel>,
    pub file_panel_width: f32,
    pub registries: Vec<super::images::Registry>,
    pub disabled_modules: BTreeSet<String>,
    pub deployment_panel_width: f32,
    pub assistant_paths: std::collections::BTreeMap<super::explain::Agent, PathBuf>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum CodeFont {
    #[default]
    System,
    JetBrainsMono,
    FiraCode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TerminalProfile {
    Fast,
    Custom,
    #[default]
    #[serde(other)]
    System,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TerminalShell {
    pub profile: TerminalProfile,
    pub executable: String,
    pub arguments: String,
}

impl TerminalShell {
    pub(crate) fn custom_executable(&self) -> Option<&Path> {
        let path = Path::new(&self.executable);
        (path.is_absolute() && !self.executable.contains('\0')).then_some(path)
    }

    pub(crate) fn custom_arguments(&self) -> Option<Vec<String>> {
        let arguments = shell_words::split(&self.arguments).ok()?;
        arguments
            .iter()
            .all(|argument| !argument.contains('\0'))
            .then_some(arguments)
    }
}

impl Preferences {
    pub(crate) const DEFAULT_SPACES_SIDEBAR_WIDTH: f32 = 264.;
    pub(crate) const MIN_SPACES_SIDEBAR_WIDTH: f32 = 200.;
    pub(crate) const MAX_SPACES_SIDEBAR_WIDTH: f32 = 420.;

    pub(crate) fn clamp_spaces_sidebar_width(width: f32) -> f32 {
        if width.is_finite() {
            width.clamp(
                Self::MIN_SPACES_SIDEBAR_WIDTH,
                Self::MAX_SPACES_SIDEBAR_WIDTH,
            )
        } else {
            Self::DEFAULT_SPACES_SIDEBAR_WIDTH
        }
    }

    pub(crate) const DEFAULT_FILE_PANEL_WIDTH: f32 = 280.;
    pub(crate) const MIN_FILE_PANEL_WIDTH: f32 = 180.;
    pub(crate) const MAX_FILE_PANEL_WIDTH: f32 = 640.;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Appearance {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FilePanel {
    Project,
    Changes,
    Dependencies,
    Problems,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DiffView {
    Unified,
    #[default]
    SideBySide,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum MarkdownViewMode {
    #[default]
    Source,
    Split,
    Preview,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language_servers: Default::default(),
            python_interpreters: Default::default(),
            build_selections: Default::default(),
            language: None,
            shortcuts: super::shortcuts::Shortcuts::default(),
            appearance: Appearance::default(),
            theme: None,
            code_size: 14,
            code_line_height: 165,
            code_font: CodeFont::default(),
            terminal_size: 14,
            terminal_line_height: 140,
            terminal_font: CodeFont::default(),
            terminal_shell: TerminalShell::default(),
            window_zoom: 100,
            show_git: false,
            show_pipelines: false,
            line_numbers: true,
            type_hints: true,
            parameter_hints: true,
            preview_tab: false,
            interface_animations: true,
            markdown_view_mode: MarkdownViewMode::default(),
            restore_project_tabs: true,
            show_spaces_sidebar: true,
            spaces_sidebar_right: false,
            spaces_sidebar_width: Self::DEFAULT_SPACES_SIDEBAR_WIDTH,
            collapse_unchanged: false,
            diff_view: DiffView::default(),
            file_panels: vec![
                FilePanel::Project,
                FilePanel::Changes,
                FilePanel::Dependencies,
                FilePanel::Problems,
            ],
            file_panel_width: Self::DEFAULT_FILE_PANEL_WIDTH,
            registries: vec![Default::default()],
            disabled_modules: BTreeSet::new(),
            assistant_paths: Default::default(),
            deployment_panel_width: 300.,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ProjectTab {
    pub path: PathBuf,
    pub compare: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ProjectTabs {
    pub files: Vec<ProjectTab>,
    pub active: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(from = "StoredWorkspace")]
pub(crate) struct Workspace {
    pub spaces: Vec<Space>,
    pub selected_space: Option<usize>,
    pub selected_project: Option<usize>,
    pub preferences: Preferences,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub project_tabs: BTreeMap<PathBuf, ProjectTabs>,
    pub providers: BTreeMap<String, Provider>,
    pub deployment: super::deployment::Connections,
}

impl Workspace {
    pub(crate) fn project(&self) -> Option<&Project> {
        self.spaces
            .get(self.selected_space?)?
            .projects
            .get(self.selected_project?)
    }

    pub(crate) fn directory(&self) -> Option<&PathBuf> {
        self.project().map(|project| &project.directory)
    }

    /// Find the space and project whose directory contains the path.
    ///
    /// The path and the stored project directories must be canonical. Nested
    /// projects win over their parents, so the most specific project matches.
    pub(crate) fn project_for_path(&self, path: &Path) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize, usize)> = None;
        for (space, space_data) in self.spaces.iter().enumerate() {
            for (project, project_data) in space_data.projects.iter().enumerate() {
                if !path.starts_with(&project_data.directory) {
                    continue;
                }
                let depth = project_data.directory.components().count();
                if best
                    .as_ref()
                    .is_none_or(|&(_, _, best_depth)| depth > best_depth)
                {
                    best = Some((space, project, depth));
                }
            }
        }
        best.map(|(space, project, _)| (space, project))
    }

    pub(crate) fn normalize(&mut self) {
        self.prune_project_tabs();
        self.preferences.shortcuts.normalize();
        let mut panels = Vec::new();
        for panel in self.preferences.file_panels.iter().copied().chain([
            FilePanel::Project,
            FilePanel::Changes,
            FilePanel::Dependencies,
            FilePanel::Problems,
        ]) {
            if !panels.contains(&panel) {
                panels.push(panel);
            }
        }
        self.preferences.file_panels = panels;
        self.preferences.spaces_sidebar_width =
            Preferences::clamp_spaces_sidebar_width(self.preferences.spaces_sidebar_width);
        self.preferences.file_panel_width = if self.preferences.file_panel_width.is_finite() {
            self.preferences.file_panel_width.clamp(
                Preferences::MIN_FILE_PANEL_WIDTH,
                Preferences::MAX_FILE_PANEL_WIDTH,
            )
        } else {
            Preferences::DEFAULT_FILE_PANEL_WIDTH
        };
        self.preferences.code_size = self.preferences.code_size.clamp(10, 32);
        self.preferences.code_line_height = self.preferences.code_line_height.clamp(110, 220);
        self.preferences.terminal_size = self.preferences.terminal_size.clamp(10, 32);
        self.preferences.terminal_line_height =
            self.preferences.terminal_line_height.clamp(110, 220);
        self.preferences.window_zoom = self.preferences.window_zoom.clamp(75, 200);
        if self.preferences.show_git {
            self.preferences.show_pipelines = false;
        }
        if self.project().is_none() {
            let first = self
                .selected_space
                .filter(|&index| {
                    self.spaces
                        .get(index)
                        .is_some_and(|space| !space.projects.is_empty())
                })
                .or_else(|| {
                    self.spaces
                        .iter()
                        .position(|space| !space.projects.is_empty())
                });
            self.selected_space = first;
            self.selected_project = first.map(|_| 0);
        }
    }

    pub(crate) fn prune_project_tabs(&mut self) {
        if !self.preferences.restore_project_tabs {
            self.project_tabs.clear();
            return;
        }
        let directories: BTreeSet<_> = self
            .spaces
            .iter()
            .flat_map(|space| space.projects.iter().map(|project| &project.directory))
            .collect();
        self.project_tabs
            .retain(|root, _| directories.contains(root));
    }

    pub(crate) fn create_space(
        &mut self,
        name: String,
        directories: Vec<PathBuf>,
    ) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let index = self.spaces.len();
        self.spaces.push(Space {
            name: name.to_owned(),
            projects: Vec::new(),
            deployments: Vec::new(),
        });
        for directory in directories {
            self.add_project(index, directory);
        }
        if !self.spaces[index].projects.is_empty() {
            self.select_project(index, 0);
        }
        Some(index)
    }

    pub(crate) fn add_project(&mut self, space: usize, directory: PathBuf) -> bool {
        let Some(target) = self.spaces.get_mut(space) else {
            return false;
        };
        let project = target
            .projects
            .iter()
            .position(|project| project.directory == directory)
            .unwrap_or_else(|| {
                target.projects.push(Project::from_directory(directory));
                target.projects.len() - 1
            });
        self.select_project(space, project)
    }

    pub(crate) fn update_space(
        &mut self,
        index: usize,
        name: String,
        directories: Vec<PathBuf>,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let selected = self.directory().cloned();
        let Some(space) = self.spaces.get_mut(index) else {
            return false;
        };
        let previous = std::mem::take(&mut space.projects);
        space.name = name.to_owned();
        for directory in directories {
            if space
                .projects
                .iter()
                .any(|project| project.directory == directory)
            {
                continue;
            }
            let project = previous
                .iter()
                .find(|project| project.directory == directory)
                .cloned()
                .unwrap_or_else(|| Project::from_directory(directory));
            space.projects.push(project);
        }
        if self.selected_space == Some(index) {
            self.selected_project = space
                .projects
                .iter()
                .position(|project| Some(&project.directory) == selected.as_ref());
        }
        self.normalize();
        true
    }

    pub(crate) fn remove_space(&mut self, index: usize) -> bool {
        if index >= self.spaces.len() {
            return false;
        }
        self.spaces.remove(index);
        match self.selected_space {
            Some(selected) if selected == index => {
                self.selected_space = None;
                self.selected_project = None;
            }
            Some(selected) if selected > index => self.selected_space = Some(selected - 1),
            _ => {}
        }
        self.normalize();
        true
    }

    pub(crate) fn move_space(&mut self, from: usize, to: usize) -> bool {
        if from >= self.spaces.len() || to >= self.spaces.len() || from == to {
            return false;
        }
        let space = self.spaces.remove(from);
        self.spaces.insert(to, space);
        if let Some(selected) = self.selected_space.as_mut() {
            *selected = moved_index(*selected, from, to);
        }
        true
    }

    pub(crate) fn move_project(&mut self, space: usize, from: usize, to: usize) -> bool {
        let Some(group) = self.spaces.get_mut(space) else {
            return false;
        };
        if from >= group.projects.len() || to >= group.projects.len() || from == to {
            return false;
        }
        let project = group.projects.remove(from);
        group.projects.insert(to, project);
        if self.selected_space == Some(space)
            && let Some(selected) = self.selected_project.as_mut()
        {
            if *selected == from {
                *selected = to;
            } else if from < *selected && *selected <= to {
                *selected -= 1;
            } else if to <= *selected && *selected < from {
                *selected += 1;
            }
        }
        true
    }

    /// Move selected memberships before the target entry, or append them to the destination.
    /// Remove the memberships if there is no destination.
    pub(crate) fn move_or_remove_projects(
        &mut self,
        selection: &ProjectSelection,
        destination: Option<usize>,
        before: Option<&Path>,
    ) -> bool {
        if selection.0.is_empty()
            || destination.is_some_and(|index| !selection.destinations(self).contains(&index))
        {
            return false;
        }
        for (&index, paths) in &selection.0 {
            let Some(space) = self.spaces.get(index) else {
                return false;
            };
            if space
                .projects
                .iter()
                .filter(|p| paths.contains(&p.directory))
                .count()
                != paths.len()
            {
                return false;
            }
        }
        let insertion = match (destination, before) {
            (Some(target), Some(before)) => {
                let Some(index) = self.spaces[target]
                    .projects
                    .iter()
                    .position(|project| project.directory == before)
                else {
                    return false;
                };
                Some(index)
            }
            _ => None,
        };
        let active = self.selected_space.zip(self.directory().cloned());
        let mut moved = Vec::new();
        for (&index, paths) in &selection.0 {
            if Some(index) != destination {
                moved.extend(
                    self.spaces[index]
                        .projects
                        .extract_if(.., |p| paths.contains(&p.directory)),
                );
            }
        }
        if let Some(target) = destination {
            let projects = &mut self.spaces[target].projects;
            let index = insertion.unwrap_or(projects.len());
            projects.splice(index..index, moved);
        }
        if let Some((source, path)) = active {
            let space = if selection.contains(source, &path) {
                destination.unwrap_or(source)
            } else {
                source
            };
            self.selected_space = Some(space);
            self.selected_project = self.spaces[space]
                .projects
                .iter()
                .position(|p| p.directory == path);
        }
        self.normalize();
        true
    }

    pub(crate) fn select_project(&mut self, space: usize, project: usize) -> bool {
        if self
            .spaces
            .get(space)
            .and_then(|space| space.projects.get(project))
            .is_none()
        {
            return false;
        }
        self.selected_space = Some(space);
        self.selected_project = Some(project);
        true
    }

    pub(crate) fn select_directory(&mut self, directory: &Path) -> bool {
        if self
            .directory()
            .is_some_and(|selected| selected == directory)
        {
            return true;
        }
        let selected = self.spaces.iter().enumerate().find_map(|(space, value)| {
            value
                .projects
                .iter()
                .position(|project| project.directory == directory)
                .map(|project| (space, project))
        });
        selected.is_some_and(|(space, project)| self.select_project(space, project))
    }

    /// Remove every project with the given directory across all spaces.
    ///
    /// Returns the removed projects in space order. Selection resets through
    /// `normalize` so it never points at a shifted project.
    pub(crate) fn remove_projects(&mut self, directory: &Path) -> Vec<Project> {
        let mut removed = Vec::new();
        for space in &mut self.spaces {
            space.projects.retain(|project| {
                if project.directory == directory {
                    removed.push(project.clone());
                    false
                } else {
                    true
                }
            });
        }
        if !removed.is_empty() {
            self.selected_space = None;
            self.selected_project = None;
            self.normalize();
        }
        removed
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredWorkspace {
    spaces: Option<Vec<Space>>,
    projects: Vec<LegacyProject>,
    selected_space: Option<usize>,
    selected_project: Option<usize>,
    selected_directory: usize,
    preferences: Preferences,
    project_tabs: BTreeMap<PathBuf, ProjectTabs>,
    providers: BTreeMap<String, Provider>,
    deployment: super::deployment::Connections,
}

#[derive(Deserialize)]
struct LegacyProject {
    name: String,
    directories: Vec<PathBuf>,
}

impl From<StoredWorkspace> for Workspace {
    fn from(stored: StoredWorkspace) -> Self {
        let (spaces, selected_space, selected_project) = if let Some(spaces) = stored.spaces {
            (spaces, stored.selected_space, stored.selected_project)
        } else {
            let spaces = stored
                .projects
                .into_iter()
                .map(|project| Space {
                    name: project.name,
                    deployments: Vec::new(),
                    projects: project
                        .directories
                        .into_iter()
                        .map(Project::from_directory)
                        .collect(),
                })
                .collect();
            (
                spaces,
                stored.selected_project,
                stored.selected_project.map(|_| stored.selected_directory),
            )
        };
        Self {
            spaces,
            selected_space,
            selected_project,
            preferences: stored.preferences,
            project_tabs: stored.project_tabs,
            providers: stored.providers,
            deployment: stored.deployment,
        }
    }
}

#[cfg(test)]
mod tests;

pub(crate) fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}
