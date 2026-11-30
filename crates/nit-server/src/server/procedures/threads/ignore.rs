//! `thread_ignore` — the agent will not act on a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{answerable, info, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadIgnore;

#[async_trait]
impl Procedure for ThreadIgnore {
    fn description() -> &'static str {
        "Says you will not act on a thread you were given, and why: a check that failed for a \
         reason that is not your change (flaky, or broken elsewhere), say. The person can \
         reopen it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        answerable(&thread, ctx)?;
        let snapshot = snapshot_now(thread.worktree(), ctx).await;
        thread.ignore(&self.why, snapshot.as_ref(), db).await?;
        info(&thread, db).await
    }
}
