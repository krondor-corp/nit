//! `worker_send` — say something to a worker's agent: the next message
//! in its task thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::Author;
use nit_api::workers::WorkerSendOutput;
use nit_core::names::{Branch, RepoName};

use crate::server::procedures::threads::{deliver, snapshot_now};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::{Said, Thread};
use crate::worktrees::Worktree;

pub use nit_api::workers::WorkerSend;

#[async_trait]
impl Procedure for WorkerSend {
    fn description() -> &'static str {
        "Says `text` to a worker's agent: the next message in its task thread (opened when it \
         was spawned), delivered as any thread is: typed in if the agent is idle, when it \
         stops if it is working, or by resuming its session if that ended. It answers there."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerSendOutput, ProcedureError> {
        let db = &ctx.state.db;
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worker = Worktree::tracked(&repo, &branch, db).await?;
        let Some(mut task) = Thread::task_of(worker.id(), db).await? else {
            return Err(ProcedureError::Failed(format!(
                "`{branch}` has no task thread to say it in: it was started without a prompt"
            )));
        };
        let snapshot = snapshot_now(Some(worker.id()), ctx).await;
        let said = Said {
            snapshot: snapshot.as_ref(),
            ..Said::just(Author::You, &self.text)
        };
        task.follow_up(&said, db).await?;
        deliver(worker.id(), ctx).await?;
        Ok(WorkerSendOutput {
            thread: task.id().to_string(),
        })
    }
}
