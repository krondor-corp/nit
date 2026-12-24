//! `worker_look` — look at a worker's PR on GitHub now.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerLooked;
use nit_core::names::{Branch, RepoName};

use crate::prs::Watch;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::workers::WorkerLook;

#[async_trait]
impl Procedure for WorkerLook {
    fn description() -> &'static str {
        "Looks at a worker's PR on GitHub now rather than at the next minute: finds it, records \
         it, and brings its agent the review threads, comments, failing checks and conflicts \
         that are new."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerLooked, ProcedureError> {
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worker = Worktree::tracked(&repo, &branch, &ctx.state.db).await?;
        // What its home's own checkout has on GitHub, if it is one, is not
        // this worker's.
        if worker.home_of().is_some() {
            return Err(ProcedureError::Failed(format!(
                "`{branch}` works in a profile's home, where there are no branches: it has no PR"
            )));
        }
        let watched = Watch::look_one(worker, ctx.state)
            .await
            .map_err(ProcedureError::failed)?;
        if let Some(failed) = watched.failed.first() {
            return Err(ProcedureError::failed(failed));
        }
        Ok(WorkerLooked {
            found: watched.found > 0,
            threads: watched.threads,
            comments: watched.comments,
            reports: watched.reports,
            merged: watched.merged > 0,
        })
    }
}
