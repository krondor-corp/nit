//! The machine's config: `<config dir>/config.toml`. The harnesses and
//! agents on this machine, and (see [`crate::pickup`]) its repos' pickup
//! rules. One file, read and changed through the daemon (`nit config`).
//!
//! A **harness** is an agent command line installed here: a provider nit
//! knows (see [`crate::harness`]) and a pointer to its config. An
//! **agent** is a harness and a model: what a worker's session runs, by
//! name. The server reads the file when a worker is spawned; `nit agent`
//! reads it to know whose settings to put hooks in.
//!
//! ```toml
//! default = "opus"                    # the agent a spawn gets if it names none
//!
//! [harnesses.claude]
//! provider = "claude-code"
//!
//! [harnesses.work]
//! provider = "claude-code"
//! config_dir = "~/.claude-work"       # the account's own, if left out
//! bin = "claude"                      # the provider's own, if left out
//!
//! [agents.opus]
//! harness = "work"
//! model = "opus"                      # the harness's own, if left out
//! args = ["--verbose"]                # added to every start
//! env = { FOO = "bar" }               # set for the session
//! ```
//!
//! With no harnesses listed there is one, `claude`. With no agents listed
//! there is one for each harness, by the harness's name.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::harness::{Harness, Provider};
use crate::names::{AgentName, HarnessName, RepoName};
use crate::paths::config_dir;
use crate::pickup::{Pickup, RepoRules, DEFAULT_MAX_WORKERS};

pub const CONFIG_FILE: &str = "config.toml";
/// What the file was called when it held only harnesses and agents.
pub const LEGACY_FILE: &str = "agents.toml";

/// What a new `config.toml` starts as.
pub const TEMPLATE: &str = r#"# nit's config for this account: the harnesses and agents on this machine,
# and which Linear issues each repo picks up by itself.
#
# A harness is an agent command line installed here: a provider nit knows,
# and where its config is. An agent is a harness and a model: what a
# worker's session runs.
#
#   nit spawn <repo> <branch> --agent <name>
#
# Without --agent a worker gets the repo's own (nit.toml), else `default`.
# After adding a harness, `nit config agent setup` puts nit's hooks in its
# settings.

# These two go here, above the first [section].
# default = "claude"                # the agent a spawn gets if it names none
# max_workers = 3                   # the most picked-up workers at once (see below)

[harnesses.claude]
provider = "claude-code"
# config_dir = "~/.claude"          # the account's own, if left out
# bin = "claude"                    # the provider's own, if left out

[agents.claude]
harness = "claude"
# model = "opus"                    # the harness's own, if left out
# args = ["--verbose"]              # added to every start, before the prompt
# env = { FOO = "bar" }             # set for the session

# Picking issues up. A repo names where its issues are in Linear and
# lists rules; the first rule that matches an issue gives it to that
# rule's agent. Only unstarted issues with nothing open blocking them are
# ever picked up, and at most `max_workers` (set at the top) run at once.
# `nit issue pickup` shows what the rules would do, without doing it.
#
# [repos.app]                       # a repo's name, as in `nit repo ls`
# linear = "work"                   # a connection, as in `nit config linear ls`
# team = "ENG"
# project = "App"
#
# [[repos.app.pickup]]
# agent = "claude"
# labels = ["bot"]                  # these conditions must all hold
# not_labels = ["needs-design"]
# any = [                           # and one of these alternatives
#   { assignee = "none", max_priority = "low" },
#   { assignee = "me" },
# ]
"#;
/// The harness, and so the agent, there is when none is configured.
pub const BUILTIN: &str = "claude";

fn builtin_harness() -> HarnessName {
    HarnessName::parse(BUILTIN).expect("the built-in name is a harness name")
}

fn builtin_agent() -> AgentName {
    AgentName::parse(BUILTIN).expect("the built-in name is an agent name")
}

#[derive(Debug, thiserror::Error)]
pub enum AgentsError {
    #[error("could not work out a config directory: set NIT_CONFIG_DIR or HOME")]
    NoConfigDir,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{path}: {msg}")]
    Invalid { path: PathBuf, msg: String },
    #[error("there is no agent `{name}` on this machine: there is {known} ({path})")]
    Unknown {
        name: AgentName,
        known: String,
        path: PathBuf,
    },
}

/// Where a saved login for another daemon is kept. It used to be
/// `config.toml`, which is now the machine's config.
pub const LOGIN_FILE: &str = "login.toml";

/// Move files from before they had their present names: a saved login
/// that is still called `config.toml`, and `agents.toml`.
///
/// NOTE(canonical): the one place old file names are known. Called
/// before either file is read, by whoever reads it.
pub fn carry_over(dir: &Path) -> Result<(), AgentsError> {
    let moved = |from: &Path, to: &Path| {
        fs::rename(from, to).map_err(|source| AgentsError::Io {
            path: from.to_path_buf(),
            source,
        })
    };
    let config = dir.join(CONFIG_FILE);
    let login = dir.join(LOGIN_FILE);
    if !login.exists() && is_a_login(&config) {
        moved(&config, &login)?;
    }
    let legacy = dir.join(LEGACY_FILE);
    if !config.exists() && legacy.exists() {
        moved(&legacy, &config)?;
    }
    Ok(())
}

/// Whether the file at `path` is a saved login: nothing in it but a
/// server and a key.
fn is_a_login(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return false;
    };
    !table.is_empty() && table.keys().all(|key| key == "server" || key == "api_key")
}

/// Where the config is, whether or not it exists.
pub fn config_path() -> Result<PathBuf, AgentsError> {
    let dir = config_dir().ok_or(AgentsError::NoConfigDir)?;
    carry_over(&dir)?;
    Ok(dir.join(CONFIG_FILE))
}

/// A harness and a model: what a worker's session runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    harness: HarnessName,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

impl Agent {
    /// The name of the harness it runs in.
    pub fn harness(&self) -> &HarnessName {
        &self.harness
    }

    /// Its model; `None` for whatever the harness uses by itself.
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HarnessEntry {
    provider: Provider,
    #[serde(default)]
    bin: Option<String>,
    #[serde(default)]
    config_dir: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    default: Option<AgentName>,
    harnesses: BTreeMap<HarnessName, HarnessEntry>,
    agents: BTreeMap<AgentName, Agent>,
    max_workers: Option<u32>,
    repos: BTreeMap<RepoName, RepoRules>,
}

/// The harnesses and agents on this machine, and which agent a spawn
/// gets when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agents {
    path: PathBuf,
    default: AgentName,
    harnesses: BTreeMap<HarnessName, Harness>,
    agents: BTreeMap<AgentName, Agent>,
    pickup: Pickup,
}

impl Agents {
    /// This account's agents. A file that isn't there is not an error:
    /// there is `claude`.
    pub fn load() -> Result<Self, AgentsError> {
        Self::load_from(&config_path()?)
    }

    pub fn load_from(path: &Path) -> Result<Self, AgentsError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(path, &text),
            Err(e) if e.kind() == ErrorKind::NotFound => Self::parse(path, ""),
            Err(source) => Err(AgentsError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Read `text` as the file at `path`. A mistake in it is refused
    /// here, not found at a spawn.
    pub fn parse(path: &Path, text: &str) -> Result<Self, AgentsError> {
        let invalid = |msg: String| AgentsError::Invalid {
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
            let config_dir = match entry.config_dir {
                Some(dir) => Some(home_resolved(&dir).ok_or_else(|| {
                    invalid(format!(
                        "harnesses.{name}: `config_dir` starts with ~ and HOME is not set"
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
        for (repo, rules) in &file.repos {
            for (at, rule) in rules.pickup.iter().enumerate() {
                let which = format!("repos.{repo}.pickup, rule {}", at + 1);
                if !agents.contains_key(&rule.agent) {
                    return Err(invalid(format!(
                        "{which}: there is no agent `{}`",
                        rule.agent
                    )));
                }
                if rules.team.is_none() {
                    return Err(invalid(format!(
                        "repos.{repo}: rules need the Linear `team` to look in"
                    )));
                }
            }
        }
        let pickup = Pickup {
            max_workers: file.max_workers.unwrap_or(DEFAULT_MAX_WORKERS),
            repos: file.repos,
        };
        Ok(Self {
            path: path.to_path_buf(),
            default,
            harnesses,
            agents,
            pickup,
        })
    }

    /// Replace the file at `path` with `text`, if `text` reads. The file
    /// workers are spawned from is only ever one that does.
    pub fn save(path: &Path, text: &str) -> Result<Self, AgentsError> {
        let agents = Self::parse(path, text)?;
        let io = |source| AgentsError::Io {
            path: path.to_path_buf(),
            source,
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let partial = path.with_extension("toml.nit-partial");
        fs::write(&partial, text).map_err(io)?;
        fs::rename(&partial, path).map_err(io)?;
        Ok(agents)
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

    pub fn get(&self, name: &AgentName) -> Result<&Agent, AgentsError> {
        self.agents.get(name).ok_or_else(|| AgentsError::Unknown {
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
    /// variables, its harness's program, its model, its arguments.
    ///
    /// NOTE(canonical): the one place an agent becomes a command line.
    pub fn line(&self, agent: &Agent) -> String {
        let harness = self.harness_of(agent);
        let provider = harness.provider();
        let mut words = Vec::new();
        if let Some(dir) = harness.config_dir() {
            let dir = sh_quote(&dir.to_string_lossy());
            words.push(format!("{}={dir}", provider.config_env()));
        }
        for (name, value) in &agent.env {
            words.push(format!("{name}={}", sh_quote(value)));
        }
        words.push(sh_quote(harness.bin()));
        if let Some(model) = &agent.model {
            words.extend(provider.model_args(model).iter().map(|arg| sh_quote(arg)));
        }
        words.extend(agent.args.iter().map(|arg| sh_quote(arg)));
        words.join(" ")
    }
}

/// `text` as one `sh` word.
pub fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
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

    fn parse(text: &str) -> Result<Agents, AgentsError> {
        Agents::parse(Path::new("/etc/agents.toml"), text)
    }

    fn line(agents: &Agents, name: &str) -> String {
        agents.line(agents.get(&AgentName::parse(name).unwrap()).unwrap())
    }

    #[test]
    fn the_file_a_new_machine_starts_with_reads() {
        let agents = parse(TEMPLATE).unwrap();
        assert_eq!(agents.default_name().as_str(), "claude");
        assert_eq!(agents.harnesses().count(), 1);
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

    #[test]
    fn files_from_before_their_present_names_are_carried_over() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(
            at(CONFIG_FILE),
            "server = \"http://x\"\napi_key = \"nit_k\"\n",
        )
        .unwrap();
        fs::write(
            at(LEGACY_FILE),
            "[harnesses.h]\nprovider = \"claude-code\"\n",
        )
        .unwrap();

        carry_over(dir.path()).unwrap();
        assert!(fs::read_to_string(at(LOGIN_FILE))
            .unwrap()
            .contains("nit_k"));
        let config = fs::read_to_string(at(CONFIG_FILE)).unwrap();
        assert!(config.contains("[harnesses.h]"), "{config}");
        assert!(!at(LEGACY_FILE).exists());

        // Done once: a config that is there is never replaced.
        fs::write(at(LEGACY_FILE), "default = \"x\"\n").unwrap();
        carry_over(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(at(CONFIG_FILE)).unwrap(), config);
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
                "[harnesses.h]\nprovider = \"claude-code\"\ncommand = \"x\"\n".to_string(),
                "unknown field",
            ),
        ] {
            let error = parse(&text).unwrap_err().to_string();
            assert!(error.contains(said), "{text:?}: {error}");
            assert!(error.contains("/etc/agents.toml"), "{error}");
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
