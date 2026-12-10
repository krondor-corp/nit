//! `worker_report` — an agent's hook saying what it is doing.

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use nit_api::workers::WorkerReportOutput;
use nit_api::worktrees::Activity;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Delivery;
use crate::worktrees::{Worktree, WorktreeError};

pub use nit_api::workers::WorkerReport;

#[async_trait]
impl Procedure for WorkerReport {
    fn description() -> &'static str {
        "Records what a worker's agent is doing: working, idle, or waiting on a person. Called \
         by the agent's hooks (`nit hook`), not by hand. When the agent is stopping (`idle`) \
         and has threads it was given and has not answered, or threads are waiting for it, \
         `hold` says what it is to do first, and the hook keeps it going. A harness that gives \
         its sessions their ids says the `session` the hook ran in, and the worker is resumed \
         by it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerReportOutput, ProcedureError> {
        let db = &ctx.state.db;
        let id = Uuid::parse_str(&self.worker).map_err(|_| {
            ProcedureError::InvalidParams(format!("worker: `{}` is not an id", self.worker))
        })?;
        let session = match &self.session {
            Some(session) => Some(Uuid::parse_str(session).map_err(|_| {
                ProcedureError::InvalidParams(format!("session: `{session}` is not an id"))
            })?),
            None => None,
        };
        let mut worker = Worktree::find_by_id(id, db)
            .await?
            .ok_or(WorktreeError::UnknownId(id))?;
        // An agent that is stopping is kept going while it has threads to
        // answer or take up: it is working, not idle.
        let hold = match self.activity {
            Activity::Idle => Delivery::at_stop(&mut worker, ctx.state).await?,
            _ => None,
        };
        let activity = match hold {
            Some(_) => Activity::Working,
            None => self.activity,
        };
        worker.report(activity, session, db).await?;
        Ok(WorkerReportOutput { activity, hold })
    }
}
