//! [`Profile`] — a Linear workspace nit works in: a key, and the team and
//! pickup rules a project in it has when it names none of its own.
//!
//! ```toml
//! [profiles.krondor]
//! key_file = "~/.config/nit/linear-krondor"   # read at each use; keep it 0600
//! team = "KRO"                                # a project's team, if it names none
//! pickup = ["bot"]                            # a project's rules, if it names none
//!
//! [projects.nit]
//! profile = "krondor"                         # the only profile, if left out
//! ```
//!
//! A profile's key is only ever its `key_file`: nit reads no key from its
//! daemon's environment.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::names::{ProfileName, RuleName, TeamKey};

/// A profile as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfileEntry {
    pub key_file: PathBuf,
    #[serde(default)]
    pub team: Option<TeamKey>,
    /// The rules, by name, of each project in it that lists none.
    #[serde(default)]
    pub pickup: Vec<RuleName>,
}

/// A Linear workspace, as one key sees it. `me` is the key's owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub(super) name: ProfileName,
    pub(super) key_file: PathBuf,
    pub(super) team: Option<TeamKey>,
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
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.name)
    }
}
