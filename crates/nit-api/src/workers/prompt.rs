//! `worker_prompt` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worker_prompt";

/// Ask for the system prompt a worker's session was started with: what
/// the hook of a harness with no argument for it tells the harness as the
/// session starts (`nit hook started`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerPrompt {
    /// The worker's id: `NIT_WORKER` in its session.
    pub worker: String,
}

impl Method for WorkerPrompt {
    const NAME: &'static str = NAME;
    type Output = WorkerPromptOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerPromptOutput {
    /// The system prompt, filled in for this worker.
    pub prompt: String,
}
