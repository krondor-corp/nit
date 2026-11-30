//! `thread_seen` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_seen";

/// You have seen what is in a thread: it leaves the inbox until
/// something new happens in it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadSeen {
    /// The thread's id.
    pub thread: String,
}

impl Method for ThreadSeen {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
