//! Everything the user sets, in one place: what `nit config` reads
//! and changes.
//!
//! * [`Config`] is the config file, `config.toml`: the harnesses and
//!   agents on this machine, and each repo's pickup rules. It is checked
//!   whole when read, so a mistake is refused there, not found at a
//!   spawn.
//! * [`SystemPrompt`] is what every worker's agent is told first.
//! * [`Hooks`] are nit's hooks in a harness's own settings.
//!
//! ```toml
//! default = "opus"                    # the agent a spawn gets if it names none
//! max_workers = 3                     # the most picked-up workers at once
//! linear_key_file = "~/.config/nit/linear-key"   # the Linear API key, read at each use
//!                                     # (or, for several workspaces, `profiles`)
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
//!
//! [repos.zim]
//! origin = "krondor-corp/zim"         # with `path`: the daemon clones it there
//! path = "~/code/zim"                 #   if nothing is, and registers it
//! profile = "krondor"                 # the only profile, if left out
//! team = "KRO"                        # the profile's, if left out
//! pickup = ["bot"]
//! ```
//!
//! With no harnesses listed there is one, `claude`. With no agents listed
//! there is one for each harness, by the harness's name.

mod agent;
mod harness;
mod hooks;
mod mcp;
mod pickup;
mod profile;
mod system_prompt;
mod template;

use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::Deserialize;

use crate::names::{AgentName, HarnessName, Origin, ProfileName, RepoName, RuleName, TeamKey};
use crate::sh;

pub use agent::{Agent, Effort};
pub use harness::{Harness, HarnessError, Provider, ProviderError, Session, Version};
pub use hooks::{Hooks, HooksError, Installed, Reported, WORKER_ENV};
pub use mcp::{Mcp, McpError};
pub use pickup::{
    Assign, Attach, Attached, Candidate, Conditions, Meets, Person, Pickup, Priority, RepoConfig,
    Rule, DEFAULT_MAX_WORKERS,
};
pub use profile::Profile;
use profile::ProfileEntry;
pub use system_prompt::{Facts, SystemPrompt, SystemPromptError};
pub use template::TEMPLATE;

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
    #[error("repos.{repo} names no Linear `profile`, and there are {known}: say which ({path})")]
    Unplaced {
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
    linear_key_file: Option<PathBuf>,
    profiles: BTreeMap<ProfileName, ProfileEntry>,
    mux: Option<MuxKind>,
    rules: BTreeMap<RuleName, Rule>,
    repos: BTreeMap<RepoName, RepoConfig<Attach>>,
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
    pickup: Pickup,
    /// The Linear workspaces: those under `[profiles]`, else one,
    /// unnamed.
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
        let file: File = toml::from_str(text).map_err(|e| invalid(e.to_string()))?;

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
            if name.is_number() {
                return Err(invalid(format!(
                    "rules.{name}: a rule's name is not a number: a number names a rule \
                     written in place in a repo's `pickup`"
                )));
            }
            if !agents.contains_key(&rule.agent) {
                return Err(invalid(format!(
                    "rules.{name}: there is no agent `{}`",
                    rule.agent
                )));
            }
        }
        let profiles = read_profiles(file.linear_key_file.as_deref(), &file.profiles, &invalid)?;
        let mut repos = BTreeMap::new();
        for (repo, mut rules) in file.repos {
            match (&rules.origin, rules.path.take()) {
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
                    rules.path = Some(path);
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
            // Its profile must be there, and say whose its Linear
            // settings are; its team falls back to the profile's.
            let profile = match &rules.profile {
                Some(name) if file.profiles.is_empty() => {
                    return Err(invalid(format!(
                        "repos.{repo}: `profile = \"{name}\"` names a Linear profile, and none \
                         is defined: add [profiles.{name}], or leave it out"
                    )))
                }
                Some(name) => Some(
                    profiles
                        .iter()
                        .find(|p| p.name() == Some(name))
                        .ok_or_else(|| {
                            invalid(format!("repos.{repo}: there is no profile `{name}`"))
                        })?,
                ),
                None if profiles.len() == 1 => profiles.first(),
                None => {
                    let in_linear =
                        rules.team.is_some() || rules.project.is_some() || !rules.pickup.is_empty();
                    if in_linear {
                        return Err(invalid(format!(
                            "repos.{repo}: there is more than one Linear profile: say which \
                             with `profile`"
                        )));
                    }
                    None
                }
            };
            if rules.team.is_none() {
                rules.team = profile.and_then(|p| p.team().cloned());
            }
            // Copied from the repo's root into a worktree: a path that is
            // absolute, or climbs out, would be copied onto itself or
            // written somewhere else.
            let outside = |path: &&String| {
                Path::new(path.as_str()).is_absolute() || path.split('/').any(|part| part == "..")
            };
            if let Some(path) = rules.copy.iter().find(outside) {
                return Err(invalid(format!(
                    "repos.{repo}.copy: `{path}` is not a path inside the repo"
                )));
            }
            if rules.project.is_some() && rules.team.is_none() {
                return Err(invalid(format!(
                    "repos.{repo}: `project` needs the Linear `team` it is in"
                )));
            }
            if let Some(agent) = rules.agent.as_ref().filter(|a| !agents.contains_key(*a)) {
                return Err(invalid(format!(
                    "repos.{repo}: there is no agent `{agent}`"
                )));
            }
            let rules = rules
                .attach(&file.rules)
                .map_err(|why| invalid(format!("repos.{repo}.pickup: {why}")))?;
            for attached in &rules.pickup {
                let which = format!("repos.{repo}.pickup, rule {}", attached.name);
                if !agents.contains_key(&attached.rule.agent) {
                    return Err(invalid(format!(
                        "{which}: there is no agent `{}`",
                        attached.rule.agent
                    )));
                }
                if rules.team.is_none() {
                    return Err(invalid(format!(
                        "repos.{repo}: rules need the Linear `team` to look in"
                    )));
                }
            }
            repos.insert(repo, rules);
        }
        let pickup = Pickup {
            max_workers: file.max_workers.unwrap_or(DEFAULT_MAX_WORKERS),
            repos,
        };
        Ok(Self {
            path: path.to_path_buf(),
            default,
            harnesses,
            agents,
            pickup,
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

    /// Every Linear profile: those under `[profiles]`, else the one,
    /// unnamed.
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// The profile called `name`.
    pub fn profile(&self, name: &ProfileName) -> Result<&Profile, ConfigError> {
        self.profiles
            .iter()
            .find(|p| p.name() == Some(name))
            .ok_or_else(|| ConfigError::NoProfile {
                name: name.clone(),
                known: self.known_profiles(),
                path: self.path.clone(),
            })
    }

    /// The profile `repo`'s issues are in: the one it names, else the
    /// only one.
    pub fn profile_of(&self, repo: &RepoName) -> Result<&Profile, ConfigError> {
        match self.pickup.repos.get(repo).and_then(|r| r.profile.as_ref()) {
            Some(name) => self.profile(name),
            None => match self.profiles.as_slice() {
                [only] => Ok(only),
                _ => Err(ConfigError::Unplaced {
                    repo: repo.clone(),
                    known: self.known_profiles(),
                    path: self.path.clone(),
                }),
            },
        }
    }

    /// The profiles the config places a team of key `team` in: as its
    /// default team, or a repo's in it. A workspace may have teams the
    /// config never mentions: this is only what it says.
    pub fn profiles_with_team(&self, team: &TeamKey) -> Vec<&Profile> {
        self.profiles
            .iter()
            .filter(|profile| {
                profile.team() == Some(team)
                    || self.pickup.repos.iter().any(|(repo, rules)| {
                        rules.team.as_ref() == Some(team)
                            && self.profile_of(repo).ok() == Some(*profile)
                    })
            })
            .collect()
    }

    fn known_profiles(&self) -> String {
        self.profiles
            .iter()
            .map(Profile::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The multiplexer workers' sessions go in, if the file says. Read
    /// when the daemon starts: a change takes a restart.
    pub fn mux(&self) -> Option<MuxKind> {
        self.mux
    }

    /// `repo`'s settings: its section, or the defaults without one.
    pub fn repo(&self, repo: &RepoName) -> RepoConfig {
        self.pickup.repos.get(repo).cloned().unwrap_or_default()
    }

    /// The repos the config declares: each one's name, origin and
    /// checkout's path.
    pub fn declared(&self) -> impl Iterator<Item = (&RepoName, &Origin, &Path)> {
        self.pickup
            .repos
            .iter()
            .filter_map(|(name, repo)| repo.declared().map(|(origin, path)| (name, origin, path)))
    }

    /// The repos' pickup rules, and the cap on what they start.
    pub fn pickup(&self) -> &Pickup {
        &self.pickup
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

/// The Linear profiles `entries` define, else one, unnamed, whose key is
/// `linear_key_file` (or the daemon's environment's).
fn read_profiles(
    linear_key_file: Option<&Path>,
    entries: &BTreeMap<ProfileName, ProfileEntry>,
    invalid: &dyn Fn(String) -> ConfigError,
) -> Result<Vec<Profile>, ConfigError> {
    if entries.is_empty() {
        let key_file = match linear_key_file {
            Some(file) => Some(
                home_resolved(file)
                    .ok_or_else(|| invalid("linear_key_file: `~` needs HOME set".to_string()))?,
            ),
            None => None,
        };
        return Ok(vec![Profile {
            name: None,
            key_file,
            team: None,
        }]);
    }
    if linear_key_file.is_some() {
        return Err(invalid(
            "linear_key_file: with [profiles], each profile has its own `key_file`: move it \
             into one"
                .to_string(),
        ));
    }
    entries
        .iter()
        .map(|(name, entry)| {
            let key_file = home_resolved(&entry.key_file).ok_or_else(|| {
                invalid(format!(
                    "profiles.{name}: `key_file` starts with ~ and HOME is not set"
                ))
            })?;
            Ok(Profile {
                name: Some(name.clone()),
                key_file: Some(key_file),
                team: entry.team.clone(),
            })
        })
        .collect()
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
        assert!(said("[repos.app]\nproject = \"app\"\n").contains("needs the Linear `team`"));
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
        let rules = "[[repos.app.pickup]]\nagent = \"claude\"\nlabels = [\"bot\"]\n";
        let fine = parse(&format!("[repos.app]\nteam = \"KRO\"\n{rules}")).unwrap();
        assert!(fine.pickup().is_on());
        assert_eq!(fine.pickup().max_workers, DEFAULT_MAX_WORKERS);
        assert_eq!(parse("max_workers = 7\n").unwrap().pickup().max_workers, 7);
        assert!(!parse("").unwrap().pickup().is_on());

        let no_team = parse(rules).unwrap_err().to_string();
        assert!(no_team.contains("need the Linear `team`"), "{no_team}");
        let unknown = "[repos.app]\nteam = \"KRO\"\n[[repos.app.pickup]]\nagent = \"gpt\"\n";
        let no_agent = parse(unknown).unwrap_err().to_string();
        assert!(no_agent.contains("no agent `gpt`"), "{no_agent}");
        let typo = "[repos.app]\nteam = \"KRO\"\n[[repos.app.pickup]]\nagent = \"claude\"\nlabel = [\"x\"]\n";
        assert!(parse(typo).is_err());
    }

    const PROFILES: &str = r#"
        [profiles.krondor]
        key_file = "/keys/krondor"
        team = "KRO"

        [profiles.work]
        key_file = "/keys/work"
        team = "WEB"

        [repos.nit]
        profile = "krondor"

        [repos.app]
        profile = "work"
        team = "APP"
    "#;

    fn repo(name: &str) -> RepoName {
        RepoName::parse(name).unwrap()
    }

    #[test]
    fn a_config_with_no_profiles_is_one_unnamed_profile_every_repo_is_in() {
        let config =
            parse("linear_key_file = \"/keys/linear\"\n[repos.app]\nteam = \"KRO\"\n").unwrap();
        let [only] = config.profiles() else {
            panic!("{:?}", config.profiles());
        };
        assert_eq!(only.name(), None);
        assert_eq!(only.key_file(), Some(Path::new("/keys/linear")));
        assert_eq!(config.profile_of(&repo("app")).unwrap(), only);
        assert_eq!(config.profile_of(&repo("unlisted")).unwrap(), only);
        let team = config.repo(&repo("app")).team.unwrap();
        assert_eq!(team.as_str(), "KRO");
        // Its key may be the daemon's environment's.
        assert_eq!(parse("").unwrap().profiles()[0].key_file(), None);
    }

    #[test]
    fn a_repo_is_in_the_profile_it_names_and_takes_its_team_unless_it_has_its_own() {
        let config = parse(PROFILES).unwrap();
        let nit = config.profile_of(&repo("nit")).unwrap();
        assert_eq!(nit.name().unwrap().as_str(), "krondor");
        assert_eq!(nit.key_file(), Some(Path::new("/keys/krondor")));
        assert_eq!(config.repo(&repo("nit")).team.unwrap().as_str(), "KRO");
        assert_eq!(config.repo(&repo("app")).team.unwrap().as_str(), "APP");
        let unplaced = config.profile_of(&repo("other")).unwrap_err().to_string();
        assert!(unplaced.contains("`krondor`, `work`"), "{unplaced}");
        // Pickup rules may lean on the profile's team.
        let rules = "[profiles.k]\nkey_file = \"/k\"\nteam = \"KRO\"\n\
                     [[repos.nit.pickup]]\nagent = \"claude\"\n";
        assert!(parse(rules).unwrap().pickup().is_on());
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
        let both = format!("{PROFILES}\n[repos.other]\nprofile = \"work\"\nteam = \"KRO\"\n");
        let config = parse(&both).unwrap();
        let both = config.profiles_with_team(&TeamKey::parse("KRO").unwrap());
        assert_eq!(both.len(), 2);
    }

    #[test]
    fn a_profile_that_isn_t_there_or_can_t_be_told_apart_is_refused() {
        let said = |text: &str| parse(text).unwrap_err().to_string();
        let none = said("[repos.app]\nprofile = \"krondor\"\n");
        assert!(none.contains("none is defined"), "{none}");
        let unknown = said(&format!("{PROFILES}[repos.zim]\nprofile = \"home\"\n"));
        assert!(unknown.contains("no profile `home`"), "{unknown}");
        let which = said(&format!("{PROFILES}[repos.zim]\nteam = \"ZIM\"\n"));
        assert!(which.contains("say which with `profile`"), "{which}");
        let old = said(&format!("linear_key_file = \"/k\"\n{PROFILES}"));
        assert!(old.contains("each profile has its own `key_file`"), "{old}");
        let keyless = said("[profiles.k]\nteam = \"KRO\"\n");
        assert!(keyless.contains("key_file"), "{keyless}");
        // A repo with nothing in Linear needn't say.
        assert!(parse(&format!("{PROFILES}[repos.zim]\ncopy = [\".env\"]\n")).is_ok());
    }

    #[test]
    fn a_rule_defined_once_by_name_is_attached_to_any_number_of_repos() {
        let config = parse(
            "[rules.bot]\nagent = \"claude\"\nlabels = [\"bot\"]\n\
             [repos.app]\nteam = \"KRO\"\npickup = [\"bot\"]\n\
             [repos.api]\nteam = \"KRO\"\npickup = [\"bot\"]\n",
        )
        .unwrap();
        for repo in ["app", "api"] {
            let repo = config.repo(&RepoName::parse(repo).unwrap());
            let names: Vec<&str> = repo.pickup.iter().map(|a| a.name.as_str()).collect();
            assert_eq!(names, ["bot"]);
        }

        let said = |text: &str| parse(text).unwrap_err().to_string();
        let missing = said("[repos.app]\nteam = \"KRO\"\npickup = [\"bot\"]\n");
        assert!(missing.contains("no rule `bot`"), "{missing}");
        let no_agent = said("[rules.bot]\nagent = \"gpt\"\n");
        assert!(
            no_agent.contains("rules.bot: there is no agent `gpt`"),
            "{no_agent}"
        );
        let number = said("[rules.2]\nagent = \"claude\"\n");
        assert!(number.contains("not a number"), "{number}");
        let typo = said("[rules.bot]\nagent = \"claude\"\nlabel = [\"x\"]\n");
        assert!(typo.contains("label"), "{typo}");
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
