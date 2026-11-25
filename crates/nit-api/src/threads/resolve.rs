//! `thread_resolve` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_resolve";

/// The agent says a thread is done: how, and the commit that did it if one did.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadResolve {
    /// The thread's id.
    pub thread: String,
    /// What was done.
    pub how: String,
    /// The commit that dealt with it: its full id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

impl Method for ThreadResolve {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
