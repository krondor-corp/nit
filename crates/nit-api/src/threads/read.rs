//! `thread_read` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_read";

/// Mark a thread read: it leaves the inbox.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadRead {
    /// The thread's id.
    pub thread: String,
}

impl Method for ThreadRead {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
