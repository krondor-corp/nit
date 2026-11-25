//! `thread_read` — you have seen a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{info, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadRead;

#[async_trait]
impl Procedure for ThreadRead {
    fn description() -> &'static str {
        "Marks a thread read: it leaves the inbox until something new happens in it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        thread.mark_read(db).await?;
        info(&thread, db).await
    }
}
