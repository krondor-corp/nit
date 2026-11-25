//! Thread procedures. Yours: start one (`thread_comment`), say more or
//! reopen it (`thread_follow_up`), close it, mark it read, list them, and
//! the inbox. The agent's, offered over MCP: read one (`thread_get`) and
//! answer it (`thread_reply`, `thread_resolve`, `thread_ignore`,
//! `thread_escalate`).

pub mod close;
pub mod comment;
pub mod escalate;
pub mod follow_up;
pub mod get;
pub mod ignore;
pub mod inbox;
pub mod ls;
pub mod read;
pub mod reply;
pub mod resolve;

use uuid::Uuid;

use nit_api::threads::{Lines, MessageInfo, ThreadInfo};

use super::{timestamp, Caller, Ctx, ProcedureError};
use crate::database::Database;
use crate::tasks::DeliverThreads;
use crate::threads::{DeliveryError, ReviewError, Thread, ThreadError};

impl From<ThreadError> for ProcedureError {
    fn from(e: ThreadError) -> Self {
        match e {
            ThreadError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
    }
}

impl From<ReviewError> for ProcedureError {
    fn from(e: ReviewError) -> Self {
        match e {
            ReviewError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
    }
}

impl From<DeliveryError> for ProcedureError {
    fn from(e: DeliveryError) -> Self {
        ProcedureError::failed(e)
    }
}

/// Whether the caller may answer `thread`: an agent answers only its own
/// worker's threads, and one in a session nit didn't start answers none.
fn answerable(thread: &Thread, ctx: &Ctx<'_>) -> Result<(), ProcedureError> {
    match ctx.caller {
        Caller::Person => Ok(()),
        Caller::Agent(Some(worker)) if thread.worktree() == Some(worker) => Ok(()),
        Caller::Agent(Some(_)) => Err(ProcedureError::Failed(format!(
            "thread {} is another worker's: answer only the threads you were given",
            thread.id()
        ))),
        Caller::Agent(None) => Err(ProcedureError::Failed(
            "this session is not a nit worker's: it can read threads, not answer them".to_string(),
        )),
    }
}

/// A thread's id, as the caller gave it.
fn thread_id(raw: &str) -> Result<Uuid, ProcedureError> {
    Uuid::parse_str(raw)
        .map_err(|_| ProcedureError::InvalidParams(format!("thread: `{raw}` is not an id")))
}

/// A thread, with everything said in it.
pub(super) async fn info(thread: &Thread, db: &Database) -> Result<ThreadInfo, ProcedureError> {
    let messages = thread
        .messages(db)
        .await?
        .iter()
        .map(|message| MessageInfo {
            author: message.author(),
            body: message.body().to_string(),
            created_at: timestamp(&message.created_at()),
        })
        .collect();
    Ok(ThreadInfo {
        id: thread.id().to_string(),
        repo: thread.repo().to_string(),
        branch: thread.branch().to_string(),
        worktree: thread.worktree().map(|id| id.to_string()),
        review: thread.review().map(|id| id.to_string()),
        path: thread.path().map(str::to_string),
        lines: thread.lines().map(|(start, end)| Lines { start, end }),
        snapshot: thread.snapshot().map(ToString::to_string),
        quote: thread.quote().map(str::to_string),
        state: thread.state(),
        addressed_by: thread.addressed_by().map(ToString::to_string),
        unread: thread.unread(),
        messages,
        created_at: timestamp(&thread.created_at()),
        updated_at: timestamp(&thread.updated_at()),
    })
}

/// Have whatever is waiting for a worker delivered, by a job: now if its
/// agent can take it, else when it stops.
pub(super) async fn deliver(worktree: Uuid, ctx: &Ctx<'_>) -> Result<(), ProcedureError> {
    ctx.state
        .tasks
        .push(DeliverThreads { worktree })
        .await
        .map_err(ProcedureError::internal)
}
