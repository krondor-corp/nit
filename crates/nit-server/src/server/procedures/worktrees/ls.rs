//! `worktree_ls` — the worktrees nit tracks, and how each is doing.

use async_trait::async_trait;
use serde_json::Value;
use tokio::task::spawn_blocking;

use nit_api::workers::StepInfo;
use nit_api::worktrees::{CommitInfo, WorktreeInfo, WorktreeLsOutput};
use nit_core::checkout::{Checkout, Commit};

use crate::server::procedures::repos::RepoRef;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::steps::Step;
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeLs;

#[async_trait]
impl Procedure for WorktreeLs {
    fn description() -> &'static str {
        "Lists the worktrees nit tracks (one repo's with `repo`; only those with an agent, the \
         workers, with `agents`): each one's branch, state (starting, ready, running, failed, \
         exited), where it is, and for a worker its agent, what the agent last reported doing \
         (working, idle, waiting on a person), the last step it took, and its multiplexer \
         session. A failed one \
         carries the phase that failed and what was said. One with `home_of` is no worktree: \
         its worker sits in that profile's home, and `branch` is its name there."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        Worktree::observe_running(ctx.state).await?;
        let mut worktrees = if self.repo.is_none() && self.path.is_none() {
            Worktree::ls(db).await?
        } else {
            // A mistyped repo is an error, not an empty list.
            let place = RepoRef {
                repo: self.repo.as_deref(),
                path: self.path.as_deref(),
            };
            let repo = place.resolve(ctx).await?;
            Worktree::ls_by_repo(repo.name(), db).await?
        };
        if self.agents {
            worktrees.retain(Worktree::is_worker);
        }
        let mut listed = Vec::new();
        for worktree in &worktrees {
            let mut info = WorktreeInfo::from(worktree);
            if self.agents {
                info.last_commit = last_commit(worktree, ctx).await;
                info.step = Step::latest(worktree.id(), db)
                    .await
                    .map_err(ProcedureError::internal)?
                    .as_ref()
                    .map(StepInfo::from);
            }
            listed.push(info);
        }
        Ok(WorktreeLsOutput { worktrees: listed })
    }
}

/// What a worker's branch last added: shown with it, so read when
/// workers are listed. Nothing when it can't be read.
async fn last_commit(worktree: &Worktree, ctx: &Ctx<'_>) -> Option<CommitInfo> {
    if worktree.home_of().is_some() {
        return None;
    }
    let dir = worktree.path()?.to_path_buf();
    let root = worktree.repo_path().to_path_buf();
    let base = worktree.asked_base(ctx.state).await;
    let read = spawn_blocking(move || {
        let base = Checkout::discover(&root).ok()?.base(base.as_deref());
        Commit::last_since(&dir, &base).ok()?
    })
    .await
    .ok()??;
    Some(CommitInfo {
        id: read.id,
        at: read.at,
        subject: read.subject,
    })
}
