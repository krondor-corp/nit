//! `nit worktree …` (`nit wt …`) — worktrees in this repository, under
//! `.nit/`. Local only: `nit-core`, no server.

pub mod create;
pub mod list;
pub mod path;
pub mod remove;

use std::env;
use std::io;

use nit_core::{Repo, WorktreeError};

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum WorktreeCommand {
        /// Create a worktree for a branch (new, existing, or on the remote)
        #[command(visible_alias = "new")]
        Create(create::Create),
        /// List this repository's checkouts
        #[command(visible_alias = "ls")]
        List(list::List),
        /// Print a worktree's path: cd "$(nit wt path <branch>)"
        Path(path::Path),
        /// Remove a worktree (its branch is kept)
        #[command(visible_alias = "rm")]
        Remove(remove::Remove),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LocalError {
    #[error("could not read the current directory: {0}")]
    Cwd(#[source] io::Error),
    #[error(transparent)]
    Worktree(#[from] WorktreeError),
}

/// The repository the command was run in.
fn repo_here() -> Result<Repo, LocalError> {
    let cwd = env::current_dir().map_err(LocalError::Cwd)?;
    Ok(Repo::discover(&cwd)?)
}
