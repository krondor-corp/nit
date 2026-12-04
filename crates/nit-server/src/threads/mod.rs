//! Threads: feedback for a worker, and what came of it.
//!
//! * [`Thread`] is the model: on the worker, a file, or lines of a file
//!   in a snapshot; its state; each change as a method. Threads are kept
//!   for good: removing a worktree only unlinks them.
//! * [`Message`] is everything said in one, by you, the agent or nit.
//! * [`Review`] is a set of threads held while written and delivered
//!   together.
//! * [`delivery`] is handing threads to an agent: as it stops, typed into
//!   its idle session, or as the prompt its ended session is resumed with.

pub mod delivery;
mod history;
mod message;
mod review;
mod thread;

pub use delivery::{Delivery, DeliveryError};
pub use history::{reduce, Actor, Event};
pub use message::{Message, Said};
pub use review::{Review, ReviewError};
pub use thread::{Anchor, NewThread, Thread, ThreadError};
