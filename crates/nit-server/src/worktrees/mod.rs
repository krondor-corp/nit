//! Worktrees: what nit tracks. A worktree nit made or was given, in a
//! registered repo, is a row; it may have a worker: one continued agent
//! run, at most one at a time. The worker is the worktree, its [`AgentRun`] and its
//! session in the harness, and lasts until it is removed.
//!
//! * [`Worktree`] is the model: the row, its queries, and each change of
//!   state as a method.
//! * [`Doing`](doing::Doing) is what a worker is doing, from what its
//!   agent's hooks and its subagents' say.
//! * [`setup`] is making one and starting an agent in it, and taking one
//!   down: the side effects, in phases.
//! * [`session`] is what a worker's session is started with.
//! * [`handover`] is what comes with a worktree given to nit: the
//!   agent's session in it, and that nothing of its harness runs there.

mod doing;
pub mod handover;
mod issue_told;
mod run;
mod session;
pub mod setup;
mod worktree;

pub use doing::Heard;
pub use issue_told::IssueTold;
pub use run::AgentRun;
pub use setup::{check_start, choose_run, RemoveError, Want};
pub use worktree::{Attached, AttachedWorker, NewAgent, NewWorktree, Pr, Worktree, WorktreeError};
