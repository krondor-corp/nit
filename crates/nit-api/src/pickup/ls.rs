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
    pub state: String,
    #[serde(flatten)]
    pub decision: PickupDecision,
}

/// What pickup would do with an issue, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum PickupDecision {
    /// A rule takes it: which of the repo's rules, counting from 1, and
    /// the agent that rule gives it to.
    Take { rule: usize, agent: String },
    /// Open issues block it.
    Blocked { blocked_by: Vec<String> },
    /// nit already tracks a worktree for it, on this branch.
    Tracked { branch: String },
    /// No rule matches it.
    NoRule,
    /// It isn't in an unstarted state, so it is never picked up.
    NotUnstarted,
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
