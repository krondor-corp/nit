//! Jobs that watch workers' PRs and mirror agents' answers to GitHub.

mod mirror;
mod watch;

pub use mirror::MirrorThread;
pub use watch::WatchPrs;
