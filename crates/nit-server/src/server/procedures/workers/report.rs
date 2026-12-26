//! `worker_report` — an agent's hook saying what it is doing, and what it
//! did.

use std::time::Instant;

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use nit_api::workers::WorkerReportOutput;
use nit_api::worktrees::Activity;

use crate::server::procedures::threads::deliver;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::steps::{Secrets, Step, Transcript};
use crate::threads::Delivery;
use crate::worktrees::{Heard, Worktree, WorktreeError};

pub use nit_api::workers::WorkerReport;

#[async_trait]
impl Procedure for WorkerReport {
    fn description() -> &'static str {
        "Records what a worker's agent is doing (working, idle, or waiting on a person) and the \
         step it took, if one: a prompt, a tool call, a stop. What the agent said is read \
         from the session's `transcript`, when its harness keeps one nit reads. Called by the agent's hooks (`nit \
         hook`), not by hand. When the agent is stopping (`idle`) and has threads it was given \
         and has not answered, or threads are waiting for it, `hold` says what it is to do \
         first, and the hook keeps it going. What a `subagent` of the agent's reports changes what \
         the worker is doing only while it waits on a person. A harness that gives its sessions their ids says \
         the `session` the hook ran in, and the worker is resumed by it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerReportOutput, ProcedureError> {
        let started = Instant::now();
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
        // What is new in its transcript (what the agent said) is kept
        // before the step the hook reports, so they are kept in the order
        // they were done. A hook and the transcript both tell of a tool
        // call: one at a time, so it is kept once.
        if self.step.is_some() || self.transcript.is_some() || worker.transcript().is_some() {
            let _reading = ctx.state.reading.hold(worker.id()).await;
            let secrets = Secrets::known(&worker, ctx.state).await;
            Transcript::follow(&mut worker, self.transcript.as_deref(), &secrets, ctx.state).await;
            if let Some(step) = &self.step {
                Step::record(&worker, step, &secrets, db)
                    .await
                    .map_err(ProcedureError::internal)?;
            }
        }
        // An agent that is stopping is kept going while it has threads to
        // answer or take up: it is working, not idle.
        let hold = match self.activity {
            Some(Activity::Idle) => Delivery::at_stop(&mut worker, ctx.state).await?,
            _ => None,
        };
        let activity = match hold {
            Some(_) => Some(Activity::Working),
            None => self.activity,
        };
        let was = worker.activity();
        let heard = Heard {
            activity,
            subagent: self.subagent.as_deref(),
            background: self.background.as_deref(),
        };
        worker.report(&heard, session, db).await?;
        // A subagent's prompt was answered with the agent out of its turn:
        // it has no stop coming to be given what arrived meanwhile.
        let idle = Some(Activity::Idle);
        if self.subagent.is_some() && was != idle && worker.activity() == idle {
            deliver(worker.id(), ctx).await?;
        }
        // A tool waits for its PreToolUse hook, so what a report costs is
        // what every tool call is slowed by: logged, to be seen.
        tracing::info!(
            worker = %worker.branch(),
            activity = activity.map(Activity::as_str).unwrap_or("-"),
            subagent = self.subagent.as_deref().unwrap_or("-"),
            step = self.step.as_ref().map(|s| s.kind.as_str()).unwrap_or("-"),
            status = self
                .step
                .as_ref()
                .and_then(|s| s.status)
                .map(|s| s.as_str())
                .unwrap_or("-"),
            ms = started.elapsed().as_secs_f64() * 1000.0,
            "worker report"
        );
        Ok(WorkerReportOutput {
            activity: worker.activity(),
            hold,
        })
    }
}
