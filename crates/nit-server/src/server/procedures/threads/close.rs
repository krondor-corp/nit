//! `thread_close` — a thread is closed, resolved or ignored, by whoever
//! calls: you, or the agent of the thread's own worker.

use std::path::Path;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::{Outcome, ThreadInfo};
use nit_core::git::git;
use nit_core::names::CommitId;

use super::{answerable, info, mirror, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Caller, Ctx, Procedure, ProcedureError};
use crate::tasks::CompleteIssue;
use crate::threads::Thread;
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadClose;

#[async_trait]
impl Procedure for ThreadClose {
    fn description() -> &'static str {
        "Closes a thread, as whoever calls: `resolved` (dealt with) or `ignored` (not to be \
         acted on). The agent (only in its own worker's threads) must give a `reason`: what \
         it did, and for resolved the `commit` that did it when one did (a short id is fine); \
         or why it won't. For a worker in a profile's home, resolving its task completes the \
         Linear issue it is on, which ends the worker once it stops. A person may say why. A person reopens a closed thread by saying \
         something in it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        if self.commit.is_some() && self.outcome != Outcome::Resolved {
            return Err(ProcedureError::InvalidParams(
                "a commit names what resolved a thread: it is for `resolved` only".to_string(),
            ));
        }
        match ctx.caller {
            Caller::Person => {
                if self.commit.is_some() {
                    return Err(ProcedureError::InvalidParams(
                        "the commit that resolved a thread is the agent's to name".to_string(),
                    ));
                }
                thread
                    .close(self.outcome, self.reason.as_deref(), db)
                    .await?;
            }
            Caller::Agent(_) => {
                answerable(&thread, ctx)?;
                let Some(reason) = self.reason.as_deref().filter(|r| !r.trim().is_empty()) else {
                    return Err(ProcedureError::InvalidParams(
                        "say what you did (resolved) or why you won't (ignored), in `reason`"
                            .to_string(),
                    ));
                };
                let snapshot = snapshot_now(thread.worktree(), ctx).await;
                match self.outcome {
                    Outcome::Resolved => {
                        let commit = match &self.commit {
                            Some(raw) => Some(full_id(&thread, raw, ctx).await?),
                            None => None,
                        };
                        thread
                            .resolve(reason, commit.as_ref(), snapshot.as_ref(), db)
                            .await?
                    }
                    Outcome::Ignored => thread.ignore(reason, snapshot.as_ref(), db).await?,
                }
                mirror(&thread, ctx).await?;
                if self.outcome == Outcome::Resolved {
                    complete_issue(&thread, ctx).await?;
                }
            }
        }
        info(&thread, db).await
    }
}

/// A worker in a home has no PR to merge: its agent resolving its task is
/// what completes the issue it is on, if it is on one.
async fn complete_issue(thread: &Thread, ctx: &Ctx<'_>) -> Result<(), ProcedureError> {
    let (true, Some(worker)) = (thread.task(), thread.worktree()) else {
        return Ok(());
    };
    let Some(worker) = Worktree::find_by_id(worker, &ctx.state.db).await? else {
        return Ok(());
    };
    let (Some(_), Some(issue)) = (worker.home_of(), worker.issue()) else {
        return Ok(());
    };
    let move_it = CompleteIssue {
        repo: worker.repo().clone(),
        issue: issue.clone(),
        thread: thread.id(),
    };
    ctx.state
        .tasks
        .push(move_it)
        .await
        .map_err(ProcedureError::internal)
}

/// The full id of the commit `raw` names, in the thread's worktree.
async fn full_id(thread: &Thread, raw: &str, ctx: &Ctx<'_>) -> Result<CommitId, ProcedureError> {
    if let Ok(full) = CommitId::parse(raw) {
        return Ok(full);
    }
    let worktree = match thread.worktree() {
        Some(id) => Worktree::find_by_id(id, &ctx.state.db).await?,
        None => None,
    };
    let Some(dir) = worktree.and_then(|w| w.path().map(Path::to_path_buf)) else {
        return Err(ProcedureError::InvalidParams(format!(
            "commit: `{raw}` is not a full id, and the worktree is gone"
        )));
    };
    let raw = raw.to_string();
    ProcedureError::blocking(move || {
        let full = git(
            &dir,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{raw}^{{commit}}"),
            ],
        )
        .map_err(|_| ProcedureError::InvalidParams(format!("commit: no commit `{raw}` here")))?;
        Ok(CommitId::parse(&full)?)
    })
    .await
}
