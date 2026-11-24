//! nit-core — the local half of nit: git worktrees on this machine.
//!
//! Nothing here talks to a server, and nothing here is async. `nit worktree`
//! works offline, in any git repository, with no login.
//!
//! * [`git`]: running `git` and reading what it says.
//! * [`repo`]: finding the repository a directory belongs to.
//! * [`config`]: the repo's optional `nit.toml`.
//! * [`paths`]: where nit keeps an account's files.
//! * [`harness`]: the agent command lines nit knows how to drive.
//! * [`names`]: the names nit goes by, each its own type.
//! * [`hooks`]: nit's hooks in a harness's settings.
//! * [`pickup`]: which issues a repo takes on by itself, and for whom.
//! * [`agents`]: the harnesses and agents on this machine, `agents.toml`.
//! * [`worktree`]: creating, listing and removing worktrees under `.nit/`.

pub mod agents;
pub mod config;
pub mod git;
pub mod harness;
pub mod hooks;
pub mod names;
pub mod paths;
pub mod pickup;
pub mod repo;
pub mod worktree;

pub use agents::{Agent, Agents, AgentsError};
pub use config::{AgentConfig, RepoConfig};
pub use git::GitError;
pub use harness::{Harness, HarnessError, Provider, Version};
pub use repo::Repo;
pub use worktree::{CreateOptions, Created, Source, Worktree, WorktreeError};
