//! `review_send` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ReviewInfo;
use crate::Method;

pub const NAME: &str = "review_send";

/// Send a review: its threads are delivered to the agent together.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReviewSend {
    /// The review's id.
    pub review: String,
}

impl Method for ReviewSend {
    const NAME: &'static str = NAME;
    type Output = ReviewInfo;
}
