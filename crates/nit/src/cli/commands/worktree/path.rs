//! `nit worktree path <branch>` — for `cd "$(nit wt path <branch>)"`.

use std::fmt;

use clap::Args;
use nit_core::worktree;

use super::{repo_here, LocalError};
use crate::cli::ctx::Ctx;
use crate::cli::op::Op;

#[derive(Args)]
pub struct Path {
    /// The worktree's branch
    pub branch: String,
}

pub struct PathOutput(String);

impl fmt::Display for PathOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Op for Path {
    type Output = PathOutput;
    type Error = LocalError;

    fn run(&self, _ctx: &Ctx) -> Result<PathOutput, LocalError> {
        let repo = repo_here()?;
        let found = worktree::find(&repo, &self.branch)?;
        Ok(PathOutput(found.path.to_string_lossy().to_string()))
    }
}
