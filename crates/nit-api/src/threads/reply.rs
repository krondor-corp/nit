//! `thread_reply` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_reply";

/// The agent says something in a thread it was given: an answer, or a question back. The thread then waits on the person.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadReply {
    /// The thread's id.
    pub thread: String,
    pub body: String,
}

impl Method for ThreadReply {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
