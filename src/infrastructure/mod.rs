//! Isolate operating-system access from the interface.
pub(crate) mod debugger;
pub(crate) mod editor;
pub(crate) mod file_operations;
pub(crate) mod formatter;
mod framing;

pub(crate) mod assistant;
pub(crate) mod auth;
mod credentials;
pub(crate) mod deployment;
pub(crate) mod external;
pub(crate) mod graphics;
pub(crate) mod http;
pub(crate) mod ipc;
pub(crate) mod language_server;
pub(crate) mod mcp;
pub(crate) mod modules;
#[cfg(target_os = "macos")]
pub(crate) mod native_menu;
pub(crate) use crate::modules::pipelines::transport as pipelines;
pub(crate) mod paths;
pub(crate) mod process;
pub(crate) mod project_clone;
pub(crate) mod project_index;
mod registry_lock;
pub(crate) mod repository;
pub(crate) mod secret_files;
pub(crate) mod store;
pub(crate) mod themes;
pub(crate) mod updates;
#[cfg(target_os = "macos")]
pub(crate) mod window_effect;
pub(crate) mod workspace;

pub(crate) mod text_search;
