//! Worker wire contracts. A worker is one continued agent run in a
//! tracked worktree (at most one per worktree), in a multiplexer session
//! there: these start one, type into it, say how to open it, and take its
//! reports. Listing and removing are the worktree's
//! ([`crate::worktrees`]).

pub mod attach;
pub mod look;
pub mod move_in;
pub mod open;
pub mod pr_mode;
pub mod prompt;
pub mod report;
pub mod send;
pub mod spawn;
pub mod step;
pub mod steps;

pub use attach::{ResumedSession, WorkerAttach, WorkerAttached};
pub use look::{WorkerLook, WorkerLooked};
pub use move_in::WorkerMoveIn;
pub use open::{WorkerOpen, WorkerOpenOutput};
pub use pr_mode::{PrMode, PrModeParseError};
pub use prompt::{WorkerPrompt, WorkerPromptOutput};
pub use report::{WorkerReport, WorkerReportOutput};
pub use send::{WorkerSend, WorkerSendOutput};
pub use spawn::WorkerSpawn;
pub use step::{Step, StepInfo, StepKind, StepParseError, StepStatus};
pub use steps::{WorkerSteps, WorkerStepsOutput, MAX_STEPS};

/// The header a worker's MCP bridge (`nit mcp serve`) sends its worker's
/// id in, so the daemon knows whose session a tool call comes from.
pub const WORKER_HEADER: &str = "x-nit-worker";
