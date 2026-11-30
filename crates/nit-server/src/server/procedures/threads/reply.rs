//! `thread_reply` — the agent says something in a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{answerable, info, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadReply;

#[async_trait]
impl Procedure for ThreadReply {
    fn description() -> &'static str {
        "Answers a thread you were given, or asks something back. It then waits on the person. \
         Use thread_resolve instead when you have dealt with it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        answerable(&thread, ctx)?;
        let snapshot = snapshot_now(thread.worktree(), ctx).await;
        thread.reply(&self.body, snapshot.as_ref(), db).await?;
        info(&thread, db).await
    }
}
