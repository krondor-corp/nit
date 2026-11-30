//! `pickup_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "pickup_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct PickupLs {}

impl Method for PickupLs {
    const NAME: &'static str = NAME;
    type Output = PickupLsOutput;
}

/// An issue, and what pickup would do with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupIssue {
    pub identifier: String,
    pub title: String,
    /// What the team calls its state: `Todo`.
    #[serde(default)]
    pub state: String,
    /// `take` (a rule takes it), `blocked`, `tracked` (nit already has a
    /// worktree for it), `no_rule`, or `not_unstarted` (not in an
    /// unstarted state, so never picked up).
    pub decision: String,
    /// Which of the repo's rules takes it, counting from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<usize>,
    /// The agent that rule gives it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The open issues blocking it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    /// The branch of the worktree nit tracks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupRepo {
    pub repo: String,
    /// Why the repo could not be looked at, if it couldn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// In the order Linear has them on the board, which is the order
    /// they are picked up in.
    pub issues: Vec<PickupIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupLsOutput {
    /// The most picked-up workers that run at once.
    pub max_workers: u32,
    /// How many are starting or running now.
    pub active: u32,
    /// The repos that have rules.
    pub repos: Vec<PickupRepo>,
}
