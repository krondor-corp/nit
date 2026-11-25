//! `thread_follow_up` — you say more in a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{deliver, info, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadFollowUp;

#[async_trait]
impl Procedure for ThreadFollowUp {
    fn description() -> &'static str {
        "Says more in a thread, in whatever state it is: it goes back to the agent, delivered \\
         when it next stops. On a closed thread this reopens it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        thread.follow_up(&self.body, db).await?;
        if let Some(worktree) = thread.worktree() {
            deliver(worktree, ctx).await?;
        }
        info(&thread, db).await
    }
}
