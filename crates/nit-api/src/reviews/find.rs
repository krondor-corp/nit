//! `review_find` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ReviewInfo;
use crate::Method;

pub const NAME: &str = "review_find";

/// A worker's open review, if it has one. Starts nothing.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReviewFind {
    pub repo: String,
    pub branch: String,
}

impl Method for ReviewFind {
    const NAME: &'static str = NAME;
    type Output = ReviewFindOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewFindOutput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewInfo>,
}
