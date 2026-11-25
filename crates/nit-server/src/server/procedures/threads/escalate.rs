//! `thread_escalate` — the agent hands a thread to the person.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::Author;
use nit_api::threads::ThreadInfo;

use super::{answerable, info, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadEscalate;

#[async_trait]
impl Procedure for ThreadEscalate {
    fn description() -> &'static str {
        "Hands a thread you were given to the person to decide, with a note on what is needed: \
         when it is not yours to settle."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        answerable(&thread, ctx)?;
        thread.escalate(Author::Agent, &self.note, db).await?;
        info(&thread, db).await
    }
}
