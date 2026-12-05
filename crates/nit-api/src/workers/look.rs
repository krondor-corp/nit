//! `worker_look` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worker_look";

/// Look at a worker's PR on GitHub now, rather than at the next minute:
/// find it, record it, and bring its agent what is new in it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLook {
    pub repo: String,
    pub branch: String,
}

/// What looking found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLooked {
    /// Whether its PR was found just now.
    pub found: bool,
    /// Review threads new to nit.
    pub threads: usize,
    /// Comments new to nit, in threads it had.
    pub comments: usize,
    /// Failing checks and conflicts said in its task thread.
    pub reports: usize,
    /// Whether its PR had merged, and the worker was ended.
    pub merged: bool,
}

impl Method for WorkerLook {
    const NAME: &'static str = NAME;
    type Output = WorkerLooked;
}
