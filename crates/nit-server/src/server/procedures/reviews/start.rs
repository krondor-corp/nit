//! `review_start` — start a review of a worker.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::reviews::ReviewInfo;
use nit_core::names::{Branch, RepoName};

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Review;
use crate::worktrees::Worktree;

pub use nit_api::reviews::ReviewStart;

#[async_trait]
impl Procedure for ReviewStart {
    fn description() -> &'static str {
        "Starts a review of a worker: until it is sent, the threads started for that worker are \\
         held in it. Gives back the worker's open review if it has one."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ReviewInfo, ProcedureError> {
        let db = &ctx.state.db;
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worktree = Worktree::tracked(&repo, &branch, db).await?;
        let review = Review::open_for(&worktree, db).await?;
        info(&review, db).await
    }
}
