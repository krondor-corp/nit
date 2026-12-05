//! `review_discard` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "review_discard";

/// Throw an open review away, with the threads held in it: none of them
/// reaches the agent.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReviewDiscard {
    /// The review's id.
    pub review: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewDiscarded {
    /// How many threads went with it.
    pub threads: usize,
}

impl Method for ReviewDiscard {
    const NAME: &'static str = NAME;
    type Output = ReviewDiscarded;
}
