//! Worker wire contracts. A worker is a tracked worktree with an agent
//! in a multiplexer session there: these start one, type into it, say
//! how to open it, and take its reports. Listing and removing are the
//! worktree's ([`crate::worktrees`]).

pub mod open;
pub mod report;
pub mod send;
pub mod spawn;

pub use open::{WorkerOpen, WorkerOpenOutput};
pub use report::{WorkerReport, WorkerReportOutput};
pub use send::{WorkerSend, WorkerSendOutput};
pub use spawn::WorkerSpawn;
