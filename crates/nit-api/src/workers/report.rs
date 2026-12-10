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
    /// The session the hook ran in, when its harness, not nit, gave the
    /// session its id: what the worker is resumed by from then on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

impl Method for WorkerReport {
    const NAME: &'static str = NAME;
    type Output = WorkerReportOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerReportOutput {
    pub activity: Activity,
    /// Set when the agent may not stop yet: what it is to do first
    /// (answer threads it was given, or take up new ones). The hook
    /// gives this to the harness, which keeps the agent going.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
}
