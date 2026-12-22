//! Steps: what a worker's agent did, one thing at a time (a prompt, a
//! tool call, what it said, a stop), as its hooks reported it and its
//! transcript says.
//!
//! * [`Step`] is the model: kept for good, found by repo and branch, so
//!   a worker's steps outlive its worktree. A tool call is one step,
//!   started when the call starts and finished when it ends.
//! * [`Secrets`] are what the daemon knows must not be kept, taken out
//!   of a step before it is.
//! * [`Transcript`] is the harness's own record of a session: what the
//!   agent said is read from it, with what each message cost
//!   ([`TokenUsage`]), and the file is kept when the session ends.

mod secrets;
mod step;
mod transcript;
mod usage;

pub use secrets::Secrets;
pub use step::{Kept, Range, Step, CAP};
pub use transcript::{Reading, Transcript};
pub use usage::TokenUsage;
