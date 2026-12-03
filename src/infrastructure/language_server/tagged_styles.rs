//! Retain one parsed host revision and keep template analysis off the interface thread.

use crate::domain::language::{Language, Position, embedded::Block, tagged_styles};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tree_sitter::Tree;

#[derive(Clone, Copy)]
pub(super) struct Hosts {
    pub(super) styled: bool,
    pub(super) emotion: bool,
    pub(super) angular: bool,
}

#[derive(Default)]
pub(super) struct Cache {
    latest: Option<(PathBuf, Arc<String>, Tree)>,
}

impl Cache {
    pub(super) fn retain(&mut self, buffers: &[(PathBuf, Arc<String>)]) {
        if self.latest.as_ref().is_some_and(|(old, revision, _)| {
            !buffers
                .iter()
                .any(|(file, current)| old == file && Arc::ptr_eq(current, revision))
        }) {
            self.latest = None;
        }
    }

    pub(super) async fn project(
        &mut self,
        path: &Path,
        snapshot: Arc<String>,
        language: Language,
        position: Position,
        hosts: Hosts,
    ) -> Option<Block> {
        let previous = self
            .latest
            .as_ref()
            .filter(|(old, text, _)| old == path && Arc::ptr_eq(text, &snapshot))
            .map(|(_, _, tree)| tree.clone());
        let text = Arc::clone(&snapshot);
        let (tree, projected) = tokio::task::spawn_blocking(move || {
            let tree = previous.or_else(|| tagged_styles::parse(&text, language))?;
            let projected = hosts
                .angular
                .then(|| tagged_styles::angular::at(&tree, &text, position))
                .flatten()
                .or_else(|| {
                    (hosts.styled || hosts.emotion)
                        .then(|| {
                            tagged_styles::at(&tree, &text, position, hosts.styled, hosts.emotion)
                        })
                        .flatten()
                });
            Some((tree, projected))
        })
        .await
        .ok()??;
        self.latest = Some((path.to_owned(), snapshot, tree));
        projected
    }
}
