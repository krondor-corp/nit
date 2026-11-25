//! `thread_follow_up` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_follow_up";

/// Say more in a thread, whatever state it is in: it goes back to the agent. On a closed thread this reopens it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadFollowUp {
    /// The thread's id.
    pub thread: String,
    pub body: String,
}

impl Method for ThreadFollowUp {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
