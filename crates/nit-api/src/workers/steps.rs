//! `worker_steps` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::step::StepInfo;
use crate::Method;

pub const NAME: &str = "worker_steps";

/// The most steps one read gives.
pub const MAX_STEPS: u32 = 500;

/// Read what a worker's agent did, step by step, whole. A worker's steps
/// are kept for good, found by its repo and branch after its worktree is
/// gone.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSteps {
    pub repo: String,
    pub branch: String,
    /// Only those after this one (a `seq`), oldest first: what is new
    /// since a read. Left out, the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
    /// Only those before this one (a `seq`), the newest of them: further
    /// back than a read went. Not with `after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    /// Without their inputs and outputs: for showing what was done.
    #[serde(default)]
    pub brief: bool,
    /// How many, at most: 50 if left out, and never more than 500.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerStepsOutput {
    /// Oldest first.
    pub steps: Vec<StepInfo>,
}

impl Method for WorkerSteps {
    const NAME: &'static str = NAME;
    type Output = WorkerStepsOutput;
}
