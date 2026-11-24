//! One module per command.

pub mod agent;
pub mod briefing;
pub mod config;
pub mod daemon;
pub mod hook;
pub mod info;
pub mod issue;
pub mod key;
pub mod linear;
pub mod login;
pub mod logout;
pub mod mcp;
pub mod pickup;
pub mod repo;
pub mod serve;
pub mod spawn;
pub mod version;
pub mod whoami;
pub mod worker;
pub mod worktree;

use crate::cli::client::ClientError;
use crate::cli::ctx::CtxError;

/// What a command that is one call to the server can fail with.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
}
