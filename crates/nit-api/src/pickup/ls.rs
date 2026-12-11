//! `pickup_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::linear::IssueState;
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
    pub state: IssueState,
    #[serde(flatten)]
    pub decision: PickupDecision,
}

/// What pickup would do with an issue, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum PickupDecision {
    /// A rule takes it: the rule's name, and the agent that rule gives it
    /// to.
    Take { rule: String, agent: String },
    /// Open issues block it.
    Blocked { blocked_by: Vec<String> },
    /// nit already tracks a worktree for it, on this branch.
    Tracked { branch: String },
    /// No rule matches it.
    NoRule,
    /// It isn't in an unstarted state, so it is never picked up.
    NotUnstarted,
}

/// A project's issues, and what pickup would do with each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickupProject {
    pub project: String,
    /// The repo its issues are worked in, if it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Why its issues are not worked on this machine, if they aren't: it
    /// names no repo, or one that is not registered here. Pickup passes
    /// over it, and nothing is spawned for it; its issues are still
    /// filed and changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<String>,
    /// Why the project could not be looked at, if it couldn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// In the order Linear has them on the board, which is the order
    /// they are picked up in.
    pub issues: Vec<PickupIssue>,
    /// Its pickup rules, in the order they are tried.
    #[serde(default)]
    pub rules: Vec<RuleInfo>,
    /// The open states its team has, in order: what a new issue can be
    /// filed in. Only `repo_issues` fills them in.
    #[serde(default)]
    pub states: Vec<IssueState>,
}

/// A pickup rule, in brief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleInfo {
    /// Its name under `[rules]`; one written in place in a repo's list
    /// goes by its number there, counting from 1.
    pub rule: String,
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
    /// The projects that have rules.
    pub projects: Vec<PickupProject>,
}
