//! `pickup_run` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "pickup_run";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct PickupRun {}

impl Method for PickupRun {
    const NAME: &'static str = NAME;
    type Output = PickupRunOutput;
}

/// An issue a worker was started on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupStarted {
    pub repo: String,
    pub issue: String,
    pub branch: String,
    pub agent: String,
    /// What went wrong moving it to started in Linear, if that did. The
    /// worker is running either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_moved: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupRunOutput {
    pub started: Vec<PickupStarted>,
    /// Issues a rule takes that there was no room for under the cap.
    pub waiting: Vec<String>,
    /// Spawns that were refused, as `issue: why`.
    pub failed: Vec<String>,
}
