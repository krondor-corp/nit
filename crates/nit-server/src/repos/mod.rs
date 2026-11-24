//! Repos: the checkouts on this machine that worktrees are made in.
//!
//! A repo is registered under a name. It is not identified by its
//! remote: two clones of one remote are two repos.

mod repo;

pub use repo::{Repo, RepoError};
