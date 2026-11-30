//! `thread_get` — read a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{info, thread_id};
use crate::server::procedures::{input_schema_of, Caller, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadGet;

#[async_trait]
impl Procedure for ThreadGet {
    fn description() -> &'static str {
        "Reads a thread you were given: what it is on (the worker, a file, or lines of a file, \
         quoted as they were when it was written), and everything said in it, in order. \
         Answer it with thread_reply, thread_resolve, thread_ignore or thread_escalate."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        // Its own agent reading it is what says it is on it.
        if let Caller::Agent(Some(worker)) = ctx.caller {
            if thread.worktree() == Some(worker) {
                thread.read_by_agent(db).await?;
            }
        }
        info(&thread, db).await
    }
}
