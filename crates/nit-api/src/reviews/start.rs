//! `review_start` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ReviewInfo;
use crate::Method;

pub const NAME: &str = "review_start";

/// Start a review of a worker: until it is sent, the threads you start for that worker are held in it. A worker's open review is given back if it has one.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReviewStart {
    pub repo: String,
    pub branch: String,
}

impl Method for ReviewStart {
    const NAME: &'static str = NAME;
    type Output = ReviewInfo;
}
