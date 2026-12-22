//! Worktree wire contracts. A worktree nit made or was given, in a
//! registered repo, is what nit tracks. An agent's session is something
//! one may have: a worktree with one is a worker (see
//! [`crate::workers`]).

mod activity;
pub mod attach;
pub mod create;
pub mod diff;
mod info;
pub mod ls;
mod phase;
pub mod rm;
mod state;
pub mod strays;

pub use activity::{Activity, ActivityParseError};
pub use attach::WorktreeAttach;
pub use create::WorktreeCreate;
pub use diff::{WorktreeDiff, WorktreeDiffOutput};
pub use info::{CommitInfo, PrInfo, WorktreeInfo};
pub use ls::{WorktreeLs, WorktreeLsOutput};
pub use phase::{Phase, PhaseParseError};
pub use rm::{WorktreeRm, WorktreeRmOutput};
pub use state::{WorktreeState, WorktreeStateParseError};
pub use strays::{Stray, StraySession, WorktreeStrays, WorktreeStraysOutput};
