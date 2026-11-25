//! `worker_open` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worker_open";

/// How to open a worker's session where you are: the command to run, on
/// the daemon's machine. nit does not run it; you do.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerOpen {
    pub repo: String,
    pub branch: String,
    /// Whether you are inside tmux: there, a tmux session is switched to
    /// rather than attached inside it.
    #[serde(default)]
    pub in_tmux: bool,
}

impl Method for WorkerOpen {
    const NAME: &'static str = NAME;
    type Output = WorkerOpenOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerOpenOutput {
    /// The program and its arguments.
    pub command: Vec<String>,
    /// Whether it takes over the terminal it is run in until you leave
    /// the session (attaching), rather than returning at once (focusing
    /// it somewhere else).
    pub takes_terminal: bool,
}
