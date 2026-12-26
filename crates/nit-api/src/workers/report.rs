//! `worker_report` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::step::Step;
use crate::worktrees::Activity;
use crate::Method;

pub const NAME: &str = "worker_report";

/// What an agent's hook tells the server (`nit hook`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerReport {
    /// The worker's id: `NIT_WORKER` in its session.
    pub worker: String,
    /// What it is doing now; left out for a step that says nothing of
    /// that (its conversation compacted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    /// The subagent the hook ran in, by its harness's id for it; left out
    /// for the worker's own agent. What a subagent does is not what the
    /// worker is doing, except while it waits on a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
    /// The ids of what still runs in the background, when the hook was
    /// told: a subagent not among them waits on nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Vec<String>>,
    /// The session the hook ran in, when its harness, not nit, gave the
    /// session its id: what the worker is resumed by from then on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What it did, kept with the worker's steps. A tool call's end is
    /// the step its start began, matched by `tool_use_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
    /// Where its harness keeps the session's transcript, when it keeps
    /// one nit reads: what the agent said is read from it, and it is
    /// kept when the session ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
}

impl Method for WorkerReport {
    const NAME: &'static str = NAME;
    type Output = WorkerReportOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerReportOutput {
    /// What the worker is doing now, as nit has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    /// Set when the agent may not stop yet: what it is to do first
    /// (answer threads it was given, or take up new ones). The hook
    /// gives this to the harness, which keeps the agent going.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
}
