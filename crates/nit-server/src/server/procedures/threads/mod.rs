//! Thread procedures. Yours: start one (`thread_comment`), mark it seen,
//! list them, and the inbox. Both yours and the agent's, by who calls:
//! read one (`thread_get`), say something in it (`thread_say`), close it
//! (`thread_close`). The agent's come over MCP.

pub mod close;
pub mod comment;
pub mod get;
pub mod inbox;
pub mod ls;
pub mod say;
pub mod seen;

use std::path::Path;

use uuid::Uuid;

use nit_api::reviews::ReviewState;
use nit_api::threads::{EventInfo, Lines, MessageInfo, Source, ThreadInfo, ThreadState};
use nit_core::checkout::Snapshot;
use nit_core::names::CommitId;

use super::{timestamp, Caller, Ctx, ProcedureError};
use crate::database::Database;
use crate::tasks::{DeliverThreads, SendOutbox, SendTelegram};
use crate::threads::{Anchor, DeliveryError, Review, ReviewError, Thread, ThreadError};
use crate::worktrees::Worktree;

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

/// A snapshot of `worktree` as it is now, for a message said in it: what
/// changed between two messages is the diff between theirs. None when
/// there is no worktree or it can't be taken; a message is never refused
/// for want of one.
pub(crate) async fn snapshot_now(worktree: Option<Uuid>, ctx: &Ctx<'_>) -> Option<CommitId> {
    let worktree = Worktree::find_by_id(worktree?, &ctx.state.db)
        .await
        .ok()??;
    // A standing worker's home is no checkout: there is nothing to
    // snapshot it into.
    if worktree.standing_for().is_some() {
        return None;
    }
    let dir = worktree.path()?.to_path_buf();
    let owner = worktree.id().to_string();
    let taken = ProcedureError::blocking(move || {
        Snapshot::take(&dir, &owner).map_err(ProcedureError::failed)
    })
    .await;
    match taken {
        Ok(snapshot) => Some(snapshot.commit().clone()),
        Err(e) => {
            tracing::warn!("no snapshot for a message in {}: {e}", worktree.branch());
            None
        }
    }
}

/// What a message is on: the worker (no `path`), a file, or `lines` of a
/// file as they were in a `snapshot`, which are quoted, so it reads the
/// same whatever happens to the branch.
async fn anchor(
    path: Option<String>,
    lines: Option<Lines>,
    snapshot: Option<&str>,
    worktree: &Worktree,
) -> Result<Anchor, ProcedureError> {
    let Some(path) = path else {
        if lines.is_some() {
            return Err(ProcedureError::InvalidParams(
                "lines need the `path` of the file they are in".to_string(),
            ));
        }
        return Ok(Anchor::Worker);
    };
    if Path::new(&path).is_absolute() || path.split('/').any(|part| part == "..") {
        return Err(ProcedureError::InvalidParams(format!(
            "path: `{path}` is not a path inside the worktree"
        )));
    }
    let Some(lines) = lines else {
        return Ok(Anchor::File { path });
    };
    let Some(raw) = snapshot else {
        return Err(ProcedureError::InvalidParams(
            "lines need the `snapshot` they are of: the `to` of a worktree_diff".to_string(),
        ));
    };
    let snapshot = CommitId::parse(raw)?;
    let Some(dir) = worktree.path().map(Path::to_path_buf) else {
        return Err(ProcedureError::failed(
            "the worktree is not there to read lines from",
        ));
    };
    let (of, file) = (snapshot.clone(), path.clone());
    let quote = ProcedureError::blocking(move || {
        Snapshot::of(of)
            .lines(&dir, &file, lines.start, lines.end)
            .map_err(ProcedureError::failed)
    })
    .await?
    .ok_or_else(|| {
        ProcedureError::InvalidParams(format!(
            "lines {}-{} of `{path}` are not in snapshot {snapshot}",
            lines.start, lines.end
        ))
    })?;
    Ok(Anchor::Lines {
        path,
        start: lines.start,
        end: lines.end,
        snapshot,
        quote,
    })
}

/// What the agent said in a thread from GitHub or Telegram is in the
/// outbox: have it sent now, rather than at the next minute.
pub(crate) async fn mirror(thread: &Thread, ctx: &Ctx<'_>) -> Result<(), ProcedureError> {
    let tasks = &ctx.state.tasks;
    match thread.source() {
        Source::Github => tasks.push(SendOutbox {}).await,
        Source::Telegram => tasks.push(SendTelegram {}).await,
        Source::Nit => Ok(()),
    }
    .map_err(ProcedureError::internal)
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
            author_name: message.author_name().map(str::to_string),
            body: message.body().to_string(),
            snapshot: message.snapshot().map(str::to_string),
            path: message.path().map(str::to_string),
            lines: message.lines().map(|(start, end)| Lines { start, end }),
            quote: message.quote().map(str::to_string),
            created_at: timestamp(&message.created_at()),
        })
        .collect();
    // Waiting in a review you have not sent: not to be delivered yet.
    let held = match thread.review() {
        Some(review) if thread.state() == ThreadState::Pending => {
            Review::named(review, db).await?.state() == ReviewState::Open
        }
        _ => false,
    };
    let history = thread
        .history(db)
        .await?
        .iter()
        .map(|event| EventInfo {
            from: event.from(),
            to: event.to(),
            by: event.actor(),
            by_name: event.actor_name().map(str::to_string),
            at: timestamp(&event.at()),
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
        task: thread.task(),
        source: thread.source(),
        held,
        agent_read_at: thread.agent_read_at().map(|at| timestamp(&at)),
        messages,
        history,
        created_at: timestamp(&thread.created_at()),
        updated_at: timestamp(&thread.updated_at()),
    })
}

/// Have whatever is waiting for a worker delivered, by a job: now if its
/// agent can take it, else when it stops.
pub(crate) async fn deliver(worktree: Uuid, ctx: &Ctx<'_>) -> Result<(), ProcedureError> {
    ctx.state
        .tasks
        .push(DeliverThreads { worktree })
        .await
        .map_err(ProcedureError::internal)
}
