//! Select project build conditions for the language service.

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

use super::pack::Server;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BuildOption {
    CargoFeatures,
    GoBuildTags,
}

pub(crate) type BuildSelections = BTreeMap<BuildOption, Vec<String>>;

impl BuildOption {
    pub(crate) fn parse(self, text: &str) -> Option<Vec<String>> {
        if text.len() > 4096 {
            return None;
        }
        let mut values = Vec::new();
        for word in text
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|w| !w.is_empty())
        {
            let valid = |c: char| {
                c.is_alphanumeric()
                    || c == '_'
                    || c == '.'
                    || (self == Self::CargoFeatures && matches!(c, '-' | '+' | '/'))
            };
            if !word.chars().all(valid) || word.starts_with('-') || word.len() > 256 {
                return None;
            }
            if !values.iter().any(|v| v == word) {
                values.push(word.to_string());
            }
        }
        Some(values)
    }

    pub(crate) fn configure(self, server: &mut Server, names: &[String]) {
        if names.is_empty() {
            return;
        }
        match self {
            Self::CargoFeatures => {
                server.initialization_options["cargo"]["features"] = json!(names);
                server.settings["rust-analyzer"]["cargo"]["features"] = json!(names);
            }
            Self::GoBuildTags => {
                let tags = format!("-tags={}", names.join(","));
                for settings in [
                    &mut server.initialization_options,
                    &mut server.settings["gopls"],
                ] {
                    let mut flags = settings["buildFlags"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    flags.push(json!(tags));
                    settings["buildFlags"] = flags.into();
                }
            }
        }
    }
}
