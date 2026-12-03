//! Combine results from matching providers while retaining the owner of deferred edits.

use super::routing;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};

const OWNER: &str = "_qiweCompletionOwner";

#[derive(Debug, Clone)]
pub(crate) struct Resolver(Arc<Vec<routing::Key>>);

impl Resolver {
    pub(crate) fn needs_resolution(item: &Value) -> bool {
        item.get(OWNER).is_some() && item["additionalTextEdits"].is_null()
    }

    pub(super) fn same_list(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(super) fn owns(&self, key: &routing::Key) -> bool {
        self.0.contains(key)
    }

    pub(super) fn provider(&self, item: &mut Value) -> Option<&routing::Key> {
        let owner = item.as_object_mut()?.remove(OWNER)?.as_u64()?;
        self.0.get(usize::try_from(owner).ok()?)
    }
}

#[derive(Default)]
pub(super) struct Collection {
    items: Vec<Value>,
    labels: HashMap<String, Vec<usize>>,
    providers: Vec<routing::Key>,
    object: bool,
    incomplete: bool,
}

impl Collection {
    pub(super) fn add(&mut self, value: Value, provider: Option<&routing::Key>) {
        let (items, defaults) = match value {
            Value::Array(items) => (items, Value::Null),
            Value::Object(mut object) => {
                self.object = true;
                self.incomplete |= object.get("isIncomplete").is_some_and(|v| v == true);
                let Some(Value::Array(items)) = object.remove("items") else {
                    return;
                };
                (items, object.remove("itemDefaults").unwrap_or_default())
            }
            _ => return,
        };
        let owner = provider.map(|key| {
            self.providers.push(key.clone());
            self.providers.len() - 1
        });
        let previous = self.items.len();
        for mut item in items {
            let Some(label) = item["label"].as_str().map(str::to_owned) else {
                continue;
            };
            if let Some(defaults) = defaults.as_object() {
                for key in [
                    "data",
                    "insertTextFormat",
                    "insertTextMode",
                    "commitCharacters",
                ] {
                    if item.get(key).is_none()
                        && let Some(value) = defaults.get(key)
                    {
                        item[key] = value.clone();
                    }
                }
                if item["textEdit"].is_null()
                    && let Some(range) = defaults.get("editRange")
                {
                    let new_text = item["textEditText"].as_str().unwrap_or(&label);
                    item["textEdit"] = if range.get("start").is_some() {
                        json!({"range":range,"newText":new_text})
                    } else {
                        json!({"insert":range["insert"],"replace":range["replace"],"newText":new_text})
                    };
                }
            }
            let group = self.labels.entry(label).or_default();
            if group
                .iter()
                .take_while(|index| **index < previous)
                .any(|index| same_suggestion(&self.items[*index], &item, owner.is_some()))
            {
                continue;
            }
            let map = item
                .as_object_mut()
                .expect("an item with a label is an object");
            map.remove(OWNER);
            if let Some(owner) = owner {
                map.insert(OWNER.to_owned(), Value::from(owner));
            }
            group.push(self.items.len());
            self.items.push(item);
        }
    }

    pub(super) fn finish(self) -> (Value, Option<Resolver>) {
        let items = if self.object {
            json!({"isIncomplete":self.incomplete,"items":self.items})
        } else {
            Value::Array(self.items)
        };
        (
            items,
            (!self.providers.is_empty()).then(|| Resolver(Arc::new(self.providers))),
        )
    }
}

fn same_suggestion(first: &Value, second: &Value, second_can_resolve: bool) -> bool {
    // A symbol can acquire extra imports from its own provider after selection.
    // Keywords such as CSS and Tailwind directives already specify their insertion edit.
    let explicit_keyword = first["kind"] == 14 && !first["textEdit"].is_null();
    if !explicit_keyword
        && (Resolver::needs_resolution(first)
            || (second_can_resolve && second["additionalTextEdits"].is_null()))
    {
        return false;
    }
    [
        "kind",
        "detail",
        "labelDetails",
        "textEdit",
        "insertText",
        "insertTextFormat",
        "additionalTextEdits",
        "command",
    ]
    .iter()
    .all(|field| first[*field] == second[*field])
}

#[cfg(test)]
mod tests;
