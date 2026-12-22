//! `worker_open` — how to open a worker's session.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerOpenOutput;
use nit_api::worktrees::WorktreeState;
use nit_core::names::{Branch, RepoName};

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::workers::WorkerOpen;

#[async_trait]
impl Procedure for WorkerOpen {
    fn description() -> &'static str {
        "Says how to open a running worker's session: the command to run on this machine, and \
         whether it holds the terminal it runs in. Opens nothing itself."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerOpenOutput, ProcedureError> {
        let db = &ctx.state.db;
        let mux = ctx.state.mux.as_ref();
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let mut worker = Worktree::tracked(&repo, &branch, db).await?;
        worker.observe(ctx.state).await;
        let session = match (worker.state(), worker.session()) {
            (WorktreeState::Running, Some(session)) if worker.mux() == Some(mux.name()) => session,
            (state, _) => {
                return Err(ProcedureError::Failed(format!(
                    "`{branch}` has no session to open: it is {state}"
                )))
            }
        };
        let opening = mux
            .open(session, self.in_tmux)
            .await
            .map_err(ProcedureError::failed)?;
        Ok(WorkerOpenOutput {
            command: opening.command,
            takes_terminal: opening.takes_terminal,
        })
    }
}
