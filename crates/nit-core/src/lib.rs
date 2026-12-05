//! nit-core — what nit knows that needs no daemon: the names it goes by,
//! a checkout and its worktrees, and everything the user sets.
//!
//! Nothing here is async, and nothing here talks to the daemon.
//!
//! * [`names`]: the names nit goes by, each its own type.
//! * [`paths`]: where nit keeps a user's files.
//! * [`git`]: running `git` and reading what it says.
//! * [`sh`]: writing a value into a shell line.
//! * [`checkout`]: a repository on this machine, and the
//!   worktrees nit keeps in it.
//! * [`config`]: everything the user sets: harnesses, agents, pickup
//!   rules, the system prompt, and nit's hooks in each harness.

pub mod checkout;
pub mod config;
pub mod git;
pub mod names;
pub mod paths;
pub mod sh;

/// Which nit this is: its version, and the commit it was built from
/// (`+` after it when the tree had changes then): `0.1.0 (1a2b3c4d5)`.
///
/// NOTE(canonical): every place that says what version nit is (`nit
/// --version`, `nit version`, `nit daemon status`, `server_info`) says
/// this, so a daemon still running an older build is seen to be.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("NIT_BUILD"), ")");
