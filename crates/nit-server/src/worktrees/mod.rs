//! Worktrees: what nit tracks. A worktree nit made, in a registered
//! repo, is a row; an agent's session is something it may have, and one
//! that has is a worker.
//!
//! * [`Worktree`] is the model: the row, its queries, and each change of
//!   state as a method.
//! * [`setup`] is making one and starting an agent in it, and taking one
//!   down: the side effects, in phases.
//! * [`session`] is what a worker's session is started with.

mod session;
pub mod setup;
mod worktree;

pub use setup::{RemoveError, Want};
pub use worktree::{NewAgent, NewWorktree, Worktree, WorktreeError};
