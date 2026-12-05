//! `review_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ReviewInfo;
use crate::Method;

pub const NAME: &str = "review_ls";

/// A worker's reviews, the newest first: the open one, if any, and every
/// one sent.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReviewLs {
    pub repo: String,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewLsOutput {
    pub reviews: Vec<ReviewInfo>,
}

impl Method for ReviewLs {
    const NAME: &'static str = NAME;
    type Output = ReviewLsOutput;
}
