//! `review_find` — a worker's open review, if it has one.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::reviews::ReviewFindOutput;
use nit_core::names::{Branch, RepoName};

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Review;
use crate::worktrees::Worktree;

pub use nit_api::reviews::ReviewFind;

#[async_trait]
impl Procedure for ReviewFind {
    fn description() -> &'static str {
        "Gives a worker's open review, if it has one. Starts nothing."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ReviewFindOutput, ProcedureError> {
        let db = &ctx.state.db;
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worktree = Worktree::tracked(&repo, &branch, db).await?;
        let review = match Review::find_open(worktree.id(), db).await? {
            Some(review) => Some(info(&review, db).await?),
            None => None,
        };
        Ok(ReviewFindOutput { review })
    }
}
