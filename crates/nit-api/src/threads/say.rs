//! `thread_say` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Lines, ThreadInfo};
use crate::Method;

pub const NAME: &str = "thread_say";

/// The next message in a thread. Who says it is the caller: from you,
/// it goes to the agent (reopening a closed thread); from the agent, in
/// its own worker's session, it is its answer, and waits on you.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ThreadSay {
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

impl Method for ThreadSay {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
