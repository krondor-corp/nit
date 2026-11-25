//! What a review looks like on the wire.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ReviewState;

/// A set of threads for one worker, written together and delivered
/// together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewInfo {
    pub id: String,
    pub repo: String,
    pub branch: String,
    pub state: ReviewState,
    /// Its threads' ids, in the order they were written.
    pub threads: Vec<String>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<String>,
}
