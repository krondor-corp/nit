//! `nit worktree remove <branch>`.

use clap::Args;
use nit_core::worktree;

use super::{repo_here, LocalError};
use crate::cli::ctx::Ctx;
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;

#[derive(Args)]
pub struct Remove {
    /// The worktree's branch
    pub branch: String,

    /// Remove it even with uncommitted or untracked changes
    #[arg(short, long)]
    pub force: bool,
}

impl Op for Remove {
    type Output = NoOutput;
    type Error = LocalError;

    fn run(&self, _ctx: &Ctx) -> Result<NoOutput, LocalError> {
        let repo = repo_here()?;
        let removed = worktree::remove(&repo, &self.branch, self.force)?;
        ui::success(&format!(
            "removed {} (the branch {} is kept)",
            removed.path.display(),
            ui::highlight(&self.branch),
        ));
        Ok(NoOutput)
    }
}
