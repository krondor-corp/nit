//! `thread_resolve` — the agent says a thread is done.

use async_trait::async_trait;
use serde_json::Value;

use std::path::Path;

use nit_api::threads::ThreadInfo;
use nit_core::git::git;
use nit_core::names::CommitId;

use super::{answerable, info, snapshot_now, thread_id};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadResolve;

#[async_trait]
impl Procedure for ThreadResolve {
    fn description() -> &'static str {
        "Says a thread you were given is dealt with: what you did, and the commit that did it \
         when one did (a short id is fine)."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let mut thread = Thread::named(thread_id(&self.thread)?, db).await?;
        answerable(&thread, ctx)?;
        let commit = match &self.commit {
            Some(raw) => Some(full_id(&thread, raw, ctx).await?),
            None => None,
        };
        let snapshot = snapshot_now(thread.worktree(), ctx).await;
        thread
            .resolve(&self.how, commit.as_ref(), snapshot.as_ref(), db)
            .await?;
        info(&thread, db).await
    }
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
