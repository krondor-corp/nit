//! `worktree_create` — make a worktree nit tracks, with no agent in it.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeInfo;

use super::info;
use crate::server::procedures::repos::resolve;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::spawn::{run, Want};
use crate::worktrees::{NewWorktree, Worktree};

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
        let repo = resolve(ctx, self.repo.as_deref(), self.path.as_deref(), true).await?;
        let worktree = Worktree::create(
            &ctx.state.db,
            &NewWorktree {
                repo: &repo,
                branch: &self.branch,
                base: self.base.as_deref(),
                issue: None,
            },
        )
        .await?;
        let made = info(&worktree);
        tokio::spawn(run(ctx.state.clone(), worktree, Want::Worktree));
        Ok(made)
    }
}
