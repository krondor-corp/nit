//! Jobs that watch workers' PRs and post agents' answers to GitHub.

mod send;
mod watch;

pub use send::SendOutbox;
pub use watch::WatchPrs;
