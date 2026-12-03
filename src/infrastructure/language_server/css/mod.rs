//! Follow explicit local stylesheet imports, preferring the current editor snapshots.

use crate::domain::{
    editor::colors::Rgba,
    language::{
        Position, byte_offset,
        css::{self, Declaration, Sheet},
    },
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

const FILE_BYTES: usize = 1024 * 1024;
const TOTAL_BYTES: usize = 8 * FILE_BYTES;
const MAX_FILES: usize = 128;
const MAX_DEPTH: usize = 48;

struct Style {
    path: PathBuf,
    sheet: Sheet,
    conditional: bool,
}

#[derive(Default)]
struct Project {
    styles: Vec<Style>,
    declarations: HashMap<String, Vec<(usize, usize)>>,
    registered: HashSet<String>,
    incomplete: bool,
}

fn read(
    path: &Path,
    buffers: &HashMap<PathBuf, Arc<String>>,
    remaining: usize,
) -> Option<Arc<String>> {
    let limit = remaining.min(FILE_BYTES);
    if let Some(text) = buffers.get(path) {
        return (text.len() <= limit).then(|| Arc::clone(text));
    }
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > limit as u64 {
        return None;
    }
    let mut text = String::new();
    file.take(limit as u64 + 1).read_to_string(&mut text).ok()?;
    (text.len() <= limit).then(|| Arc::new(text))
}

impl Project {
    fn load(
        root: &Path,
        path: PathBuf,
        sheet: Sheet,
        bytes: usize,
        buffers: Vec<(PathBuf, Arc<String>)>,
    ) -> Self {
        let buffers = buffers
            .into_iter()
            .filter_map(|(path, text)| Some((dunce::canonicalize(path).ok()?, text)))
            .collect();
        let mut project = Self::default();
        let mut pending = VecDeque::from([(path.clone(), sheet, false)]);
        let mut seen = HashSet::from([path]);
        let mut remaining = TOTAL_BYTES.saturating_sub(bytes);
        while let Some((path, sheet, conditional)) = pending.pop_front() {
            project.incomplete |= sheet.incomplete;
            for link in sheet.links.iter().filter(|l| l.import) {
                let Some(target) = super::asset_paths::resolve_url(root, &path, &link.path) else {
                    project.incomplete = true;
                    continue;
                };
                if seen.contains(&target) {
                    continue;
                }
                if seen.len() >= MAX_FILES {
                    project.incomplete = true;
                    break;
                }
                seen.insert(target.clone());
                let Some(text) = read(&target, &buffers, remaining) else {
                    project.incomplete = true;
                    continue;
                };
                remaining -= text.len();
                pending.push_back((target, Sheet::parse(&text), conditional || link.conditional));
            }
            project.registered.extend(sheet.registered.iter().cloned());
            for (index, def) in sheet.declarations.iter().enumerate() {
                project
                    .declarations
                    .entry(def.name.clone())
                    .or_default()
                    .push((project.styles.len(), index));
            }
            project.styles.push(Style {
                path,
                sheet,
                conditional,
            });
        }
        project
    }

    fn matching(&self, name: &str) -> impl Iterator<Item = (&Style, &Declaration)> {
        self.declarations
            .get(name)
            .into_iter()
            .flatten()
            .map(|&(file, index)| {
                let style = &self.styles[file];
                (style, &style.sheet.declarations[index])
            })
    }

    /// Styles loaded by the application can lack a direct CSS import. Search the owning package
    /// for definition candidates, while keeping these disconnected sheets out of color resolution.
    fn package_locations(
        &self,
        root: &Path,
        path: &Path,
        name: &str,
        buffers: &[(PathBuf, Arc<String>)],
    ) -> Vec<Value> {
        let package = path
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(root))
            .find(|dir| dir.join("package.json").is_file())
            .unwrap_or(root)
            .to_owned();
        let directory = package.clone();
        let mut builder = ignore::WalkBuilder::new(&package);
        builder
            .require_git(false)
            .max_depth(Some(32))
            .max_filesize(Some(FILE_BYTES as u64))
            .sort_by_file_name(|left, right| left.cmp(right))
            .filter_entry(move |entry| {
                let file = entry.path();
                if file == directory {
                    return true;
                }
                if !entry.file_type().is_some_and(|ty| ty.is_dir()) {
                    return true;
                }
                file.strip_prefix(&directory)
                    .is_ok_and(crate::infrastructure::project_index::source_directory)
                    && !file.join("package.json").is_file()
            });
        let open = buffers
            .iter()
            .filter_map(|(path, text)| Some((dunce::canonicalize(path).ok()?, Arc::clone(text))))
            .collect();
        let mut remaining = TOTAL_BYTES;
        let mut locations = Vec::new();
        for entry in builder.build().take(8192).flatten() {
            let file = entry.path();
            if !entry.file_type().is_some_and(|kind| kind.is_file())
                || !file
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("css"))
                || self.styles.iter().any(|style| style.path == file)
            {
                continue;
            }
            let Some(text) = read(file, &open, remaining) else {
                continue;
            };
            remaining -= text.len();
            if text.contains(name) || text.contains('\\') {
                let Ok(uri) = Url::from_file_path(file) else {
                    continue;
                };
                for declaration in Sheet::parse(&text)
                    .declarations
                    .into_iter()
                    .filter(|item| item.name == name)
                {
                    locations.push(json!({"uri":uri.as_str(),"range":declaration.range,"context":declaration.context}));
                    if locations.len() >= 128 {
                        return locations;
                    }
                }
            }
            if remaining == 0 {
                break;
            }
        }
        locations
    }

    fn locations(&self, name: &str) -> Vec<Value> {
        self.matching(name)
            .take(128)
            .filter_map(|(style, def)| {
                let uri = Url::from_file_path(&style.path).ok()?;
                Some(json!({"uri":uri.as_str(),"range":def.range,"context":def.context}))
            })
            .collect()
    }

    fn definition(&self, name: &str, context: &str) -> Result<Option<&Declaration>, ()> {
        if self.incomplete || self.registered.contains(name) {
            return Err(());
        }
        let mut matches = self.matching(name);
        let Some((file, first)) = matches.next() else {
            return Ok(None);
        };
        if file.conditional || (first.context != ":root" && first.context != context) {
            return Err(());
        }
        let mut winner = first;
        for (other, next) in matches {
            if file.path != other.path || next.context != first.context {
                return Err(());
            }
            if next.important || !winner.important {
                winner = next;
            }
        }
        Ok(Some(winner))
    }

    // Only declarations on a cycle become invalid. A user of a cyclic declaration can use its fallback.
    fn cyclic(
        &self,
        target: &str,
        name: &str,
        context: &str,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> Option<bool> {
        if depth >= MAX_DEPTH || visited.len() >= 2048 {
            return None;
        }
        if !visited.insert(name.to_owned()) {
            return Some(false);
        }
        let Some(def) = self.definition(name, context).ok()? else {
            return Some(false);
        };
        let mut unknown = false;
        for dependency in &def.dependencies {
            if dependency == target {
                return Some(true);
            }
            match self.cyclic(target, dependency, &def.context, visited, depth + 1) {
                Some(true) => return Some(true),
                None => unknown = true,
                Some(false) => {}
            }
        }
        (!unknown).then_some(false)
    }

    fn inspect(
        &self,
        name: &str,
        fallback: Option<&str>,
        context: &str,
        trail: &mut Vec<String>,
        sources: &mut Vec<String>,
    ) -> Resolution {
        if trail.len() >= MAX_DEPTH || sources.len() >= 128 {
            return Resolution::Unknown;
        }
        trail.push(name.to_owned());
        let result = match self.definition(name, context) {
            Ok(Some(def)) => match self.cyclic(name, name, context, &mut HashSet::new(), 0) {
                Some(true) => Resolution::Invalid,
                Some(false) => self.value(&def.value, &def.context, trail, sources),
                None => Resolution::Unknown,
            },
            Ok(None) => Resolution::Invalid,
            Err(()) => {
                for (_, def) in self.matching(name).take(128 - sources.len()) {
                    sources.push(format!(
                        "{} → {} ({})",
                        trail.join(" → "),
                        short(&def.value),
                        short(&def.context)
                    ));
                }
                Resolution::Unknown
            }
        };
        let result = match (result, fallback) {
            (Resolution::Invalid, Some(value)) => self.value(value, context, trail, sources),
            (result, _) => result,
        };
        trail.pop();
        result
    }

    fn value(
        &self,
        value: &str,
        context: &str,
        trail: &mut Vec<String>,
        sources: &mut Vec<String>,
    ) -> Resolution {
        if let Some((nested, other)) = css::variable_value(value) {
            return self.inspect(&nested, other.as_deref(), context, trail, sources);
        }
        if value.eq_ignore_ascii_case("initial") {
            return Resolution::Invalid;
        }
        sources.push(format!("{} → {}", trail.join(" → "), short(value)));
        css::literal_color(value).map_or(Resolution::Unknown, Resolution::Color)
    }
}

enum Resolution {
    Color(Rgba),
    Invalid,
    Unknown,
}

fn short(input: &str) -> String {
    input.chars().take(240).collect()
}

pub(super) fn request(
    root: &Path,
    path: &Path,
    text: &str,
    position: Position,
    method: &str,
    buffers: Vec<(PathBuf, Arc<String>)>,
) -> Option<Value> {
    if text.len() > FILE_BYTES {
        return None;
    }
    let offset = byte_offset(text, position)?;
    let sheet = Sheet::parse(text);
    let root = dunce::canonicalize(root).ok()?;
    let path = dunce::canonicalize(path).ok()?;
    if !path.starts_with(&root) {
        return None;
    }
    if method == "textDocument/definition"
        && let Some(link) = sheet.links.iter().find(|link| link.bytes.contains(&offset))
    {
        return Some(super::assets::locations(&root, &path, &link.path));
    }
    let (name, fallback, context) = if let Some(var) = sheet
        .variables
        .iter()
        .find(|v| v.bytes.contains(&offset) || offset == v.bytes.end)
    {
        (var.name.clone(), var.fallback.clone(), var.context.clone())
    } else if method == "qiwe/cssVariable" {
        let def = sheet
            .declarations
            .iter()
            .find(|d| d.bytes.contains(&offset))?;
        (def.name.clone(), None, def.context.clone())
    } else {
        return None;
    };
    let project = Project::load(&root, path.clone(), sheet, text.len(), buffers.clone());
    let mut locations = project.locations(&name);
    if locations.is_empty() && method == "textDocument/definition" {
        locations = project.package_locations(&root, &path, &name, &buffers);
    }
    if method == "textDocument/definition" {
        return Some(Value::Array(locations));
    }
    let mut sources = Vec::new();
    let color = match project.inspect(
        &name,
        fallback.as_deref(),
        &context,
        &mut Vec::new(),
        &mut sources,
    ) {
        Resolution::Color(color) => Some(color.css("")),
        _ => None,
    };
    Some(json!({"name":name,"color":color,"sources":sources,"locations":locations}))
}

/// Variable markers use byte columns, matching shaped glyph ranges in the editor.
#[derive(Debug)]
pub(crate) struct Marker {
    pub expression: std::ops::Range<usize>,
    pub bytes: std::ops::Range<usize>,
    pub color: Rgba,
}

#[derive(Debug, Default)]
pub(crate) struct Colors {
    pub lines: std::collections::BTreeMap<usize, Vec<Marker>>,
    stamps: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    incomplete: bool,
}

impl Colors {
    pub(crate) fn current(&self) -> bool {
        !self.incomplete
            && self.stamps.iter().all(|(path, saved)| {
                saved.is_some()
                    && path
                        .metadata()
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        == *saved
            })
    }
}

pub(crate) fn colors(
    root: &Path,
    path: &Path,
    text: &str,
    buffers: Vec<(PathBuf, Arc<String>)>,
) -> Colors {
    let mut colors = Colors::default();
    if text.len() > FILE_BYTES {
        return colors;
    }
    let (Ok(root), Ok(path)) = (dunce::canonicalize(root), dunce::canonicalize(path)) else {
        return colors;
    };
    if !path.starts_with(&root) {
        return colors;
    }
    let sheet = Sheet::parse(text);
    if sheet.variables.is_empty() {
        return colors;
    }
    let project = Project::load(&root, path, sheet, text.len(), buffers);
    colors.incomplete = project.incomplete;
    colors.stamps = project
        .styles
        .iter()
        .skip(1)
        .map(|style| {
            (
                style.path.clone(),
                style
                    .path
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok(),
            )
        })
        .collect();
    let mut line_starts = vec![0];
    line_starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    let mut resolved = HashMap::new();
    for var in project.styles[0].sheet.variables.iter().take(4096) {
        let key = (&var.name, &var.fallback, &var.context);
        if !resolved.contains_key(&key) && resolved.len() >= 256 {
            continue;
        }
        let color = resolved.entry(key).or_insert_with(|| {
            match project.inspect(
                &var.name,
                var.fallback.as_deref(),
                &var.context,
                &mut Vec::new(),
                &mut Vec::new(),
            ) {
                Resolution::Color(color) => Some(color),
                _ => None,
            }
        });
        if let Some(color) = color {
            let line = line_starts.partition_point(|start| *start <= var.bytes.start) - 1;
            let column = var.bytes.start - line_starts[line];
            colors.lines.entry(line).or_default().push(Marker {
                expression: var.expression.clone(),
                bytes: column..column + var.bytes.len(),
                color: *color,
            });
        }
    }
    colors
}

#[cfg(test)]
mod tests;
