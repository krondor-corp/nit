//! `thread_comment` — you start a thread for a worker.

use async_trait::async_trait;
use serde_json::Value;

use std::path::Path;

use nit_api::threads::Author;
use nit_api::threads::ThreadInfo;
use nit_core::checkout::Snapshot;
use nit_core::names::{Branch, CommitId, RepoName};

use super::{deliver, info};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::{Anchor, NewThread, Review, Thread};
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadComment;

#[async_trait]
impl Procedure for ThreadComment {
    fn description() -> &'static str {
        "Starts a thread for a worker: on the worker (no `path`), on a file, or on `lines` of a \\
         file as they were in a `snapshot` (from worktree_snapshot), which are quoted. It is \\
         delivered when the agent next stops, or held in the worker's open review until that \\
         is sent."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadInfo, ProcedureError> {
        let db = &ctx.state.db;
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worktree = Worktree::tracked(&repo, &branch, db).await?;
        let anchor = anchor(&self, &worktree).await?;
        let review = Review::find_open(worktree.id(), db).await?;
        let new = NewThread {
            worktree: &worktree,
            review: review.as_ref(),
            anchor,
            author: Author::You,
            body: &self.body,
        };
        let thread = Thread::create(&new, db).await?;
        if review.is_none() {
            deliver(worktree.id(), ctx).await?;
        }
        info(&thread, db).await
    }
}

/// What the thread is on. Lines are quoted from the snapshot they are of,
/// so the thread reads the same whatever happens to the branch.
async fn anchor(comment: &ThreadComment, worktree: &Worktree) -> Result<Anchor, ProcedureError> {
    let Some(path) = comment.path.clone() else {
        if comment.lines.is_some() {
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
    let Some(lines) = comment.lines else {
        return Ok(Anchor::File { path });
    };
    let Some(raw) = &comment.snapshot else {
        return Err(ProcedureError::InvalidParams(
            "lines need the `snapshot` they are of: take one with worktree_snapshot".to_string(),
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
