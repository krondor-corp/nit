//! `review_send` — send a review.

use async_trait::async_trait;
use serde_json::Value;

use uuid::Uuid;

use nit_api::reviews::ReviewInfo;

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::tasks::DeliverThreads;
use crate::threads::Review;

pub use nit_api::reviews::ReviewSend;

#[async_trait]
impl Procedure for ReviewSend {
    fn description() -> &'static str {
        "Sends a review: its threads are delivered to the agent together, when it next stops."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ReviewInfo, ProcedureError> {
        let db = &ctx.state.db;
        let id = Uuid::parse_str(&self.review).map_err(|_| {
            ProcedureError::InvalidParams(format!("review: `{}` is not an id", self.review))
        })?;
        let mut review = Review::named(id, db).await?;
        review.send(db).await?;
        ctx.state
            .tasks
            .push(DeliverThreads {
                worktree: review.worktree(),
            })
            .await
            .map_err(ProcedureError::internal)?;
        info(&review, db).await
    }
}
