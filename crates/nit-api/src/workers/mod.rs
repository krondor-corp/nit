//! Worker wire contracts. A worker is one line of work on the server: a
//! worktree of a registered repo, and an agent in a multiplexer session
//! there.

pub mod ls;
pub mod report;
pub mod rm;
pub mod send;
pub mod spawn;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ls::{WorkerLs, WorkerLsOutput};
pub use report::{WorkerReport, WorkerReportOutput};
pub use rm::{WorkerRm, WorkerRmOutput};
pub use send::{WorkerSend, WorkerSendOutput};
pub use spawn::WorkerSpawn;

/// Where a worker is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkerState {
    /// Being set up: see `phase`.
    Starting,
    /// Its session is up.
    Running,
    /// Setup failed at `phase`; `error` says how. What was made is kept.
    Failed,
    /// Its session has ended. The worktree is still there.
    Exited,
}

/// A step of setting a worker up.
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
pub struct WorkerInfo {
    pub id: String,
    /// The registered repo's name.
    pub repo: String,
    /// The worker's branch. With the repo, this is what names it.
    pub branch: String,
    /// What the branch was asked to fork from; unset means the repo's
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The branch of the worker this one reports to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Which of the machine's agents it runs. Unset until one is chosen,
    /// when the spawn named none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub state: WorkerState,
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
    /// The worktree, on the server's machine, once it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The multiplexer its session is in: `rex`, `tmux`.
    pub mux: String,
    /// The session, as that multiplexer names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}
