//! `worktree_strays` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worktree_strays";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeStrays {
    /// A registered repo's name (see repo_ls).
    pub repo: String,
    /// Whose harness the sessions are looked for in, by the agent's name.
    /// Omit for the repo's own, else the machine's default: the agent
    /// worker_attach would resume them with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Method for WorktreeStrays {
    const NAME: &'static str = NAME;
    type Output = WorktreeStraysOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeStraysOutput {
    /// The agent the sessions were looked for for.
    pub agent: String,
    /// The one with the newest session first; those with none last, by
    /// path.
    pub strays: Vec<Stray>,
}

/// A worktree of the repo that nit does not track, which it could be
/// given (worktree_attach, worker_attach).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Stray {
    /// Its top directory, on the daemon's machine.
    pub path: String,
    pub branch: String,
    /// The commit it is on, abbreviated.
    pub head: String,
    /// The agent's sessions had there, newest first.
    pub sessions: Vec<StraySession>,
    /// A program of the agent's harness still running there, as
    /// `<program> (pid <pid>)`: until it stops, it is not given to nit
    /// with an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<String>,
}

/// A session of the agent's harness had in a stray worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StraySession {
    /// Its id: worker_attach's `session`.
    pub id: String,
    /// When its transcript was last written, RFC 3339.
    pub written_at: String,
    /// The first line of the first thing said in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_prompt: Option<String>,
    /// It is in the user's own config dir, not the harness's: resuming it
    /// copies it there.
    #[serde(default)]
    pub copied: bool,
}
