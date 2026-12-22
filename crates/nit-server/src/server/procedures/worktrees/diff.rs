//! `worktree_diff` — what changed between two snapshots of a worktree,
//! or from its base to one: between two messages of a thread, say.

use std::path::Path;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeDiffOutput;
use nit_core::checkout::{Checkout, Snapshot};
use nit_core::names::{Branch, CommitId, RepoName};

use crate::repos::RepoError;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeDiff;

#[async_trait]
impl Procedure for WorktreeDiff {
    fn description() -> &'static str {
        "Gives a worktree's unified diff: from `from` (a snapshot; omit for where its branch \
         forked from its base) to `to` (a later snapshot; omit for the worktree as it is now, \
         snapshotted without touching it, uncommitted work included). The output's `to` is \
         what a comment on lines is written against. A thread's messages each have a \
         snapshot: the diff between two is what changed between them."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeDiffOutput, ProcedureError> {
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let from = self.from.as_deref().map(CommitId::parse).transpose()?;
        let to = self.to.as_deref().map(CommitId::parse).transpose()?;
        let worktree = Worktree::tracked(&repo, &branch, &ctx.state.db).await?;
        if worktree.standing_for().is_some() {
            return Err(RepoError::Home(repo).into());
        }
        let Some(dir) = worktree.path().map(Path::to_path_buf) else {
            return Err(ProcedureError::failed(format!(
                "there is no worktree for `{branch}` to diff"
            )));
        };
        let root = worktree.repo_path().to_path_buf();
        let base = worktree.asked_base(ctx.state).await;
        let owner = worktree.id().to_string();
        ProcedureError::blocking(move || {
            let later = match to {
                Some(to) => Snapshot::of(to),
                None => Snapshot::take(&dir, &owner).map_err(ProcedureError::failed)?,
            };
            let (from, diff) = match from {
                Some(earlier) => {
                    let diff = Snapshot::of(earlier.clone())
                        .diff_to(&dir, &later)
                        .map_err(ProcedureError::failed)?;
                    (earlier.to_string(), diff)
                }
                None => {
                    let base = Checkout::discover(&root)
                        .map_err(ProcedureError::failed)?
                        .base(base.as_deref());
                    let diff = later
                        .diff_from(&dir, &base)
                        .map_err(ProcedureError::failed)?;
                    (base, diff)
                }
            };
            Ok(WorktreeDiffOutput {
                from,
                to: later.commit().to_string(),
                diff,
            })
        })
        .await
    }
}
