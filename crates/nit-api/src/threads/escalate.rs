//! `thread_escalate` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_escalate";

/// The agent hands a thread to the person to decide, with a note on what is needed.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadEscalate {
    /// The thread's id.
    pub thread: String,
    pub note: String,
}

impl Method for ThreadEscalate {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
