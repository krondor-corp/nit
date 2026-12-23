//! One module per command; a group of commands is a directory.

mod config;
mod daemon;
mod hook;
mod info;
mod issue;
mod mcp;
mod repo;
mod schedule;
mod serve;
mod spawn;
mod tui;
mod version;
mod web;
mod worker;
mod worktree;

pub use config::Config;
pub use daemon::Daemon;
pub use hook::Hook;
pub use info::Info;
pub use issue::Issue;
pub use mcp::Mcp;
pub use repo::Repo;
pub use schedule::Schedule;
pub use serve::Serve;
pub use spawn::Spawn;
pub use tui::Tui;
pub use version::Version;
pub use web::Web;
pub use worker::Worker;
pub use worktree::Worktree;

use crate::cli::client::ClientError;
use crate::context::ContextError;

/// What a command that is one call to the daemon can fail with.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    /// What was asked can't be done as asked.
    #[error("{0}")]
    Usage(String),
}
