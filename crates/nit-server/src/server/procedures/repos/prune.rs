//! `repo_prune` — let go of the snapshots of a repo's workers that are
//! gone.

use std::collections::HashSet;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::RepoPruneOutput;
use nit_core::checkout::Snapshot;
use nit_core::names::RepoName;

use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::repos::RepoPrune;

#[async_trait]
impl Procedure for RepoPrune {
    fn description() -> &'static str {
        "Lets go of the snapshots kept for a repo's removed workers (git refs under \
         refs/nit/snapshots/, so git can collect them). Their threads keep the text they \
         quote, but no longer show what changed by each message. Workers still here keep \
         theirs. With `dry_run`, says what would go and changes nothing."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoPruneOutput, ProcedureError> {
        let db = &ctx.state.db;
        let name = RepoName::parse(&self.repo)?;
        let repo = Repo::checkout_named(&name, db).await?;
        let here: HashSet<String> = Worktree::ls_by_repo(&name, db)
            .await?
            .iter()
            .map(|worktree| worktree.id().to_string())
            .collect();
        let root = repo.path().to_path_buf();
        let dry_run = self.dry_run;
        let (workers, snapshots, kept) = ProcedureError::blocking(move || {
            let owners = Snapshot::owners(&root).map_err(ProcedureError::failed)?;
            let (mut workers, mut snapshots, mut kept) = (0, 0, 0);
            for (owner, count) in owners {
                if here.contains(&owner) {
                    kept += count;
                    continue;
                }
                if !dry_run {
                    Snapshot::forget(&root, &owner).map_err(ProcedureError::failed)?;
                }
                workers += 1;
                snapshots += count;
            }
            Ok((workers, snapshots, kept))
        })
        .await?;
        Ok(RepoPruneOutput {
            repo: name.to_string(),
            workers,
            snapshots,
            kept,
            dry_run,
        })
    }
}
