//! `thread_close` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Outcome, ThreadInfo};
use crate::Method;

pub const NAME: &str = "thread_close";

/// Close a thread: resolved (dealt with) or ignored (not to be acted
/// on). Who closes it is the caller. The agent says how, or why not;
/// you may.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadClose {
    /// The thread's id.
    pub thread: String,
    pub outcome: Outcome,
    /// How it was dealt with, or why it won't be. The agent must say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The commit that dealt with it (resolved): a short id is fine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

impl Method for ThreadClose {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
