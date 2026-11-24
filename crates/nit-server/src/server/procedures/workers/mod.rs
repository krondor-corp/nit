//! Worker procedures: starting an agent in a worktree, typing into its
//! session, and taking its reports.

pub mod report;
pub mod send;
pub mod spawn;

use super::worktrees::{info, state_name};
