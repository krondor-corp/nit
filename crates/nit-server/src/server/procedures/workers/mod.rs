//! Worker procedures: starting an agent in a worktree (or in one made
//! outside nit, given to it), typing into its session, saying how to
//! open it, taking its reports, and reading the steps they recorded.

pub mod attach;
pub mod look;
pub mod move_in;
pub mod open;
pub mod prompt;
pub mod report;
pub mod send;
pub mod spawn;
pub mod steps;
