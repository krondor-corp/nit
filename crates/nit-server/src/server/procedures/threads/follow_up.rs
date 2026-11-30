//! `thread_follow_up` — you say more in a thread.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::{Author, ThreadInfo};

use super::{anchor, deliver, info, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::{Anchor, Said, Thread};
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadFollowUp;

#[async_trait]
impl Procedure for ThreadFollowUp {
    fn description() -> &'static str {
        "Says more in a thread, in whatever state it is: it goes back to the agent, delivered \
         when it next stops. It may quote `lines` of a file as they were in a `snapshot`, to \
         be about code without starting a thread of its own. On a closed thread this reopens \
         it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        let on = match (&self.path, thread.worktree()) {
            (None, _) => None,
            (Some(_), None) => {
                return Err(ProcedureError::failed(
                    "the thread's worktree is gone: there is no code to quote",
                ))
            }
            (Some(_), Some(id)) => {
                let worktree = Worktree::find_by_id(id, db).await?.ok_or_else(|| {
                    ProcedureError::failed(
                        "the thread's worktree is gone: there is no code to quote",
                    )
                })?;
                Some(anchor(self.path, self.lines, self.snapshot.as_deref(), &worktree).await?)
            }
        };
        let snapshot = snapshot_now(thread.worktree(), ctx).await;
        let said = Said {
            author: Author::You,
            body: &self.body,
            snapshot: snapshot.as_ref(),
            on: on.as_ref().filter(|on| !matches!(on, Anchor::Worker)),
        };
        thread.follow_up(&said, db).await?;
        if let Some(worktree) = thread.worktree() {
            deliver(worktree, ctx).await?;
        }
        info(&thread, db).await
    }
}
