//! `server_stop` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "server_stop";

/// Ask the daemon to stop — no input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ServerStop {}

impl Method for ServerStop {
    const NAME: &'static str = NAME;
    type Output = ServerStopOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerStopOutput {
    /// The process that is stopping.
    pub pid: u32,
}
