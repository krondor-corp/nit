//! `worker_report` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::worktrees::Activity;
use crate::Method;

pub const NAME: &str = "worker_report";

/// What an agent's hook tells the server (`nit hook`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerReport {
    /// The worker's id: `NIT_WORKER` in its session.
    pub worker: String,
    pub activity: Activity,
}

impl Method for WorkerReport {
    const NAME: &'static str = NAME;
    type Output = WorkerReportOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerReportOutput {
    pub activity: Activity,
}
