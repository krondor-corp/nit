//! [`RepoConfig`] — a checkout's settings, under `[repos.<name>]`: how
//! its worktrees are set up, and which agent works in it. Where its
//! issues are in Linear is a project's (see `project`).
//!
//! ```toml
//! [repos.zim]
//! origin = "krondor-corp/zim"         # with `path`: the daemon clones it there
//! path = "~/code/zim"                 #   if nothing is, and registers it
//! base = "origin/main"
//! copy = [".env"]
//! on_create = "npm install"
//! agent = "opus"
//! ```
//!
//! A repo's section may still say where its issues are (`profile`,
//! `team`, `project`, `pickup`), as it did before there were projects:
//! that is read as a project of the repo's name.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::pickup::Attach;
use crate::checkout::Setup;
use crate::names::{AgentName, Origin, ProfileName, TeamKey};

/// A repo's section as the file has it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct RepoEntry {
    pub origin: Option<Origin>,
    pub path: Option<PathBuf>,
    pub base: Option<String>,
    pub copy: Vec<String>,
    pub on_create: Option<String>,
    pub agent: Option<AgentName>,
    /// The rest are a project of the repo's name.
    pub profile: Option<ProfileName>,
    pub team: Option<TeamKey>,
    pub project: Option<String>,
    pub pickup: Option<Vec<Attach>>,
}

impl RepoEntry {
    /// Whether it says anything about Linear: if it does, it is a
    /// project too.
    pub fn is_in_linear(&self) -> bool {
        self.profile.is_some()
            || self.team.is_some()
            || self.project.is_some()
            || self.pickup.is_some()
    }

    pub fn checkout(&self) -> RepoConfig {
        RepoConfig {
            origin: self.origin.clone(),
            path: self.path.clone(),
            base: self.base.clone(),
            copy: self.copy.clone(),
            on_create: self.on_create.clone(),
            agent: self.agent.clone(),
        }
    }
}

/// A checkout's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoConfig {
    /// The repo on its host. With `path`, the config declares the repo:
    /// the daemon clones it there if nothing is, and registers it.
    pub origin: Option<Origin>,
    /// Where its checkout is on this machine, in full; `~` is the home
    /// directory. Given with `origin` or not at all.
    pub path: Option<PathBuf>,
    /// What new branches fork from: `origin/main`. Unset: the remote's
    /// default branch, else the main checkout's.
    pub base: Option<String>,
    /// Untracked files copied into a new worktree, from the repo root.
    pub copy: Vec<String>,
    /// Run in a new worktree, after the copy: `npm install`.
    pub on_create: Option<String>,
    /// The agent its workers run when a spawn names none.
    pub agent: Option<AgentName>,
}

impl RepoConfig {
    /// Where the config declares it is, if it does: its origin, and its
    /// checkout's path.
    pub fn declared(&self) -> Option<(&Origin, &Path)> {
        Some((self.origin.as_ref()?, self.path.as_deref()?))
    }

    /// How its new worktrees are set up.
    pub fn setup(&self) -> Setup {
        Setup {
            base: self.base.clone(),
            copy: self.copy.clone(),
            on_create: self.on_create.clone(),
        }
    }
}
