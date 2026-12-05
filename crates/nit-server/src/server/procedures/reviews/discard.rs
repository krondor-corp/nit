//! `review_discard` — throw an open review away.

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Review;

pub use nit_api::reviews::{ReviewDiscard, ReviewDiscarded};

#[async_trait]
impl Procedure for ReviewDiscard {
    fn description() -> &'static str {
        "Throws an open review away, with the threads held in it: none of them reaches the agent."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ReviewDiscarded, ProcedureError> {
        let id = Uuid::parse_str(&self.review).map_err(|_| {
            ProcedureError::InvalidParams(format!("review: `{}` is not an id", self.review))
        })?;
        let review = Review::named(id, &ctx.state.db).await?;
        let threads = review.discard(&ctx.state.db).await?;
        Ok(ReviewDiscarded { threads })
    }
}
