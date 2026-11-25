//! `inbox` — what is waiting on you.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::InboxOutput;
use nit_api::worktrees::{WorktreeInfo, WorktreeState};

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;
use crate::worktrees::Worktree;

pub use nit_api::threads::Inbox;

#[async_trait]
impl Procedure for Inbox {
    fn description() -> &'static str {
        "What is waiting on the person: threads with something they have not seen (answers, \\
         escalations, things an agent ignored), and workers whose session ended or failed."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<InboxOutput, ProcedureError> {
        let db = &ctx.state.db;
        let mut threads = Vec::new();
        for thread in &Thread::ls_unread(db).await? {
            threads.push(info(thread, db).await?);
        }
        let mut stopped = Vec::new();
        for mut worktree in Worktree::ls(db).await? {
            worktree.observe(ctx.state.mux.as_ref(), db).await;
            if matches!(
                worktree.state(),
                WorktreeState::Exited | WorktreeState::Failed
            ) {
                stopped.push(WorktreeInfo::from(&worktree));
            }
        }
        Ok(InboxOutput { threads, stopped })
    }
}
