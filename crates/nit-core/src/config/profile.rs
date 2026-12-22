//! [`Profile`] — who works: a Linear workspace (a key and a team), the
//! agent its workers run, the rules its issues are picked up by, and the
//! repos it spawns in.
//!
//! ```toml
//! [profiles.krondor]
//! key_file = "~/.config/nit/linear-krondor"   # read at each use; keep it 0600
//! team = "KRO"                                # its repos' team, unless one says
//! agent = "opus"                              # what a spawn in its repos runs, if
//!                                             #   neither it nor the repo names one
//!
//! [[profiles.krondor.rules]]                  # its rules, tried in this order
//! name = "hard"
//! labels = ["hard"]                           # no agent named: the profile's
//!
//! [[profiles.krondor.rules]]
//! name = "bot"
//! agent = "sonnet"
//! labels = ["bot"]
//!
//! [profiles.krondor.spawn]                    # the repos it works in, by name
//! nit = { linear_project = "nit" }
//! pack = { linear_project = "pack", rules = ["bot"] }   # only these of its rules
//! ```
//!
//! A repo's entry under `spawn` says where its issues are in Linear: it is
//! read as a project of the repo's name (see `project`). A repo is one
//! profile's.
//!
//! The older way to say the same is still read: rules under `[rules]`, a
//! profile's `pickup` listing them, and `[projects.<name>]`. A profile
//! says its rules and repos one way or the other, never both.
//!
//! A profile's key is only ever its `key_file`: nit reads no key from its
//! daemon's environment.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::pickup::OwnRule;
use super::project::SpawnEntry;
use crate::names::{AgentName, ProfileName, RepoName, RuleName, TeamKey};

/// A profile as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfileEntry {
    pub key_file: PathBuf,
    #[serde(default)]
    pub team: Option<TeamKey>,
    /// The rules under `[rules]`, by name, of each `[projects.<name>]` in
    /// it that lists none.
    #[serde(default)]
    pub pickup: Vec<RuleName>,
    #[serde(default)]
    pub agent: Option<AgentName>,
    /// Its own rules, in the order they are tried.
    #[serde(default)]
    pub rules: Vec<OwnRule>,
    /// The repos it spawns in, by name.
    #[serde(default)]
    pub spawn: BTreeMap<RepoName, SpawnEntry>,
}

impl ProfileEntry {
    /// Whether it says its rules and repos itself, under `rules` and
    /// `spawn`.
    pub fn owns(&self) -> bool {
        !self.rules.is_empty() || !self.spawn.is_empty()
    }
}

/// A Linear workspace, as one key sees it. `me` is the key's owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub(super) name: ProfileName,
    pub(super) key_file: PathBuf,
    pub(super) team: Option<TeamKey>,
    pub(super) agent: Option<AgentName>,
}

impl Profile {
    /// Its name under `[profiles]`.
    pub fn name(&self) -> &ProfileName {
        &self.name
    }

    /// The file holding its key, read at each use.
    pub fn key_file(&self) -> &Path {
        &self.key_file
    }

    /// The team a project in it is in when the project names none.
    pub fn team(&self) -> Option<&TeamKey> {
        self.team.as_ref()
    }

    /// The agent a spawn in one of its repos runs when neither the spawn
    /// nor the repo names one.
    pub fn agent(&self) -> Option<&AgentName> {
        self.agent.as_ref()
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.name)
    }
}
