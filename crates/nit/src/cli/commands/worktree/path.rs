//! `nit worktree path <branch>` — for `cd "$(nit wt path <branch>)"`.

use std::fmt;

use clap::Args;
use nit_api::worktrees::WorktreeLs;

use super::{Where, WorktreeError};
use crate::cli::ctx::Ctx;
use crate::cli::op::Op;

#[derive(Args)]
pub struct Path {
    /// The worktree's branch
    pub branch: String,

    #[command(flatten)]
    pub place: Where,
}

pub struct PathOutput(String);

impl fmt::Display for PathOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Op for Path {
    type Output = PathOutput;
    type Error = WorktreeError;

    fn run(&self, ctx: &Ctx) -> Result<PathOutput, WorktreeError> {
        let (repo, path) = self.place.named()?;
        let listed = ctx.client()?.call(&WorktreeLs {
            repo,
            path,
            agents: false,
        })?;
        listed
            .worktrees
            .into_iter()
            .find(|w| w.branch == self.branch)
            .and_then(|w| w.path)
            .map(PathOutput)
            .ok_or_else(|| WorktreeError::NotFound(self.branch.clone()))
    }
}
