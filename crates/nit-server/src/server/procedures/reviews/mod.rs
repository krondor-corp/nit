//! Review procedures: start one for a worker, find it, list them, send
//! it, or throw it away.

pub mod discard;
pub mod find;
pub mod ls;
pub mod send;
pub mod start;

use nit_api::reviews::ReviewInfo;

use super::{timestamp, ProcedureError};
use crate::database::Database;
use crate::threads::Review;

/// A review, with its threads' ids.
async fn info(review: &Review, db: &Database) -> Result<ReviewInfo, ProcedureError> {
    Ok(ReviewInfo {
        id: review.id().to_string(),
        repo: review.repo().to_string(),
        branch: review.branch().to_string(),
        state: review.state(),
        threads: review
            .threads(db)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect(),
        created_at: timestamp(&review.created_at()),
        sent_at: review.sent_at().map(|at| timestamp(&at)),
    })
}
