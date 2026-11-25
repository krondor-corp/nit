//! `thread_close` — you close a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadInfo;

use super::{info, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadClose;

#[async_trait]
impl Procedure for ThreadClose {
    fn description() -> &'static str {
        "Closes a thread yourself, as resolved or ignored, saying why if you want it said."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        thread
            .close(self.outcome, self.reason.as_deref(), db)
            .await?;
        info(&thread, db).await
    }
}
