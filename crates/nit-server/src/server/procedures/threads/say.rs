//! `thread_say` — the next message in a thread, by whoever calls: you, or
//! the agent of the thread's own worker.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::{Author, ThreadInfo};

use super::{anchor, answerable, deliver, info, mirror, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Caller, Ctx, Procedure, ProcedureError};
use crate::threads::{Anchor, Said, Thread};
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadSay;

#[async_trait]
impl Procedure for ThreadSay {
    fn description() -> &'static str {
        "Says the next message in a thread, as whoever calls. From the agent (only in its own \
         worker's threads): an answer, or a question back; the thread then waits on the \
         person. From a person: it goes to the agent, delivered when it next stops (or typed \
         in if it is idle), and reopens a closed thread. It may quote `lines` of a file as \
         they were in a `snapshot`, to be about code without starting a thread of its own."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        let author = match ctx.caller {
            Caller::Person => Author::You,
            Caller::Agent(_) => {
                answerable(&thread, ctx)?;
                Author::Agent
            }
        };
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
            snapshot: snapshot.as_ref(),
            on: on.as_ref().filter(|on| !matches!(on, Anchor::Worker)),
            ..Said::just(author, &self.body)
        };
        match author {
            Author::Agent => {
                thread.answer(&said, db).await?;
                mirror(&thread, ctx).await?;
            }
            _ => {
                thread.follow_up(&said, db).await?;
                if let Some(worktree) = thread.worktree() {
                    deliver(worktree, ctx).await?;
                }
            }
        }
        info(&thread, db).await
    }
}
