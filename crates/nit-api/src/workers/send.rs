//! `worker_send` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worker_send";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSend {
    pub repo: String,
    pub branch: String,
    /// The next message in its task thread.
    pub text: String,
}

impl Method for WorkerSend {
    const NAME: &'static str = NAME;
    type Output = WorkerSendOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSendOutput {
    /// The task thread it was said in.
    pub thread: String,
}
