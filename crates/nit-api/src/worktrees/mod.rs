//! Worktree wire contracts. A worktree nit made, in a registered repo, is
//! what nit tracks. An agent's session is something one may have: a
//! worktree with one is a worker (see [`crate::workers`]).

pub mod create;
pub mod ls;
pub mod rm;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use create::WorktreeCreate;
pub use ls::{WorktreeLs, WorktreeLsOutput};
pub use rm::{WorktreeRm, WorktreeRmOutput};

/// Where a worktree is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeState {
    /// Being set up: see `phase`.
    Starting,
    /// Made, with no agent in it.
    Ready,
    /// An agent's session is up in it.
    Running,
    /// Setup failed at `phase`; `error` says how. What was made is kept.
    Failed,
    /// Its agent's session has ended. The worktree is still there.
    Exited,
}

/// A step of setting a worktree up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Making the worktree: the checkout, copied files, `on_create`.
    Worktree,
    /// Starting the multiplexer session and the agent in it.
    Session,
}

/// What a running worker's agent last said it was doing, through its
/// hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    /// In a turn.
    Working,
    /// Finished its turn; nothing queued.
    Idle,
    /// Stopped on a question only a person can answer (a permission
    /// prompt).
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeInfo {
    pub id: String,
    /// The registered repo's name.
    pub repo: String,
    /// Its branch. With the repo, this is what names it.
    pub branch: String,
    /// What the branch was asked to fork from; unset means the repo's
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The branch of the worktree whose agent this one's reports to, if
    /// any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The Linear issue it is for, as `KRO-12`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// Whether pickup started its agent, by a rule, and not a person.
    #[serde(default)]
    pub picked_up: bool,
    /// Which of the machine's agents runs in it. Unset when it has none,
    /// or until one is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub state: WorktreeState,
    /// While starting, the step under way; once failed, the step that
    /// failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    /// Unset until the agent's hooks have reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    /// Why it failed, with the failing command's output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Where it is, on the daemon's machine, once it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The multiplexer its agent's session is in: `rex`, `tmux`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mux: Option<String>,
    /// The session, as that multiplexer names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}
