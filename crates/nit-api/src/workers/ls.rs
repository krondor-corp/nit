//! `worker_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::WorkerInfo;
use crate::Method;

pub const NAME: &str = "worker_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLs {
    /// Only this repo's workers. Omit for every repo's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

impl Method for WorkerLs {
    const NAME: &'static str = NAME;
    type Output = WorkerLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLsOutput {
    /// Sorted by repo, then oldest first.
    pub workers: Vec<WorkerInfo>,
}
