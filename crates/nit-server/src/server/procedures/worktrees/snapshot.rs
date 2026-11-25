//! `worktree_snapshot` — a worktree as it is now, and its diff.

use std::path::Path;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeSnapshotOutput;
use nit_core::checkout::{Checkout, Snapshot};
use nit_core::names::{Branch, CommitId, RepoName};

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeSnapshot;

#[async_trait]
impl Procedure for WorktreeSnapshot {
    fn description() -> &'static str {
        "Snapshots a worktree as it is now, uncommitted and new files included, without \
         touching it, and gives its unified diff: from where it forked from its base, or since \
         an earlier snapshot (`since`). Line comments are written against a snapshot."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeSnapshotOutput, ProcedureError> {
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let since = self.since.as_deref().map(CommitId::parse).transpose()?;
        let worktree = Worktree::tracked(&repo, &branch, &ctx.state.db).await?;
        let Some(dir) = worktree.path().map(Path::to_path_buf) else {
            return Err(ProcedureError::failed(format!(
                "there is no worktree for `{branch}` to snapshot yet"
            )));
        };
        let root = worktree.repo_path().to_path_buf();
        let base = worktree.base().map(str::to_string);
        let owner = worktree.id().to_string();
        ProcedureError::blocking(move || {
            let now = Snapshot::take(&dir, &owner).map_err(ProcedureError::failed)?;
            let (from, diff) = match since {
                Some(earlier) => {
                    let diff = Snapshot::of(earlier.clone())
                        .diff_to(&dir, &now)
                        .map_err(ProcedureError::failed)?;
                    (earlier.to_string(), diff)
                }
                None => {
                    let base = match base {
                        Some(base) => base,
                        None => Checkout::discover(&root)
                            .map_err(ProcedureError::failed)?
                            .default_base(),
                    };
                    let diff = now.diff_from(&dir, &base).map_err(ProcedureError::failed)?;
                    (base, diff)
                }
            };
            Ok(WorktreeSnapshotOutput {
                snapshot: now.commit().to_string(),
                from,
                diff,
            })
        })
        .await
    }
}
