//! Repos: the checkouts on this machine that worktrees are made in.
//!
//! A repo is registered under a name. It is not identified by its
//! remote: two clones of one remote are two repos. One is registered by
//! `nit repo add`, or declared in the config and reconciled
//! ([`Reconciler`]).

mod declared;
mod repo;

pub use declared::{Declarations, Reconciler, Standing};
pub use repo::{same_place, Repo, RepoError};
