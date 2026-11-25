//! The names nit goes by: each kind of name is its own type, checked
//! once where it comes in, so a repo's name can't be passed where a
//! branch is wanted and nothing downstream has to wonder whether a
//! string was validated.
//!
//! One file per type. Each is a private string behind `parse`, with
//! `FromStr`, `Display` and its own error that says what is allowed.

mod agent_name;
mod branch;
mod commit_id;
mod connection_name;
mod harness_name;
mod issue_id;
mod repo_name;
mod team_key;

pub use agent_name::{AgentName, AgentNameError};
pub use branch::{Branch, BranchError};
pub use commit_id::{CommitId, CommitIdError};
pub use connection_name::{ConnectionName, ConnectionNameError};
pub use harness_name::{HarnessName, HarnessNameError};
pub use issue_id::{IssueId, IssueIdError};
pub use repo_name::{RepoName, RepoNameError};
pub use team_key::{TeamKey, TeamKeyError};
