//! `review_ls` — a worker's reviews.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::reviews::ReviewLsOutput;
use nit_core::names::{Branch, RepoName};

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Review;
use crate::worktrees::Worktree;

pub use nit_api::reviews::ReviewLs;

#[async_trait]
impl Procedure for ReviewLs {
    fn description() -> &'static str {
        "Lists a worker's reviews, the newest first: the open one, if any, and every one sent, \
         each with its threads."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ReviewLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let worktree = Worktree::tracked(&repo, &branch, db).await?;
        let mut reviews = Vec::new();
        for review in Review::ls_for(worktree.id(), db).await? {
            reviews.push(info(&review, db).await?);
        }
        Ok(ReviewLsOutput { reviews })
    }
}
