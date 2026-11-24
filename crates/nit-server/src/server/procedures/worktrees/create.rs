//! `worktree_create` — make a worktree nit tracks, with no agent in it.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeInfo;
use nit_core::names::Branch;

use crate::server::procedures::repos::RepoRef;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::{NewWorktree, Want, Worktree};

pub use nit_api::worktrees::WorktreeCreate;

#[async_trait]
impl Procedure for WorktreeCreate {
    fn description() -> &'static str {
        "Makes a worktree of a repo on `branch`, tracked by nit, with no agent in it. Returns \
         at once with it `starting`; setup (the checkout, copied files, the repo's on_create) \
         carries on in the background, so use worktree_ls to see it reach `ready` or `failed`. \
         worker_spawn on the same branch later starts an agent in it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeInfo, ProcedureError> {
        let branch = Branch::parse(&self.branch)?;
        let place = RepoRef {
            repo: self.repo.as_deref(),
            path: self.path.as_deref(),
        };
        let repo = place.resolve_or_register(ctx).await?;
        let new = NewWorktree {
            repo: &repo,
            branch: &branch,
            base: self.base.as_deref(),
            issue: None,
        };
        let worktree = Worktree::create(&new, &ctx.state.db).await?;
        let made = WorktreeInfo::from(&worktree);
        tokio::spawn(worktree.set_up(Want::Worktree, ctx.state.clone()));
        Ok(made)
    }
}
