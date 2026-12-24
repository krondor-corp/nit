//! [`WorktreeInfo`] — a tracked worktree, as every worktree and worker
//! procedure answers with it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::activity::Activity;
use super::phase::Phase;
use super::state::WorktreeState;
use crate::workers::{PrMode, StepInfo};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeInfo {
    pub id: String,
    /// The registered repo's name.
    pub repo: String,
    /// Its branch. With the repo, this is what names it. A worker in a
    /// profile's home has no branch: this is its name there.
    pub branch: String,
    /// The profile whose home it sits in, if it is in no worktree: then
    /// `repo` is that home's name, and it has no base, commits, diff or
    /// PR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_of: Option<String>,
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
    /// The harness its agent was started in, as it was then. A worker is
    /// resumed in it whatever the config says now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The agent's session in that harness: what resuming it continues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_session: Option<String>,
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
    /// How its worker opens its PR, and how long the PR is heard.
    #[serde(default)]
    pub pr_mode: PrMode,
    /// Its branch's PR, once nit has found it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<PrInfo>,
    /// The newest commit its branch has added since its base, when
    /// workers are listed (`worktree_ls` with `agents`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_commit: Option<CommitInfo>,
    /// The last thing its agent did, when workers are listed
    /// (`worktree_ls` with `agents`): without its input and output, which
    /// `worker_steps` gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<StepInfo>,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}

/// A worker's PR, as nit last read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrInfo {
    pub number: u64,
    pub url: String,
    pub draft: bool,
    /// `open`, `merged` or `closed`.
    pub state: String,
}

/// A commit, in passing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommitInfo {
    pub id: String,
    /// RFC 3339.
    pub at: String,
    /// Its message's first line.
    pub subject: String,
}
