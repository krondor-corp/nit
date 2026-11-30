//! `thread_follow_up` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Lines, ThreadInfo};
use crate::Method;

pub const NAME: &str = "thread_follow_up";

/// Say more in a thread, whatever state it is in: it goes back to the agent. On a closed thread this reopens it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ThreadFollowUp {
    /// The thread's id.
    pub thread: String,
    pub body: String,
    /// A file it is about, in the thread's worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Lines of that file it quotes, as they were in `snapshot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

impl Method for ThreadFollowUp {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
