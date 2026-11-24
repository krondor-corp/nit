//! Server wire contracts: what the daemon is, and stopping it.

pub mod info;
pub mod stop;

pub use info::{ServerInfo, ServerInfoOutput};
pub use stop::{ServerStop, ServerStopOutput};
