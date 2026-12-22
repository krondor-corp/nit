//! Steps: what a worker's agent did, one thing at a time (a prompt, a
//! tool call, a stop), as its hooks reported it.
//!
//! * [`Step`] is the model: kept for good, found by repo and branch, so
//!   a worker's steps outlive its worktree. A tool call is one step,
//!   started when the call starts and finished when it ends.
//! * [`Secrets`] are what the daemon knows must not be kept, taken out
//!   of a step before it is.

mod secrets;
mod step;

pub use secrets::Secrets;
pub use step::{Kept, Range, Step, CAP};
