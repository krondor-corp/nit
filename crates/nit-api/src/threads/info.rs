//! What a thread looks like on the wire.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Author, Source, ThreadState};

/// A thread: what it is about, where it is, and everything said in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadInfo {
    pub id: String,
    /// The repo and branch of the worker it is for. Kept when the
    /// worktree is removed.
    pub repo: String,
    pub branch: String,
    /// The worktree, while it is tracked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    /// The review it was written in, if it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// The file it is on. None: it is on the worker, not on code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The lines it is on, first and last, counting from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// The snapshot the lines are of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Those lines as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    pub state: ThreadState,
    /// The commit the agent said dealt with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addressed_by: Option<String>,
    /// Whether something happened in it that you have not seen.
    pub unread: bool,
    /// Whether it is its worker's task: opened at spawn with what the
    /// agent was told, and where nudges go.
    #[serde(default)]
    pub task: bool,
    /// Where it was started: in nit, or a review thread on GitHub.
    #[serde(default)]
    pub source: Source,
    /// Waiting in a review you have not sent: it is delivered when you
    /// send it.
    #[serde(default)]
    pub held: bool,
    /// When the agent read it since it was last given it (RFC 3339):
    /// read and unanswered while its worker works is what it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_read_at: Option<String>,
    pub messages: Vec<MessageInfo>,
    /// Every change of its state, oldest first: its state is the last
    /// one's `to`.
    #[serde(default)]
    pub history: Vec<EventInfo>,
    pub created_at: String,
    pub updated_at: String,
}

/// A span of lines, counting from 1, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lines {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessageInfo {
    pub author: Author,
    /// Who, when that isn't the kind: a GitHub login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    pub body: String,
    /// The worktree when it was said: what changed between two messages
    /// is the diff between their snapshots (worktree_diff).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// The file it quotes from, when it quotes code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// The lines it is about, as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    pub created_at: String,
}

/// A change of a thread's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventInfo {
    /// What it was; none when the thread was started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ThreadState>,
    pub to: ThreadState,
    /// Who made the change.
    pub by: Author,
    /// Who, when that isn't the kind: a GitHub login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_name: Option<String>,
    /// RFC 3339.
    pub at: String,
}
