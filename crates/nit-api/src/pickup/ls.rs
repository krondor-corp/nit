//! `pickup_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::linear::StateKind;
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
    /// The kind of that state: `started` is in progress.
    pub kind: StateKind,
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
    /// Its pickup rules, in the order they are tried.
    #[serde(default)]
    pub rules: Vec<RuleInfo>,
    /// Its team's open states, in board order: what a new issue can be
    /// filed in. Only `repo_issues` fills them in.
    #[serde(default)]
    pub states: Vec<StateInfo>,
}

/// A state an issue can be in, as its team names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StateInfo {
    /// `Todo`.
    pub name: String,
    pub kind: StateKind,
}

/// A pickup rule, in brief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleInfo {
    /// Counting from 1.
    pub rule: usize,
    pub agent: String,
    /// Its workers open their PRs as drafts.
    pub draft: bool,
    /// What it takes: `bot · not design · unassigned, at most low | yours`.
    pub says: String,
    /// How many alternatives (`any`) it has: one of them must hold.
    pub alternatives: usize,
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
