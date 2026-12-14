//! Repos: the checkouts on this machine that worktrees are made in.
//!
//! A repo is registered under a name. It is not identified by its
//! remote: two clones of one remote are two repos. The config is the one
//! place a repo is set: it is declared there and reconciled
//! ([`Reconciler`]).

mod declared;
mod repo;

pub use declared::{Declarations, Reconciler, Standing};
pub use repo::{same_place, Repo, RepoError};
