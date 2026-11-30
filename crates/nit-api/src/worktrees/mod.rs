//! Worktree wire contracts. A worktree nit made, in a registered repo, is
//! what nit tracks. An agent's session is something one may have: a
//! worktree with one is a worker (see [`crate::workers`]).

mod activity;
pub mod create;
pub mod diff;
mod info;
pub mod ls;
mod phase;
pub mod rm;
pub mod snapshot;
mod state;

pub use activity::{Activity, ActivityParseError};
pub use create::WorktreeCreate;
pub use diff::{WorktreeDiff, WorktreeDiffOutput};
pub use info::WorktreeInfo;
pub use ls::{WorktreeLs, WorktreeLsOutput};
pub use phase::{Phase, PhaseParseError};
pub use rm::{WorktreeRm, WorktreeRmOutput};
pub use snapshot::{WorktreeSnapshot, WorktreeSnapshotOutput};
pub use state::{WorktreeState, WorktreeStateParseError};
