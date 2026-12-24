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
//! A profile may have a **standing worker**: one long-lived session in a
//! directory of its own, which is who you talk to when you talk to the
//! profile.
//!
//! ```toml
//! [profiles.krondor]
//! home = "~/repos/k-corp"                     # where its standing worker sits
//! dirs = ["~/Dropbox/krondor"]                # other directories it may use
//! prompt_file = "~/.config/nit/krondor.md"    # its standing instructions, read at each start
//! telegram = { token_file = "~/.config/nit/telegram-krondor", user = 123456789 }
//! ```
//!
//! Its home is a place nit knows by the profile's name, beside the repos,
//! and its worker is on [`STANDING`] there (`krondor home`, wherever a
//! worker is named). nit makes the directory if nothing is there, and
//! otherwise never writes into a home, and never removes one. With
//! `telegram`, a bot of the profile's own is how its one `user` talks to
//! the standing worker from a phone. `[[profiles.<name>.schedules]]` are
//! what nit says to it by the clock (see `schedule`).
//!
//! A repo's entry under `spawn` says where its issues are in Linear: it is
//! read as a project of the repo's name (see `project`). A repo is one
//! profile's. An entry with `home = true` is no repo's: its issues are
//! worked in the profile's home, by workers beside the standing one.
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
use super::schedule::{Schedule, ScheduleEntry};
use crate::names::{AgentName, Branch, ProfileName, RepoName, RuleName, TeamKey};

/// What a profile's standing worker is on, where a worktree's worker is
/// on its branch: its home has no branches.
pub const STANDING: &str = "home";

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
    #[serde(default)]
    pub home: Option<PathBuf>,
    #[serde(default)]
    pub dirs: Vec<PathBuf>,
    #[serde(default)]
    pub prompt_file: Option<PathBuf>,
    #[serde(default)]
    pub telegram: Option<TelegramEntry>,
    #[serde(default)]
    pub schedules: Vec<ScheduleEntry>,
}

/// A profile's Telegram bot as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TelegramEntry {
    pub token_file: PathBuf,
    pub user: i64,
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
    pub(super) home: Option<Home>,
}

/// Where a profile's standing worker sits, and any on work that belongs
/// to no repo, and what they are given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    /// What nit calls the place, beside the repos: the profile's name.
    pub(super) place: RepoName,
    pub(super) path: PathBuf,
    pub(super) dirs: Vec<PathBuf>,
    pub(super) prompt_file: Option<PathBuf>,
    pub(super) telegram: Option<Telegram>,
    pub(super) schedules: Vec<Schedule>,
}

/// The Telegram bot a profile's standing worker is talked to through:
/// the bot's own, and the one person it listens to and writes to. What
/// anyone else sends it is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Telegram {
    pub(super) token_file: PathBuf,
    pub(super) user: i64,
}

impl Telegram {
    /// The file holding the bot's token, read at each use.
    pub fn token_file(&self) -> &Path {
        &self.token_file
    }

    /// The Telegram user's id (a number, not a `@name`: names change
    /// hands). Their private chat with the bot has the same id.
    pub fn user(&self) -> i64 {
        self.user
    }
}

impl Home {
    /// What nit calls the place, beside the repos: the profile's name.
    pub fn place(&self) -> &RepoName {
        &self.place
    }

    /// The directory its workers' sessions run in.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The other directories its workers may use.
    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// The file holding its standing instructions, read at each start.
    pub fn prompt_file(&self) -> Option<&Path> {
        self.prompt_file.as_deref()
    }

    /// The Telegram bot its standing worker is talked to through, if
    /// the profile has one.
    pub fn telegram(&self) -> Option<&Telegram> {
        self.telegram.as_ref()
    }

    /// What nit says to its standing worker by the clock.
    pub fn schedules(&self) -> &[Schedule] {
        &self.schedules
    }

    /// What its standing worker is on there.
    pub fn standing() -> Branch {
        Branch::parse(STANDING).expect("the standing worker's name is a branch name")
    }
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

    /// Where its standing worker sits, if it has one.
    pub fn home(&self) -> Option<&Home> {
        self.home.as_ref()
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.name)
    }
}
