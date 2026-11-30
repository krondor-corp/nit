//! `thread_comment` — you start a thread for a worker.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::Author;
use nit_api::threads::ThreadInfo;
use nit_core::names::{Branch, RepoName};

use super::{anchor, deliver, info, snapshot_now};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::{Anchor, NewThread, Review, Thread};
use crate::worktrees::Worktree;

pub use nit_api::threads::ThreadComment;

#[async_trait]
impl Procedure for ThreadComment {
    fn description() -> &'static str {
        "Starts a thread for a worker: on the worker (no `path`), on a file, or on `lines` of a \
         file as they were in a `snapshot` (a worktree_diff's `to`), which are quoted. It is \
         delivered when the agent next stops, or held in the worker's open review until that \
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
        let anchor = anchor(self.path, self.lines, self.snapshot.as_deref(), &worktree).await?;
        // The first message's snapshot is the one its lines are of: what
        // you were looking at. On a file or the worker, it is now.
        let snapshot = match &anchor {
            Anchor::Lines { snapshot, .. } => Some(snapshot.clone()),
            _ => snapshot_now(Some(worktree.id()), ctx).await,
        };
        let review = Review::find_open(worktree.id(), db).await?;
        let new = NewThread {
            worktree: &worktree,
            review: review.as_ref(),
            anchor,
            author: Author::You,
            body: &self.body,
            snapshot: snapshot.as_ref(),
            task: false,
        };
        let thread = Thread::create(&new, db).await?;
        if review.is_none() {
            deliver(worktree.id(), ctx).await?;
        }
        info(&thread, db).await
    }
}
