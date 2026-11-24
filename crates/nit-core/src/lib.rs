//! nit-core — what nit knows that needs no daemon: the names it goes by,
//! a checkout and its worktrees, and everything the account sets.
//!
//! Nothing here is async, and nothing here talks to the daemon.
//!
//! * [`names`]: the names nit goes by, each its own type.
//! * [`paths`]: where nit keeps an account's files.
//! * [`git`]: running `git` and reading what it says.
//! * [`sh`]: writing a value into a shell line.
//! * [`checkout`]: a repository on this machine, its `nit.toml`, and the
//!   worktrees nit keeps in it.
//! * [`config`]: everything the account sets: harnesses, agents, pickup
//!   rules, the system prompt, and nit's hooks in each harness.

pub mod checkout;
pub mod config;
pub mod git;
pub mod names;
pub mod paths;
pub mod sh;
