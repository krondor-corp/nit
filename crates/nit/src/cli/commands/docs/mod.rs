//! `nit docs …` — the workspace's shared context: skills, docs, roadmaps.
//! Server commands: each is one procedure.

pub mod cat;
pub mod edit;
pub mod history;
pub mod ls;
pub mod rm;
pub mod write;

use crate::cli::client::ClientError;
use crate::cli::ctx::CtxError;
use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum DocsCommand {
        /// List documents
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Print a document
        Cat(cat::Cat),
        /// Write a document from a file or stdin
        Write(write::Write),
        /// Edit a document in $EDITOR (creates it if it isn't there)
        Edit(edit::Edit),
        /// Delete a document (its history is kept)
        Rm(rm::Rm),
        /// Show every change to a document
        History(history::History),
    }
}

/// What any of these commands can fail with before or at the server.
#[derive(Debug, thiserror::Error)]
pub enum DocsError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
}
