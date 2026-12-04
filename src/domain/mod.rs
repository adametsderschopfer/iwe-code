//! Model local workspaces and repository data without operating-system access.
pub(crate) mod debugger;
pub(crate) mod editor;

pub(crate) mod auth;
pub(crate) mod changes;
pub(crate) mod deployment;
pub(crate) mod explain;
pub(crate) mod external;
pub(crate) mod git;
pub(crate) mod images;
pub(crate) mod jobs;
pub(crate) mod language;
pub(crate) mod modules;
pub(crate) mod repository;
pub(crate) mod search;
pub(crate) mod shortcuts;
pub(crate) mod store;
pub(crate) mod text_search;
pub(crate) mod theme;
pub(crate) mod update;
pub(crate) mod workspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    MissingTool,
    NotRepository,
    Read,
    TooLarge,
    Binary,
    Access,
    Unavailable,
    Storage,
    /// Stored data uses a format version this application cannot read.
    NewerVersion,
    Credentials,
    AuthNotConfigured,
    AuthCancelled,
    AuthExpired,
    AuthDenied,
    AuthPortBusy,
    InvalidToken,
    PermissionDenied,
    RateLimited,
}
