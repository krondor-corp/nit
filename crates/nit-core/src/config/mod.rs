//! Everything the user sets, in one place: what `nit config` reads
//! and changes.
//!
//! * [`Config`] is the config file, `config.toml`: the harnesses and
//!   agents on this machine, its repos, and the projects in Linear whose
//!   issues are worked in them, with their pickup rules. It is checked
//!   whole when read, so a mistake is refused there, not found at a
//!   spawn.
//! * [`SystemPrompt`] is what every worker's agent is told first.
//! * [`Hooks`] are nit's hooks in a harness's own settings.
//!
//! ```toml
//! default = "opus"                    # the agent a spawn gets if it names none
//! max_workers = 3                     # the most picked-up workers at once
//! mux = "tmux"                        # where workers' sessions go: rex (if left out) or tmux
//!
//! [harnesses.work]
//! provider = "claude-code"            # or "antigravity" (`agy`), which has no config_dir
//! config_dir = "~/.claude-work"       # the user's own, if left out
//! bin = "claude"                      # the provider's own, if left out
//!
//! [harnesses.agy]
//! provider = "antigravity"
//! key_file = "~/.config/nit/gemini-key"   # its API key, read at each start
//!
//! [agents.opus]
//! harness = "work"
//! model = "opus"                      # the harness's own, if left out
//! effort = "high"                     # low | medium | high | xhigh | max
//! args = ["--verbose"]                # added to every start
//! env = { FOO = "bar" }               # set for the session
//!
//! [rules.bot]                         # see `pickup`
//! agent = "opus"
//! labels = ["bot"]
//!
//! [profiles.krondor]                  # see `profile`: one Linear workspace
//! key_file = "~/.config/nit/linear-krondor"
//! team = "KRO"
//! pickup = ["bot"]                    # its projects' rules, unless they name their own
//!                                     # (or its own `rules` and `spawn`: see `profile`)
//!
//! [repos.zim]                         # see `repo`: a checkout
//! origin = "krondor-corp/zim"         # with `path`: the daemon clones it there
//! path = "~/code/zim"                 #   if nothing is, and registers it
//! base = "origin/main"
//!
//! [projects.zim]                      # see `project`: where issues are in Linear
//! profile = "krondor"                 # the only profile, if left out
//! linear_project = "zim"
//! repo = "zim"                        # where its issues are worked, if here
//! ```
//!
//! With no harnesses listed there is one, `claude`. With no agents listed
//! there is one for each harness, by the harness's name. With no
//! profiles, nit is in no Linear workspace, and has no projects.
//!
//! Settings the config no longer has are refused by name, saying what
//! replaces them (see `removed`).

mod agent;
mod harness;
mod hooks;
mod mcp;
mod pickup;
mod profile;
mod project;
mod removed;
mod repo;
mod schedule;
mod step;
mod system_prompt;
mod template;
mod transcript;

use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::Deserialize;
use toml::Table;

use crate::names::{
    AgentName, HarnessName, Origin, ProfileName, ProjectName, RepoName, RuleName, TeamKey,
};
use crate::sh;

pub use agent::{Agent, Effort};
pub use harness::{FoundSession, Harness, HarnessError, Provider, ProviderError, Session, Version};
pub use hooks::{Hooks, HooksError, Installed, Reported, WORKER_ENV};
pub use mcp::{Mcp, McpError};
pub use pickup::{Assign, Attached, Candidate, Conditions, Meets, Person, Priority, Rule};
use profile::ProfileEntry;
pub use profile::{Home, Profile, Telegram, STANDING};
pub use project::Project;
use project::ProjectEntry;
pub use repo::RepoConfig;
use repo::RepoEntry;
pub use schedule::{Cron, Minute, Prompt, Schedule};

pub use system_prompt::{Facts, HomeFacts, SystemPrompt, SystemPromptError};
pub use template::TEMPLATE;
pub use transcript::{Transcribed, TranscriptError, Usage};

/// How many workers pickup runs at once when the config doesn't say.
pub const DEFAULT_MAX_WORKERS: u32 = 3;

/// The harness, and so the agent, there is when none is configured.
pub const BUILTIN: &str = "claude";

fn builtin_harness() -> HarnessName {
    HarnessName::parse(BUILTIN).expect("the built-in name is a harness name")
}

fn builtin_agent() -> AgentName {
    AgentName::parse(BUILTIN).expect("the built-in name is an agent name")
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{path}: {error}")]
    Io { path: PathBuf, error: io::Error },
    #[error("{path}: {msg}")]
    Invalid { path: PathBuf, msg: String },
    #[error("there is no agent `{name}` on this machine: there is {known} ({path})")]
    Unknown {
        name: AgentName,
        known: String,
        path: PathBuf,
    },
    #[error("there is no Linear profile `{name}`: there is {known} ({path})")]
    NoProfile {
        name: ProfileName,
        known: String,
        path: PathBuf,
    },
    #[error("there is no project `{name}`: there is {known} ({path})")]
    NoProject {
        name: ProjectName,
        known: String,
        path: PathBuf,
    },
    #[error(
        "no project names the repo `{repo}`: add one with `repo = \"{repo}\"` under \
         [projects] ({path})"
    )]
    Unplaced { repo: RepoName, path: PathBuf },
    #[error(
        "no project is worked in the home of the profile `{profile}`: say `home = true` in one \
         of its projects ({path})"
    )]
    Workless { profile: ProfileName, path: PathBuf },
    #[error("the repo `{repo}` has more than one project ({known}): name one ({path})")]
    SeveralProjects {
        repo: RepoName,
        known: String,
        path: PathBuf,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HarnessEntry {
    provider: Provider,
    #[serde(default)]
    bin: Option<String>,
    #[serde(default)]
    config_dir: Option<PathBuf>,
    #[serde(default)]
    key_file: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    default: Option<AgentName>,
    harnesses: BTreeMap<HarnessName, HarnessEntry>,
    agents: BTreeMap<AgentName, Agent>,
    max_workers: Option<u32>,
    profiles: BTreeMap<ProfileName, ProfileEntry>,
    mux: Option<MuxKind>,
    rules: BTreeMap<RuleName, Rule>,
    repos: BTreeMap<RepoName, RepoEntry>,
    projects: BTreeMap<ProjectName, ProjectEntry>,
}

/// A multiplexer nit can put workers' sessions in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MuxKind {
    Rex,
    Tmux,
}

impl MuxKind {
    /// Its name, which is also the program it is run as.
    pub const fn as_str(self) -> &'static str {
        match self {
            MuxKind::Rex => "rex",
            MuxKind::Tmux => "tmux",
        }
    }
}

impl fmt::Display for MuxKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a multiplexer nit knows: use `rex` or `tmux`")]
pub struct MuxKindParseError(String);

impl FromStr for MuxKind {
    type Err = MuxKindParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "rex" => Ok(MuxKind::Rex),
            "tmux" => Ok(MuxKind::Tmux),
            other => Err(MuxKindParseError(other.to_string())),
        }
    }
}

/// The harnesses and agents on this machine, and which agent a spawn
/// gets when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    path: PathBuf,
    default: AgentName,
    harnesses: BTreeMap<HarnessName, Harness>,
    agents: BTreeMap<AgentName, Agent>,
    /// The most picked-up workers at once.
    max_workers: u32,
    /// Checkouts' settings, by the repo's name.
    repos: BTreeMap<RepoName, RepoConfig>,
    /// Where issues are in Linear.
    projects: BTreeMap<ProjectName, Project>,
    /// The Linear workspaces, by name.
    profiles: Vec<Profile>,
    mux: Option<MuxKind>,
}

impl Config {
    /// The config in the file at `path`. A file that isn't there is
    /// not an error: there is `claude`.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(path, &text),
            Err(e) if e.kind() == ErrorKind::NotFound => Self::parse(path, ""),
            Err(error) => Err(ConfigError::Io {
                path: path.to_path_buf(),
                error,
            }),
        }
    }

    /// Read `text` as the file at `path`. A mistake in it is refused
    /// here, not found at a spawn.
    pub fn parse(path: &Path, text: &str) -> Result<Self, ConfigError> {
        let invalid = |msg: String| ConfigError::Invalid {
            path: path.to_path_buf(),
            msg,
        };
        let table: Table = toml::from_str(text).map_err(|e| invalid(e.to_string()))?;
        if let Some(why) = removed::refused(&table) {
            return Err(invalid(why));
        }
        let file: File = table.try_into().map_err(|e| invalid(e.to_string()))?;

        let mut harnesses = BTreeMap::new();
        for (name, entry) in file.harnesses {
            let bin = entry
                .bin
                .unwrap_or_else(|| entry.provider.bin().to_string());
            if bin.trim().is_empty() {
                return Err(invalid(format!("harnesses.{name}: `bin` is empty")));
            }
            if entry.config_dir.is_some() && entry.provider.config_env().is_none() {
                return Err(invalid(format!(
                    "harnesses.{name}: {} has no `config_dir` to set: it has one config, the \
                     account's",
                    entry.provider.title()
                )));
            }
            let config_dir = match entry.config_dir {
                Some(dir) => Some(home_resolved(&dir).ok_or_else(|| {
                    invalid(format!(
                        "harnesses.{name}: `config_dir` starts with ~ and HOME is not set"
                    ))
                })?),
                None => None,
            };
            if entry.key_file.is_some() && entry.provider.key_env().is_none() {
                return Err(invalid(format!(
                    "harnesses.{name}: {} has no `key_file` to set: it runs as the login in its \
                     config directory",
                    entry.provider.title()
                )));
            }
            let key_file = match entry.key_file {
                Some(file) => Some(home_resolved(&file).ok_or_else(|| {
                    invalid(format!(
                        "harnesses.{name}: `key_file` starts with ~ and HOME is not set"
                    ))
                })?),
                None => None,
            };
            harnesses.insert(
                name,
                Harness {
                    provider: entry.provider,
                    bin,
                    config_dir,
                    key_file,
                },
            );
        }
        if harnesses.is_empty() {
            harnesses.insert(builtin_harness(), Harness::of(Provider::ClaudeCode));
        }

        let mut agents = file.agents;
        if agents.is_empty() {
            for name in harnesses.keys() {
                // An agent of the harness's own name. The two kinds of
                // name allow the same characters.
                let agent = Agent {
                    harness: name.clone(),
                    model: None,
                    effort: None,
                    args: Vec::new(),
                    env: BTreeMap::new(),
                };
                let called = AgentName::parse(name.as_str()).map_err(|e| invalid(e.to_string()))?;
                agents.insert(called, agent);
            }
        }
        for (name, agent) in &agents {
            if !harnesses.contains_key(&agent.harness) {
                return Err(invalid(format!(
                    "agents.{name}: there is no harness `{}`",
                    agent.harness
                )));
            }
            if agent.model.as_deref().is_some_and(|m| m.trim().is_empty()) {
                return Err(invalid(format!("agents.{name}: `model` is empty")));
            }
            if let Some(bad) = agent.env.keys().find(|key| !is_variable(key)) {
                return Err(invalid(format!(
                    "agents.{name}.env: `{bad}` is not a variable name"
                )));
            }
        }

        let only = (agents.len() == 1)
            .then(|| agents.keys().next().cloned())
            .flatten();
        let default =
            match (file.default, only) {
                (Some(name), _) if agents.contains_key(&name) => name,
                (Some(name), _) => {
                    return Err(invalid(format!(
                        "`default = \"{name}\"` names an agent that isn't listed"
                    )))
                }
                (None, Some(only)) => only,
                (None, None) if agents.contains_key(&builtin_agent()) => builtin_agent(),
                (None, None) => return Err(invalid(
                    "there is more than one agent and none is `claude`: say which with `default`"
                        .to_string(),
                )),
            };
        if file.max_workers == Some(0) {
            return Err(invalid(
                "max_workers is 0: pickup would never start anything. Leave pickup rules out \
                 instead"
                    .to_string(),
            ));
        }
        for (name, rule) in &file.rules {
            if !agents.contains_key(&rule.agent) {
                return Err(invalid(format!(
                    "rules.{name}: there is no agent `{}`",
                    rule.agent
                )));
            }
        }
        let profiles = read_profiles(&file.profiles, &invalid)?;
        // Each profile's own rules, with its agent (else the machine's
        // default) for a rule that names none.
        let mut own: BTreeMap<&ProfileName, Vec<Attached>> = BTreeMap::new();
        for (name, entry) in &file.profiles {
            pickup::attach(&entry.pickup, &file.rules)
                .map_err(|why| invalid(format!("profiles.{name}.pickup: {why}")))?;
            if !entry.pickup.is_empty() && entry.owns() {
                return Err(invalid(format!(
                    "profiles.{name}: `pickup` lists rules under [rules], and `rules` and \
                     `spawn` are its own: say its rules one way"
                )));
            }
            if let Some(agent) = entry.agent.as_ref().filter(|a| !agents.contains_key(*a)) {
                return Err(invalid(format!(
                    "profiles.{name}: there is no agent `{agent}`"
                )));
            }
            let rules = pickup::own(&entry.rules, entry.agent.as_ref().unwrap_or(&default))
                .map_err(|why| invalid(format!("profiles.{name}.rules: {why}")))?;
            for attached in &rules {
                if !agents.contains_key(&attached.rule.agent) {
                    return Err(invalid(format!(
                        "profiles.{name}.rules, rule {}: there is no agent `{}`",
                        attached.name, attached.rule.agent
                    )));
                }
            }
            own.insert(name, rules);
        }
        let mut repos = BTreeMap::new();
        for (repo, mut entry) in file.repos {
            match (&entry.origin, entry.path.take()) {
                (Some(_), Some(path)) => {
                    let path = home_resolved(&path)
                        .ok_or_else(|| invalid(format!("repos.{repo}.path: `~` needs HOME set")))?;
                    if !path.is_absolute() {
                        return Err(invalid(format!(
                            "repos.{repo}.path: `{}` is not absolute: give the checkout's path \
                             in full",
                            path.display()
                        )));
                    }
                    entry.path = Some(path);
                }
                (None, None) => {}
                (Some(_), None) => {
                    return Err(invalid(format!(
                        "repos.{repo}: `origin` needs the `path` its checkout is at"
                    )))
                }
                (None, Some(_)) => {
                    return Err(invalid(format!(
                        "repos.{repo}: `path` needs the `origin` it is a checkout of"
                    )))
                }
            }
            // Copied from the repo's root into a worktree: a path that is
            // absolute, or climbs out, would be copied onto itself or
            // written somewhere else.
            let outside = |path: &&String| {
                Path::new(path.as_str()).is_absolute() || path.split('/').any(|part| part == "..")
            };
            if let Some(path) = entry.copy.iter().find(outside) {
                return Err(invalid(format!(
                    "repos.{repo}.copy: `{path}` is not a path inside the repo"
                )));
            }
            if let Some(agent) = entry.agent.as_ref().filter(|a| !agents.contains_key(*a)) {
                return Err(invalid(format!(
                    "repos.{repo}: there is no agent `{agent}`"
                )));
            }
            repos.insert(repo, entry.checkout());
        }
        for profile in &profiles {
            let Some(home) = profile.home() else {
                continue;
            };
            if repos.contains_key(home.place()) {
                return Err(invalid(format!(
                    "profiles.{name}.home: there is a repo `{name}` too, and a profile's home \
                     is known by the profile's name: rename one",
                    name = profile.name()
                )));
            }
            let taken = repos
                .iter()
                .find(|(_, repo)| repo.path.as_deref() == Some(home.path()));
            if let Some((repo, _)) = taken {
                return Err(invalid(format!(
                    "profiles.{}.home: {} is the repo `{repo}`'s checkout: a standing worker \
                     sits in a directory of its own, above its repos or apart from them",
                    profile.name(),
                    home.path().display()
                )));
            }
        }
        let is_agent = |name: &AgentName| agents.contains_key(name);
        let mut projects = BTreeMap::new();
        for (name, entry) in file.projects {
            let project = entry
                .check(name, &profiles, &file.profiles, &file.rules, &is_agent)
                .map_err(invalid)?;
            projects.insert(project.name.clone(), project);
        }
        for profile in &profiles {
            let entry = &file.profiles[profile.name()];
            for (repo, spawn) in &entry.spawn {
                let project = spawn
                    .check(repo, profile, &own[profile.name()], &|name| {
                        repos.contains_key(name)
                    })
                    .map_err(&invalid)?;
                if let Some(other) = projects.get(&project.name) {
                    return Err(invalid(format!(
                        "profiles.{}.spawn.{repo}: the profile `{}` has `{repo}` already: a \
                         repo is one profile's, and so is a project's name",
                        profile.name(),
                        other.profile.name()
                    )));
                }
                projects.insert(project.name.clone(), project);
            }
        }
        // A home is no repo to name: a project says it is worked in its
        // own profile's with `home`, and never in another's.
        for project in projects.values().filter(|p| p.home().is_none()) {
            let home = profiles
                .iter()
                .filter_map(Profile::home)
                .find(|home| project.repo.as_ref() == Some(home.place()));
            if let Some(home) = home {
                return Err(invalid(format!(
                    "the project `{}` names the repo `{place}`, which is the home of the \
                     profile `{place}`: only a project of that profile is worked there, and it \
                     says so with `home = true`",
                    project.name,
                    place = home.place()
                )));
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            default,
            harnesses,
            agents,
            max_workers: file.max_workers.unwrap_or(DEFAULT_MAX_WORKERS),
            repos,
            projects,
            profiles,
            mux: file.mux,
        })
    }

    /// Replace the file at `path` with `text`, if `text` reads. The file
    /// workers are spawned from is only ever one that does.
    pub fn save(path: &Path, text: &str) -> Result<Self, ConfigError> {
        let agents = Self::parse(path, text)?;
        let io = |error| ConfigError::Io {
            path: path.to_path_buf(),
            error,
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let partial = path.with_extension("toml.nit-partial");
        fs::write(&partial, text).map_err(io)?;
        fs::rename(&partial, path).map_err(io)?;
        Ok(agents)
    }

    /// Every Linear profile, by name.
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// The profile called `name`.
    pub fn profile(&self, name: &ProfileName) -> Result<&Profile, ConfigError> {
        self.profiles
            .iter()
            .find(|p| p.name() == name)
            .ok_or_else(|| ConfigError::NoProfile {
                name: name.clone(),
                known: self.known_profiles(),
                path: self.path.clone(),
            })
    }

    /// Every project, by name.
    pub fn projects(&self) -> impl Iterator<Item = &Project> {
        self.projects.values()
    }

    /// The project called `name`.
    pub fn project(&self, name: &ProjectName) -> Result<&Project, ConfigError> {
        self.projects
            .get(name)
            .ok_or_else(|| ConfigError::NoProject {
                name: name.clone(),
                known: match self.projects.is_empty() {
                    true => "none".to_string(),
                    false => Self::each(self.projects.keys()),
                },
                path: self.path.clone(),
            })
    }

    /// The projects whose issues are worked in `repo`: a repo, or a
    /// profile's home, by its place's name.
    pub fn projects_in(&self, repo: &RepoName) -> Vec<&Project> {
        self.projects
            .values()
            .filter(|project| project.repo.as_ref() == Some(repo))
            .collect()
    }

    /// The one project whose issues are worked in `repo`: what a call
    /// that names a repo and no project means. Refused if there is none,
    /// or more than one.
    pub fn project_in(&self, repo: &RepoName) -> Result<&Project, ConfigError> {
        match self.projects_in(repo).as_slice() {
            [one] => Ok(one),
            [] => Err(match self.home_at(repo) {
                Some(profile) => ConfigError::Workless {
                    profile: profile.name().clone(),
                    path: self.path.clone(),
                },
                None => ConfigError::Unplaced {
                    repo: repo.clone(),
                    path: self.path.clone(),
                },
            }),
            several => Err(ConfigError::SeveralProjects {
                repo: repo.clone(),
                known: Self::each(several.iter().map(|p| &p.name)),
                path: self.path.clone(),
            }),
        }
    }

    /// The profiles the config places a team of key `team` in: as its
    /// default team, or a project's in it. A workspace may have teams the
    /// config never mentions: this is only what it says.
    pub fn profiles_with_team(&self, team: &TeamKey) -> Vec<&Profile> {
        self.profiles
            .iter()
            .filter(|profile| {
                profile.team() == Some(team)
                    || self
                        .projects
                        .values()
                        .any(|project| &project.team == team && &project.profile == *profile)
            })
            .collect()
    }

    /// The profiles an issue of `team` worked in `repo` may be in, by what
    /// the config says: in a profile's home, that profile; else the one
    /// of the repo's projects (those in `team` first, where they are in
    /// more than one); else the only profile, or those the config puts
    /// `team` in. Every profile, where it says nothing.
    pub fn profiles_for(&self, repo: &RepoName, team: &TeamKey) -> Vec<&Profile> {
        if let Some(profile) = self.home_at(repo) {
            return vec![profile];
        }
        let projects = self.projects_in(repo);
        let in_team: Vec<_> = projects.iter().filter(|p| &p.team == team).collect();
        let candidates: Vec<&Profile> = match in_team.is_empty() {
            true => projects.iter().map(|p| &p.profile).collect(),
            false => in_team.iter().map(|p| &p.profile).collect(),
        };
        let mut profiles: Vec<&Profile> = Vec::new();
        for profile in candidates {
            if !profiles.contains(&profile) {
                profiles.push(profile);
            }
        }
        if profiles.len() == 1 {
            return profiles;
        }
        let placed = self.profiles_with_team(team);
        match (self.profiles.len(), placed.is_empty()) {
            (0 | 1, _) | (_, true) => self.profiles.iter().collect(),
            _ => placed,
        }
    }

    /// Whether any project has rules: if none has, pickup has nothing to
    /// do.
    pub fn picks_up(&self) -> bool {
        self.projects.values().any(|p| !p.pickup.is_empty())
    }

    /// The most workers pickup runs at once.
    pub fn max_workers(&self) -> u32 {
        self.max_workers
    }

    fn each<T: fmt::Display>(names: impl Iterator<Item = T>) -> String {
        names
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn known_profiles(&self) -> String {
        match self.profiles.is_empty() {
            true => "none".to_string(),
            false => Self::each(self.profiles.iter().map(Profile::name)),
        }
    }

    /// The multiplexer workers' sessions go in, if the file says. Read
    /// when the daemon starts: a change takes a restart.
    pub fn mux(&self) -> Option<MuxKind> {
        self.mux
    }

    /// `repo`'s settings as a checkout: its section, or the defaults
    /// without one.
    pub fn repo(&self, repo: &RepoName) -> RepoConfig {
        self.repos.get(repo).cloned().unwrap_or_default()
    }

    /// The repos the config declares: each one's name, origin and
    /// checkout's path.
    pub fn declared(&self) -> impl Iterator<Item = (&RepoName, &Origin, &Path)> {
        self.repos
            .iter()
            .filter_map(|(name, repo)| repo.declared().map(|(origin, path)| (name, origin, path)))
    }

    /// The profile `repo` is worked under: the one its projects are in,
    /// where they are all in one.
    pub fn profile_of(&self, repo: &RepoName) -> Option<&Profile> {
        let mut profiles = self.projects_in(repo).into_iter().map(|p| &p.profile);
        let first = profiles.next()?;
        profiles.all(|other| other == first).then_some(first)
    }

    /// The profile whose home is the place `place`.
    pub fn home_at(&self, place: &RepoName) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|profile| profile.home().is_some_and(|home| home.place() == place))
    }

    /// The profiles that have a home, and so a standing worker.
    pub fn homes(&self) -> impl Iterator<Item = (&Profile, &Home)> {
        self.profiles
            .iter()
            .filter_map(|profile| Some((profile, profile.home()?)))
    }

    /// The agent a spawn in `repo` runs when it names none. The nearest
    /// that is set wins: the repo's, its profile's, then the machine's
    /// default. A profile's home is a place of its own: its workers run
    /// the profile's.
    pub fn agent_in(&self, repo: &RepoName) -> &AgentName {
        let repos = self.repos.get(repo).and_then(|r| r.agent.as_ref());
        let profile = || self.home_at(repo).or_else(|| self.profile_of(repo));
        repos
            .or_else(|| profile().and_then(Profile::agent))
            .unwrap_or(&self.default)
    }

    /// The file these came from, whether or not it exists.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The name of the agent a spawn gets when it names none.
    pub fn default_name(&self) -> &AgentName {
        &self.default
    }

    pub fn get(&self, name: &AgentName) -> Result<&Agent, ConfigError> {
        self.agents.get(name).ok_or_else(|| ConfigError::Unknown {
            name: name.clone(),
            known: self
                .agents
                .keys()
                .map(|known| format!("`{known}`"))
                .collect::<Vec<_>>()
                .join(", "),
            path: self.path.clone(),
        })
    }

    /// The harness `agent` runs in. Every agent here has one.
    pub fn harness_of(&self, agent: &Agent) -> &Harness {
        &self.harnesses[&agent.harness]
    }

    /// Every agent, by name.
    pub fn agents(&self) -> impl Iterator<Item = (&AgentName, &Agent)> {
        self.agents.iter()
    }

    /// Every harness, by name.
    pub fn harnesses(&self) -> impl Iterator<Item = (&HarnessName, &Harness)> {
        self.harnesses.iter()
    }

    /// The `sh` line that starts `agent`, without a prompt: its
    /// variables, its harness's program, its model, how hard it thinks,
    /// then its own arguments.
    ///
    /// NOTE(canonical): the one place an agent becomes a command line.
    pub fn line(&self, agent: &Agent) -> String {
        let harness = self.harness_of(agent);
        let provider = harness.provider();
        let mut words = Vec::new();
        if let (Some(variable), Some(dir)) = (provider.config_env(), harness.config_dir()) {
            let dir = sh::quote(&dir.to_string_lossy());
            words.push(format!("{variable}={dir}"));
        }
        for (name, value) in &agent.env {
            words.push(format!("{name}={}", sh::quote(value)));
        }
        words.push(sh::quote(harness.bin()));
        if let Some(model) = &agent.model {
            words.extend(provider.model_args(model).iter().map(|arg| sh::quote(arg)));
        }
        if let Some(effort) = agent.effort {
            words.extend(
                provider
                    .effort_args(effort)
                    .iter()
                    .map(|arg| sh::quote(arg)),
            );
        }
        words.extend(agent.args.iter().map(|arg| sh::quote(arg)));
        words.join(" ")
    }
}

/// The Linear profiles `entries` define.
fn read_profiles(
    entries: &BTreeMap<ProfileName, ProfileEntry>,
    invalid: &dyn Fn(String) -> ConfigError,
) -> Result<Vec<Profile>, ConfigError> {
    entries
        .iter()
        .map(|(name, entry)| {
            let key_file = home_resolved(&entry.key_file).ok_or_else(|| {
                invalid(format!(
                    "profiles.{name}: `key_file` starts with ~ and HOME is not set"
                ))
            })?;
            Ok(Profile {
                name: name.clone(),
                key_file,
                team: entry.team.clone(),
                agent: entry.agent.clone(),
                home: read_home(name, entry, invalid)?,
            })
        })
        .collect()
}

/// Where the profile `name`'s standing worker sits, if `entry` gives it a
/// home: every path in full, and the profile named as a place is.
fn read_home(
    name: &ProfileName,
    entry: &ProfileEntry,
    invalid: &dyn Fn(String) -> ConfigError,
) -> Result<Option<Home>, ConfigError> {
    let at = format!("profiles.{name}");
    let full = |key: &str, path: &Path| {
        let path = home_resolved(path)
            .ok_or_else(|| invalid(format!("{at}.{key}: `~` needs HOME set")))?;
        match path.is_absolute() {
            true => Ok(path),
            false => Err(invalid(format!(
                "{at}.{key}: `{}` is not absolute: give the path in full",
                path.display()
            ))),
        }
    };
    let Some(home) = &entry.home else {
        let none = entry.dirs.is_empty()
            && entry.prompt_file.is_none()
            && entry.telegram.is_none()
            && entry.schedules.is_empty();
        return match none {
            true => Ok(None),
            false => Err(invalid(format!(
                "{at}: `dirs`, `prompt_file`, `telegram` and `schedules` are its standing \
                 worker's, which needs a `home` to sit in"
            ))),
        };
    };
    let place = RepoName::parse(name.as_str()).map_err(|_| {
        invalid(format!(
            "{at}.home: its home is a place nit knows by the profile's name, beside the repos, \
             and `{name}` is not a name a repo could have: use lowercase letters, digits and \
             single dashes"
        ))
    })?;
    Ok(Some(Home {
        place,
        path: full("home", home)?,
        dirs: entry
            .dirs
            .iter()
            .map(|dir| full("dirs", dir))
            .collect::<Result<_, _>>()?,
        prompt_file: entry
            .prompt_file
            .as_deref()
            .map(|file| full("prompt_file", file))
            .transpose()?,
        telegram: entry
            .telegram
            .as_ref()
            .map(|telegram| {
                // A group's or a channel's id is below zero.
                if telegram.user <= 0 {
                    return Err(invalid(format!(
                        "{at}.telegram.user: `{}` is not a person's Telegram id (a number \
                         above 0): the bot talks to one person, not a group",
                        telegram.user
                    )));
                }
                Ok(Telegram {
                    token_file: full("telegram.token_file", &telegram.token_file)?,
                    user: telegram.user,
                })
            })
            .transpose()?,
        schedules: read_schedules(&at, entry, invalid)?,
    }))
}

/// The schedules of the profile at `at`, each with a name of its own.
fn read_schedules(
    at: &str,
    entry: &ProfileEntry,
    invalid: &dyn Fn(String) -> ConfigError,
) -> Result<Vec<Schedule>, ConfigError> {
    let full = |path: &Path| match home_resolved(path) {
        Some(path) if path.is_absolute() => Ok(path),
        Some(path) => Err(format!(
            "`{}` is not absolute: give the path in full",
            path.display()
        )),
        None => Err("`~` needs HOME set".to_string()),
    };
    let mut schedules: Vec<Schedule> = Vec::new();
    for schedule in &entry.schedules {
        let name = &schedule.name;
        if schedules.iter().any(|known| known.name() == name) {
            return Err(invalid(format!("{at}.schedules: two are called `{name}`")));
        }
        let checked = schedule
            .check(&full)
            .map_err(|why| invalid(format!("{at}.schedules `{name}`: {why}")))?;
        schedules.push(checked);
    }
    Ok(schedules)
}

fn is_variable(raw: &str) -> bool {
    let mut chars = raw.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `dir` with a leading `~` as the home directory. `sh` would not expand
/// it inside the quotes it is passed in.
fn home_resolved(dir: &Path) -> Option<PathBuf> {
    match dir.strip_prefix("~") {
        Ok(rest) => {
            let home = env::var_os("HOME").filter(|v| !v.is_empty())?;
            Some(PathBuf::from(home).join(rest))
        }
        Err(_) => Some(dir.to_path_buf()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkout::Setup;

    const TWO: &str = r#"
        default = "opus"

        [harnesses.claude]
        provider = "claude-code"

        [harnesses.work]
        provider = "claude-code"
        config_dir = "/home/ada/.claude-work"

        [agents.claude]
        harness = "claude"

        [agents.opus]
        harness = "work"
        model = "opus"
        args = ["--it's"]
        env = { FOO = "a b" }
    "#;

    fn parse(text: &str) -> Result<Config, ConfigError> {
        Config::parse(Path::new("/etc/config.toml"), text)
    }

    fn line(agents: &Config, name: &str) -> String {
        agents.line(agents.get(&AgentName::parse(name).unwrap()).unwrap())
    }

    #[test]
    fn the_file_a_new_machine_starts_with_reads() {
        let agents = parse(TEMPLATE).unwrap();
        assert_eq!(agents.default_name().as_str(), "claude");
        assert_eq!(agents.harnesses().count(), 1);
    }

    #[test]
    fn effort_is_said_once_and_becomes_each_harness_s_own_arguments() {
        let agents = parse(
            "default = \"opus\"\n\
             [harnesses.claude]\nprovider = \"claude-code\"\n\
             [harnesses.agy]\nprovider = \"antigravity\"\nkey_file = \"/keys/gemini\"\n\
             [agents.opus]\nharness = \"claude\"\nmodel = \"opus\"\neffort = \"high\"\n\
             args = [\"--verbose\"]\n\
             [agents.neon]\nharness = \"agy\"\nmodel = \"gemini-4-neon-high\"\n\
             effort = \"xhigh\"\n",
        )
        .unwrap();
        assert_eq!(
            line(&agents, "opus"),
            "'claude' '--model' 'opus' '--effort' 'high' '--verbose'"
        );
        assert_eq!(
            line(&agents, "neon"),
            "'agy' '--model' 'gemini-4-neon-high' '--effort' 'xhigh'"
        );
        let neon = agents.get(&AgentName::parse("neon").unwrap()).unwrap();
        assert_eq!(
            agents.harness_of(neon).key_file(),
            Some(Path::new("/keys/gemini"))
        );
    }

    #[test]
    fn what_would_fail_much_later_is_refused_when_the_config_is_read() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        assert!(said("[repos.app]\ncopy = [\"/etc/passwd\"]\n").contains("not a path inside"));
        assert!(said("[repos.app]\ncopy = [\"../.env\"]\n").contains("not a path inside"));
        assert!(said("max_workers = 0\n").contains("max_workers is 0"));
        assert!(parse("[repos.app]\ncopy = [\"config/.env\"]\n").is_ok());
    }

    #[test]
    fn a_repo_s_section_holds_its_setup_and_agent_and_its_agent_must_be_there() {
        let config = parse(
            "[repos.app]\nbase = \"origin/main\"\ncopy = [\".env\"]\n\
             on_create = \"make\"\nagent = \"claude\"\n",
        )
        .unwrap();
        let app = config.repo(&RepoName::parse("app").unwrap());
        assert_eq!(app.agent.as_ref().map(|a| a.as_str()), Some("claude"));
        let setup = app.setup();
        assert_eq!(setup.base.as_deref(), Some("origin/main"));
        assert_eq!(setup.copy, [".env"]);
        assert_eq!(setup.on_create.as_deref(), Some("make"));
        // A repo with no section has the defaults.
        assert_eq!(
            config.repo(&RepoName::parse("other").unwrap()).setup(),
            Setup::default()
        );

        let unknown = parse("[repos.app]\nagent = \"gpt\"\n").unwrap_err();
        assert!(unknown.to_string().contains("no agent `gpt`"), "{unknown}");
    }

    #[test]
    fn a_pickup_rule_must_name_an_agent_that_is_there_and_a_team_to_look_in() {
        let keyed = "[profiles.k]\nkey_file = \"/k\"\n";
        let rules = "[rules.bot]\nagent = \"claude\"\nlabels = [\"bot\"]\n";
        let project = "[projects.app]\npickup = [\"bot\"]\n";
        let fine = parse(&format!("{keyed}team = \"KRO\"\n{rules}{project}")).unwrap();
        assert!(fine.picks_up());
        assert_eq!(fine.max_workers(), DEFAULT_MAX_WORKERS);
        assert_eq!(parse("max_workers = 7\n").unwrap().max_workers(), 7);
        assert!(!parse("").unwrap().picks_up());

        let no_team = parse(&format!("{keyed}{rules}{project}"))
            .unwrap_err()
            .to_string();
        assert!(no_team.contains("no Linear `team`"), "{no_team}");
        let unknown = "[rules.bot]\nagent = \"gpt\"\n";
        let no_agent = parse(unknown).unwrap_err().to_string();
        assert!(no_agent.contains("no agent `gpt`"), "{no_agent}");
        let typo = "[rules.bot]\nagent = \"claude\"\nlabel = [\"x\"]\n";
        assert!(parse(typo).is_err());
    }

    const PROFILES: &str = r#"
        [profiles.krondor]
        key_file = "/keys/krondor"
        team = "KRO"

        [profiles.work]
        key_file = "/keys/work"
        team = "WEB"

        [projects.nit]
        profile = "krondor"
        repo = "nit"

        [projects.app]
        profile = "work"
        team = "APP"
        repo = "app"
    "#;

    fn repo(name: &str) -> RepoName {
        RepoName::parse(name).unwrap()
    }

    fn project(name: &str) -> ProjectName {
        ProjectName::parse(name).unwrap()
    }

    /// The names of `rules`, in the order they are tried.
    fn names(rules: &[Attached]) -> Vec<&str> {
        rules.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn a_config_with_no_profiles_is_in_no_linear_workspace_and_has_no_projects() {
        let config = parse("[repos.app]\nbase = \"origin/main\"\n").unwrap();
        assert!(config.profiles().is_empty());
        assert_eq!(config.projects().count(), 0);
        let none = config.profile(&ProfileName::parse("work").unwrap());
        let none = none.unwrap_err().to_string();
        assert!(none.contains("there is none"), "{none}");
        let project = parse("[projects.app]\nteam = \"KRO\"\n")
            .unwrap_err()
            .to_string();
        assert!(project.contains("no Linear profile"), "{project}");
        assert!(project.contains("key_file"), "{project}");
    }

    #[test]
    fn a_project_is_in_the_profile_it_names_and_takes_its_team_unless_it_has_its_own() {
        let config = parse(PROFILES).unwrap();
        let nit = config.project_in(&repo("nit")).unwrap();
        assert_eq!(nit.profile.name().as_str(), "krondor");
        assert_eq!(nit.profile.key_file(), Path::new("/keys/krondor"));
        assert_eq!(nit.team.as_str(), "KRO");
        assert_eq!(nit.linear_project, None);
        assert_eq!(
            config.project_in(&repo("app")).unwrap().team.as_str(),
            "APP"
        );
        let unplaced = config.project_in(&repo("other")).unwrap_err().to_string();
        assert!(
            unplaced.contains("no project names the repo `other`"),
            "{unplaced}"
        );
        // The only profile needn't be named.
        let one =
            parse("[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n[projects.nit]\n").unwrap();
        let nit = one.project(&project("nit")).unwrap();
        assert_eq!(nit.profile.name().as_str(), "k");
    }

    #[test]
    fn a_team_key_is_placed_in_every_profile_the_config_puts_it_in() {
        let config = parse(PROFILES).unwrap();
        let names = |team: &str| -> Vec<String> {
            config
                .profiles_with_team(&TeamKey::parse(team).unwrap())
                .iter()
                .map(|p| p.to_string())
                .collect()
        };
        assert_eq!(names("KRO"), ["`krondor`"]);
        assert_eq!(names("APP"), ["`work`"]);
        assert!(names("ZIM").is_empty());
        let both = format!("{PROFILES}\n[projects.other]\nprofile = \"work\"\nteam = \"KRO\"\n");
        let config = parse(&both).unwrap();
        let both = config.profiles_with_team(&TeamKey::parse("KRO").unwrap());
        assert_eq!(both.len(), 2);
    }

    #[test]
    fn a_profile_that_isn_t_there_or_can_t_be_told_apart_is_refused() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        let unknown = said(&format!("{PROFILES}[projects.zim]\nprofile = \"home\"\n"));
        assert!(unknown.contains("no profile `home`"), "{unknown}");
        let which = said(&format!("{PROFILES}[projects.zim]\nteam = \"ZIM\"\n"));
        assert!(which.contains("say which with `profile`"), "{which}");
        let keyless = said("[profiles.k]\nteam = \"KRO\"\n");
        assert!(keyless.contains("key_file"), "{keyless}");
        // A repo has nothing in Linear to say.
        assert!(parse(&format!("{PROFILES}[repos.zim]\ncopy = [\".env\"]\n")).is_ok());
    }

    #[test]
    fn a_rule_defined_once_by_name_is_attached_to_any_number_of_projects() {
        let config = parse(
            "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n\
             [rules.bot]\nagent = \"claude\"\nlabels = [\"bot\"]\n\
             [projects.app]\nrepo = \"app\"\npickup = [\"bot\"]\n\
             [projects.api]\nrepo = \"api\"\npickup = [\"bot\"]\n",
        )
        .unwrap();
        for repo in ["app", "api"] {
            let project = config.project_in(&RepoName::parse(repo).unwrap()).unwrap();
            assert_eq!(names(&project.pickup), ["bot"]);
        }

        let said = |text: &str| parse(text).unwrap_err().to_string();
        let missing = said(
            "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n\
             [projects.app]\npickup = [\"bot\"]\n",
        );
        assert!(missing.contains("no rule `bot`"), "{missing}");
        let no_agent = said("[rules.bot]\nagent = \"gpt\"\n");
        assert!(
            no_agent.contains("rules.bot: there is no agent `gpt`"),
            "{no_agent}"
        );
        let typo = said("[rules.bot]\nagent = \"claude\"\nlabel = [\"x\"]\n");
        assert!(typo.contains("label"), "{typo}");
        let in_place = said(
            "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n\
             [projects.app]\npickup = [{ agent = \"claude\" }]\n",
        );
        assert!(in_place.contains("projects.app.pickup"), "{in_place}");
    }

    const PROJECTS: &str = r#"
        [rules.opus]
        agent = "opus"
        labels = ["hard"]

        [rules.bot]
        agent = "claude"
        labels = ["bot"]

        [profiles.krondor]
        key_file = "/keys/krondor"
        team = "KRO"
        pickup = ["opus", "bot"]

        [repos.nit]
        base = "origin/main"

        [projects.nit]
        profile = "krondor"
        linear_project = "nit"
        repo = "nit"

        [projects.nit-web]
        profile = "krondor"
        linear_project = "nit web"
        repo = "nit"
        pickup = ["bot"]

        [projects.plans]
        profile = "krondor"
        team = "PLN"
        linear_project = "Plans"
    "#;

    #[test]
    fn two_projects_feed_one_repo_each_with_its_own_rules() {
        let config = parse(&format!("{TWO}{PROJECTS}")).unwrap();
        let nit = config.project(&project("nit")).unwrap();
        let web = config.project(&project("nit-web")).unwrap();
        assert_eq!(nit.linear_project.as_deref(), Some("nit"));
        assert_eq!(web.linear_project.as_deref(), Some("nit web"));
        assert_eq!(names(&web.pickup), ["bot"]);
        let both: Vec<&str> = config
            .projects_in(&repo("nit"))
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(both, ["nit", "nit-web"]);
        // A call that names only the repo can't say which.
        let which = config.project_in(&repo("nit")).unwrap_err().to_string();
        assert!(which.contains("`nit`, `nit-web`): name one"), "{which}");
        // The repo's section is its checkout's, and nothing in Linear.
        assert_eq!(
            config.repo(&repo("nit")).base.as_deref(),
            Some("origin/main")
        );
    }

    #[test]
    fn a_profile_s_pickup_is_every_project_s_that_names_none_and_never_merged() {
        let config = parse(&format!("{TWO}{PROJECTS}")).unwrap();
        let nit = config.project(&project("nit")).unwrap();
        assert_eq!(names(&nit.pickup), ["opus", "bot"]);
        let web = config.project(&project("nit-web")).unwrap();
        assert_eq!(names(&web.pickup), ["bot"]);
        // An empty list is its own: none.
        let none = format!("{TWO}{PROJECTS}").replace("pickup = [\"bot\"]", "pickup = []");
        let config = parse(&none).unwrap();
        assert!(config
            .project(&project("nit-web"))
            .unwrap()
            .pickup
            .is_empty());
    }

    #[test]
    fn a_project_needs_no_repo_and_takes_its_team_unless_it_has_its_own() {
        let config = parse(&format!("{TWO}{PROJECTS}")).unwrap();
        let plans = config.project(&project("plans")).unwrap();
        assert_eq!(plans.repo, None);
        assert_eq!(plans.team.as_str(), "PLN");
        assert_eq!(
            config.project(&project("nit")).unwrap().team.as_str(),
            "KRO"
        );
        let both = config.profiles_with_team(&TeamKey::parse("PLN").unwrap());
        assert_eq!(both.len(), 1);
        let missing = config.project(&project("ghost")).unwrap_err().to_string();
        assert!(missing.contains("`nit`, `nit-web`, `plans`"), "{missing}");
    }

    #[test]
    fn a_project_that_can_t_be_placed_is_refused_saying_why() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        let keyed = "[profiles.k]\nkey_file = \"/k\"\n";
        let no_team = said(&format!("{keyed}[projects.p]\nlinear_project = \"P\"\n"));
        assert!(
            no_team.contains("projects.p: there is no Linear `team`"),
            "{no_team}"
        );
        let no_rule = said(&format!("{keyed}team = \"KRO\"\npickup = [\"ghost\"]\n"));
        assert!(
            no_rule.contains("profiles.k.pickup: there is no rule `ghost`"),
            "{no_rule}"
        );
    }

    const OWNED: &str = r#"
        [profiles.krondor]
        key_file = "/keys/krondor"
        team = "KRO"
        agent = "opus"

        [[profiles.krondor.rules]]
        name = "hard"
        labels = ["hard"]

        [[profiles.krondor.rules]]
        name = "bot"
        agent = "claude"
        labels = ["bot"]

        [profiles.krondor.spawn]
        nit = { linear_project = "nit" }
        pack = { linear_project = "pack", team = "PCK", rules = ["bot"] }
    "#;

    #[test]
    fn a_profile_says_its_own_rules_in_order_and_the_repos_it_spawns_in() {
        let config = parse(&format!("{TWO}{OWNED}")).unwrap();
        let nit = config.project_in(&repo("nit")).unwrap();
        assert_eq!(nit.profile.name().as_str(), "krondor");
        assert_eq!(nit.team.as_str(), "KRO");
        assert_eq!(nit.linear_project.as_deref(), Some("nit"));
        // In the order written, not by name; a rule with no agent has the
        // profile's.
        assert_eq!(names(&nit.pickup), ["hard", "bot"]);
        assert_eq!(nit.pickup[0].rule.agent.as_str(), "opus");
        assert_eq!(nit.pickup[1].rule.agent.as_str(), "claude");
        // A repo may narrow to some of them, and name its own team.
        let pack = config.project_in(&repo("pack")).unwrap();
        assert_eq!(names(&pack.pickup), ["bot"]);
        assert_eq!(pack.team.as_str(), "PCK");
        assert!(config.picks_up());
    }

    #[test]
    fn a_spawn_in_a_profile_s_repo_runs_the_profile_s_agent_unless_the_repo_names_one() {
        let config = parse(&format!("{TWO}{OWNED}[repos.pack]\nagent = \"claude\"\n")).unwrap();
        assert_eq!(config.agent_in(&repo("nit")).as_str(), "opus");
        assert_eq!(config.agent_in(&repo("pack")).as_str(), "claude");
        // A repo no profile has gets the machine's default.
        let plain = OWNED.replace("agent = \"opus\"", "");
        let config = parse(&format!("{TWO}{plain}")).unwrap();
        assert_eq!(config.agent_in(&repo("other")).as_str(), "opus");
        let config = parse(&format!(
            "{}{plain}",
            TWO.replace("default = \"opus\"", "default = \"claude\"")
        ))
        .unwrap();
        assert_eq!(config.agent_in(&repo("nit")).as_str(), "claude");
        let nit = config.project_in(&repo("nit")).unwrap();
        assert_eq!(nit.pickup[0].rule.agent.as_str(), "claude");
    }

    #[test]
    fn a_profile_s_own_rules_and_repos_that_can_t_be_are_refused_saying_why() {
        let said = |text: &str| parse(&format!("{TWO}{text}")).unwrap_err().to_string();
        let twice = said(&format!(
            "{OWNED}[profiles.work]\nkey_file = \"/w\"\nteam = \"WEB\"\n\
             [profiles.work.spawn]\nnit = {{}}\n"
        ));
        assert!(twice.contains("a repo is one profile's"), "{twice}");
        let ghost = said(&OWNED.replace("rules = [\"bot\"]", "rules = [\"ghost\"]"));
        assert!(
            ghost.contains("spawn.pack.rules: its profile has no rule `ghost`"),
            "{ghost}"
        );
        let same = said(&OWNED.replace("name = \"hard\"", "name = \"bot\""));
        assert!(same.contains("two rules are called `bot`"), "{same}");
        let agent = said(&OWNED.replace("agent = \"opus\"", "agent = \"gpt\""));
        assert!(
            agent.contains("profiles.krondor: there is no agent `gpt`"),
            "{agent}"
        );
        let both = said(&format!(
            "{}[rules.old]\nagent = \"claude\"\n",
            OWNED.replace("team = \"KRO\"", "team = \"KRO\"\npickup = [\"old\"]")
        ));
        assert!(both.contains("say its rules one way"), "{both}");
        let project = said(&format!("{OWNED}[projects.zim]\nrepo = \"zim\"\n"));
        assert!(
            project.contains("write this one under [profiles.krondor.spawn]"),
            "{project}"
        );
        let teamless = said("[profiles.k]\nkey_file = \"/k\"\n[profiles.k.spawn]\nnit = {}\n");
        assert!(teamless.contains("there is no Linear `team`"), "{teamless}");
    }

    #[test]
    fn a_profile_with_a_home_has_a_standing_worker_that_runs_its_agent() {
        let config = parse(&format!(
            "{TWO}[profiles.krondor]\nkey_file = \"/k\"\nagent = \"claude\"\n\
             home = \"/home/ada/code\"\ndirs = [\"/home/ada/Dropbox\"]\n\
             prompt_file = \"/home/ada/krondor.md\"\n\
             [profiles.work]\nkey_file = \"/w\"\n"
        ))
        .unwrap();
        let homes: Vec<_> = config.homes().collect();
        let [(profile, home)] = homes.as_slice() else {
            panic!("one home: {homes:?}");
        };
        assert_eq!(profile.name().as_str(), "krondor");
        assert_eq!(home.place().as_str(), "krondor");
        assert_eq!(home.path(), Path::new("/home/ada/code"));
        assert_eq!(home.dirs(), [PathBuf::from("/home/ada/Dropbox")]);
        assert_eq!(home.prompt_file(), Some(Path::new("/home/ada/krondor.md")));
        assert_eq!(Home::standing().as_str(), STANDING);
        // Its home is a place by the profile's name, and its worker runs
        // the profile's agent, not the machine's default.
        let place = repo("krondor");
        assert_eq!(config.home_at(&place).unwrap().name().as_str(), "krondor");
        assert_eq!(config.agent_in(&place).as_str(), "claude");
        assert!(config.home_at(&repo("work")).is_none());
    }

    #[test]
    fn a_profile_s_schedules_say_something_to_its_standing_worker_by_the_clock() {
        let config = parse(
            "[profiles.k]\nkey_file = \"/k\"\nhome = \"/h\"\n\
             [[profiles.k.schedules]]\nname = \"deps\"\ncron = \"0 6 * * 1\"\n\
             prompt = \"Check the dependencies.\"\n\
             [[profiles.k.schedules]]\nname = \"inbox\"\ncron = \"*/30 * * * *\"\n\
             prompt_file = \"/prompts/inbox.md\"\n",
        )
        .unwrap();
        let (_, home) = config.homes().next().unwrap();
        let [deps, inbox] = home.schedules() else {
            panic!("two schedules: {:?}", home.schedules());
        };
        assert_eq!(deps.name().as_str(), "deps");
        assert_eq!(deps.cron().to_string(), "0 6 * * 1");
        assert_eq!(
            deps.prompt(),
            &Prompt::Text("Check the dependencies.".into())
        );
        assert_eq!(inbox.prompt(), &Prompt::File("/prompts/inbox.md".into()));

        let said = |schedule: &str| {
            parse(&format!(
                "[profiles.k]\nkey_file = \"/k\"\nhome = \"/h\"\n\
                 [[profiles.k.schedules]]\nname = \"deps\"\n{schedule}"
            ))
            .unwrap_err()
            .to_string()
        };
        let neither = said("cron = \"0 6 * * 1\"\n");
        assert!(
            neither.contains("schedules `deps`: give what it says"),
            "{neither}"
        );
        let when = said("cron = \"0 25 * * *\"\nprompt = \"x\"\n");
        assert!(when.contains("the hour `25` is not 0 to 23"), "{when}");
        let twice = said(
            "cron = \"0 6 * * *\"\nprompt = \"x\"\n\
             [[profiles.k.schedules]]\nname = \"deps\"\ncron = \"0 7 * * *\"\nprompt = \"y\"\n",
        );
        assert!(twice.contains("two are called `deps`"), "{twice}");
        let named = parse(
            "[profiles.k]\nkey_file = \"/k\"\nhome = \"/h\"\n\
             [[profiles.k.schedules]]\nname = \"my deps\"\ncron = \"0 6 * * *\"\nprompt = \"x\"\n",
        )
        .unwrap_err()
        .to_string();
        assert!(named.contains("is not a schedule name"), "{named}");
        let group = parse(
            "[profiles.k]\nkey_file = \"/k\"\nhome = \"/h\"\n\
             telegram = { token_file = \"/t\", user = -100123 }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(group.contains("not a person's Telegram id"), "{group}");
        let homeless = parse(
            "[profiles.k]\nkey_file = \"/k\"\n\
             [[profiles.k.schedules]]\nname = \"deps\"\ncron = \"0 6 * * *\"\nprompt = \"x\"\n",
        )
        .unwrap_err()
        .to_string();
        assert!(homeless.contains("needs a `home`"), "{homeless}");
    }

    #[test]
    fn a_home_that_can_t_be_one_is_refused_saying_why() {
        let said = |profile: &str| {
            parse(&format!("[profiles.k]\nkey_file = \"/k\"\n{profile}"))
                .unwrap_err()
                .to_string()
        };
        let relative = said("home = \"code\"\n");
        assert!(
            relative.contains("profiles.k.home: `code` is not absolute"),
            "{relative}"
        );
        let homeless = said("dirs = [\"/d\"]\n");
        assert!(homeless.contains("needs a `home`"), "{homeless}");
        let dir = said("home = \"/h\"\ndirs = [\"d\"]\n");
        assert!(
            dir.contains("profiles.k.dirs: `d` is not absolute"),
            "{dir}"
        );
        let named = said("home = \"/h\"\n[repos.k]\nbase = \"origin/main\"\n");
        assert!(named.contains("there is a repo `k` too"), "{named}");
        let checkout =
            said("home = \"/code/app\"\n[repos.app]\norigin = \"a/app\"\npath = \"/code/app\"\n");
        assert!(
            checkout.contains("is the repo `app`'s checkout"),
            "{checkout}"
        );
        let shouted = parse("[profiles.Work_1]\nkey_file = \"/k\"\nhome = \"/h\"\n")
            .unwrap_err()
            .to_string();
        assert!(
            shouted.contains("not a name a repo could have"),
            "{shouted}"
        );
    }

    /// A profile `k` with a home, for what follows to be worked in.
    const HOUSED: &str = "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\nhome = \"/h\"\n";

    #[test]
    fn a_project_s_issues_may_be_worked_in_its_profile_s_home_with_its_rules_found_as_any() {
        let bot = "[rules.bot]\nagent = \"claude\"\nlabels = [\"bot\"]\n";
        let config = parse(&format!(
            "{}pickup = [\"bot\"]\n{bot}\
             [projects.jobs]\nlinear_project = \"job-search\"\nhome = true\n\
             [projects.app]\nrepo = \"app\"\n",
            HOUSED
        ))
        .unwrap();
        let jobs = config.project(&project("jobs")).unwrap();
        assert_eq!(jobs.home().unwrap().path(), Path::new("/h"));
        assert_eq!(names(&jobs.pickup), ["bot"]);
        // The home is the place it is found by, as a repo's is.
        assert_eq!(config.project_in(&repo("k")).unwrap().name, jobs.name);
        assert!(config.project(&project("app")).unwrap().home().is_none());

        // The same, where the profile says its rules and repos itself.
        let config = parse(&format!(
            "{HOUSED}[[profiles.k.rules]]\nname = \"bot\"\nlabels = [\"bot\"]\n\
             [profiles.k.spawn]\napp = {{}}\n\
             jobs = {{ linear_project = \"job-search\", home = true }}\n"
        ))
        .unwrap();
        let jobs = config.project(&project("jobs")).unwrap();
        assert_eq!(jobs.home().unwrap().path(), Path::new("/h"));
        assert_eq!(jobs.linear_project.as_deref(), Some("job-search"));
        assert_eq!(names(&jobs.pickup), ["bot"]);
        assert!(config.project(&project("app")).unwrap().home().is_none());
    }

    #[test]
    fn work_in_a_home_that_can_t_be_is_refused_saying_why() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        let both = said(&format!(
            "{HOUSED}[projects.jobs]\nrepo = \"app\"\nhome = true\n"
        ));
        assert!(both.contains("not both"), "{both}");
        let homeless = "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n";
        let none = said(&format!("{homeless}[projects.jobs]\nhome = true\n"));
        assert!(none.contains("the profile `k` has none"), "{none}");
        let none = said(&format!(
            "{homeless}[profiles.k.spawn]\njobs = {{ home = true }}\n"
        ));
        assert!(none.contains("profiles.k.spawn.jobs"), "{none}");
        assert!(none.contains("the profile `k` has none"), "{none}");
        let taken = said(&format!(
            "{HOUSED}[profiles.k.spawn]\napp = {{ home = true }}\n\
             [repos.app]\nbase = \"origin/main\"\n"
        ));
        assert!(taken.contains("there is a repo `app`"), "{taken}");
        // A home is not a repo to name, least of all another profile's.
        let named = said(&format!(
            "{HOUSED}[profiles.w]\nkey_file = \"/w\"\nteam = \"WEB\"\n\
             [projects.jobs]\nprofile = \"w\"\nrepo = \"k\"\n"
        ));
        assert!(named.contains("the home of the profile `k`"), "{named}");
        let workless = parse(HOUSED).unwrap();
        let workless = workless.project_in(&repo("k")).unwrap_err();
        assert!(workless.to_string().contains("home = true"), "{workless}");
    }

    #[test]
    fn a_config_in_the_old_shape_is_refused_saying_what_replaces_each_setting() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        let key = said("linear_key_file = \"/keys/linear\"\n");
        assert!(key.contains("/etc/config.toml"), "{key}");
        assert!(key.contains("[profiles.linear]"), "{key}");
        assert!(key.contains("key_file = \"/keys/linear\""), "{key}");
        let repo = said(
            "[rules.bot]\nagent = \"claude\"\n\
             [repos.app]\nbase = \"origin/main\"\nteam = \"KRO\"\nproject = \"App\"\n\
             pickup = [\"bot\"]\n",
        );
        assert!(repo.contains("[projects.app]"), "{repo}");
        assert!(repo.contains("linear_project = \"App\""), "{repo}");
        // What it says to write reads, once there is a profile.
        let written = "[profiles.linear]\nkey_file = \"/keys/linear\"\n\
                       [rules.bot]\nagent = \"claude\"\n\
                       [repos.app]\nbase = \"origin/main\"\n\
                       [projects.app]\nrepo = \"app\"\nteam = \"KRO\"\n\
                       linear_project = \"App\"\npickup = [\"bot\"]\n";
        let config = parse(written).unwrap();
        let app = config.project_in(&RepoName::parse("app").unwrap()).unwrap();
        assert_eq!(names(&app.pickup), ["bot"]);
    }

    #[test]
    fn a_repo_declared_by_origin_and_path_is_where_the_config_says() {
        let config = parse(
            "[repos.nit]\norigin = \"krondor-corp/nit\"\npath = \"/code/k-corp/nit\"\n\
             base = \"origin/main\"\n\
             [repos.nit-two]\norigin = \"krondor-corp/nit\"\npath = \"/code/nit-two\"\n\
             [repos.zim]\nbase = \"origin/main\"\n",
        )
        .unwrap();
        let declared: Vec<_> = config
            .declared()
            .map(|(name, origin, path)| (name.as_str(), origin.as_str(), path))
            .collect();
        assert_eq!(
            declared,
            [
                ("nit", "krondor-corp/nit", Path::new("/code/k-corp/nit")),
                ("nit-two", "krondor-corp/nit", Path::new("/code/nit-two")),
            ]
        );

        let said = |text: &str| parse(text).unwrap_err().to_string();
        let no_path = said("[repos.nit]\norigin = \"krondor-corp/nit\"\n");
        assert!(no_path.contains("needs the `path`"), "{no_path}");
        let no_origin = said("[repos.nit]\npath = \"/code/nit\"\n");
        assert!(no_origin.contains("needs the `origin`"), "{no_origin}");
        let relative = said("[repos.nit]\norigin = \"a/b\"\npath = \"code/nit\"\n");
        assert!(relative.contains("not absolute"), "{relative}");
        let bad = said("[repos.nit]\norigin = \"nit\"\npath = \"/code/nit\"\n");
        assert!(bad.contains("not an origin"), "{bad}");
    }

    #[test]
    fn with_nothing_configured_there_is_claude() {
        let agents = parse("").unwrap();
        assert_eq!(agents.default_name().as_str(), "claude");
        assert_eq!(line(&agents, "claude"), "'claude'");
        assert_eq!(agents.agents().count(), 1);
        assert_eq!(agents.harnesses().count(), 1);
    }

    #[test]
    fn an_agent_starts_its_harness_with_its_config_model_and_arguments() {
        let agents = parse(TWO).unwrap();
        assert_eq!(agents.default_name().as_str(), "opus");
        assert_eq!(
            line(&agents, "opus"),
            r"CLAUDE_CONFIG_DIR='/home/ada/.claude-work' FOO='a b' 'claude' '--model' 'opus' '--it'\''s'"
        );
        assert_eq!(line(&agents, "claude"), "'claude'");
    }

    #[test]
    fn harnesses_with_no_agents_listed_are_each_an_agent() {
        let text = "[harnesses.work]\nprovider = \"claude-code\"\nbin = \"/opt/claude\"\n";
        let one = parse(text).unwrap();
        assert_eq!(one.default_name().as_str(), "work");
        assert_eq!(line(&one, "work"), "'/opt/claude'");
        assert_eq!(one.agents().count(), 1);
    }

    #[test]
    fn a_file_with_a_mistake_in_it_is_refused_saying_what() {
        let harness = "[harnesses.h]\nprovider = \"claude-code\"\n";
        for (text, said) in [
            ("default = \"nope\"\n".to_string(), "isn't listed"),
            (
                format!("{harness}[agents.a]\nharness = \"h\"\n[agents.b]\nharness = \"h\"\n"),
                "say which",
            ),
            (
                format!("{harness}[agents.a]\nharness = \"x\"\n"),
                "no harness `x`",
            ),
            (
                format!("{harness}[agents.a]\nharness = \"h\"\nmodel = \"\"\n"),
                "`model` is empty",
            ),
            (
                format!("{harness}[agents.a]\nharness = \"h\"\nenv = {{ \"A B\" = \"x\" }}\n"),
                "variable name",
            ),
            (
                format!("{harness}[agents.\"a b\"]\nharness = \"h\"\n"),
                "not an agent name",
            ),
            (
                "[harnesses.h]\nprovider = \"emacs\"\n".to_string(),
                "unknown variant",
            ),
            (
                "[harnesses.h]\nprovider = \"antigravity\"\nconfig_dir = \"/x\"\n".to_string(),
                "Antigravity has no `config_dir` to set",
            ),
            (
                format!("{harness}key_file = \"/k\"\n"),
                "Claude Code has no `key_file` to set",
            ),
            (
                format!("{harness}[agents.a]\nharness = \"h\"\neffort = \"lots\"\n"),
                "unknown variant",
            ),
            (
                "[harnesses.h]\nprovider = \"claude-code\"\ncommand = \"x\"\n".to_string(),
                "unknown field",
            ),
        ] {
            let error = parse(&text).unwrap_err().to_string();
            assert!(error.contains(said), "{text:?}: {error}");
            assert!(error.contains("/etc/config.toml"), "{error}");
        }
    }

    #[test]
    fn asking_for_an_agent_that_isn_t_there_names_the_ones_that_are() {
        let agents = parse(TWO).unwrap();
        let error = agents
            .get(&AgentName::parse("sonnet").unwrap())
            .unwrap_err()
            .to_string();
        assert!(error.contains("`claude`, `opus`"), "{error}");
    }
}
