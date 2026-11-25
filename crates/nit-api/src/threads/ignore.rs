//! `thread_ignore` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_ignore";

/// The agent will not act on a thread, and says why (a flaky check, say).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadIgnore {
    /// The thread's id.
    pub thread: String,
    pub why: String,
}

impl Method for ThreadIgnore {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
