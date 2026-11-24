//! The agents on this machine: `<config dir>/agents.toml`.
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
use crate::paths::config_dir;

pub const AGENTS_FILE: &str = "agents.toml";

/// What a new `agents.toml` starts as.
pub const TEMPLATE: &str = r#"# The harnesses and agents on this machine.
#
# A harness is an agent command line installed here: a provider nit knows,
# and where its config is. An agent is a harness and a model: what a
# worker's session runs.
#
#   nit spawn <repo> <branch> --agent <name>
#
# Without --agent a worker gets the repo's own (nit.toml), else `default`.
# After adding a harness, `nit agent setup` puts nit's hooks in its
# settings.

# default = "claude"

[harnesses.claude]
provider = "claude-code"
# config_dir = "~/.claude"          # the account's own, if left out
# bin = "claude"                    # the provider's own, if left out

[agents.claude]
harness = "claude"
# model = "opus"                    # the harness's own, if left out
# args = ["--verbose"]              # added to every start, before the prompt
# env = { FOO = "bar" }             # set for the session
"#;
/// The harness, and so the agent, there is when none is configured.
pub const BUILTIN: &str = "claude";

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
        name: String,
        known: String,
        path: PathBuf,
    },
}

/// Where `agents.toml` is, whether or not it exists.
pub fn agents_path() -> Result<PathBuf, AgentsError> {
    config_dir()
        .map(|dir| dir.join(AGENTS_FILE))
        .ok_or(AgentsError::NoConfigDir)
}

/// A harness and a model: what a worker's session runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    harness: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

impl Agent {
    /// The name of the harness it runs in.
    pub fn harness(&self) -> &str {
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
    default: Option<String>,
    harnesses: BTreeMap<String, HarnessEntry>,
    agents: BTreeMap<String, Agent>,
}

/// The harnesses and agents on this machine, and which agent a spawn
/// gets when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agents {
    path: PathBuf,
    default: String,
    harnesses: BTreeMap<String, Harness>,
    agents: BTreeMap<String, Agent>,
}

impl Agents {
    /// This account's agents. A file that isn't there is not an error:
    /// there is `claude`.
    pub fn load() -> Result<Self, AgentsError> {
        Self::load_from(&agents_path()?)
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
            if !is_name(&name) {
                return Err(invalid(not_a_name("a harness", &name)));
            }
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
            harnesses.insert(BUILTIN.to_string(), Harness::of(Provider::ClaudeCode));
        }

        let mut agents = file.agents;
        if agents.is_empty() {
            for name in harnesses.keys() {
                let agent = Agent {
                    harness: name.clone(),
                    ..Agent::default()
                };
                agents.insert(name.clone(), agent);
            }
        }
        for (name, agent) in &agents {
            if !is_name(name) {
                return Err(invalid(not_a_name("an agent", name)));
            }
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

        let default =
            match file.default {
                Some(name) if agents.contains_key(&name) => name,
                Some(name) => {
                    return Err(invalid(format!(
                        "`default = \"{name}\"` names an agent that isn't listed"
                    )))
                }
                None if agents.len() == 1 => agents.keys().next().cloned().unwrap_or_default(),
                None if agents.contains_key(BUILTIN) => BUILTIN.to_string(),
                None => return Err(invalid(
                    "there is more than one agent and none is `claude`: say which with `default`"
                        .to_string(),
                )),
            };
        Ok(Self {
            path: path.to_path_buf(),
            default,
            harnesses,
            agents,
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

    /// The file these came from, whether or not it exists.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The name of the agent a spawn gets when it names none.
    pub fn default_name(&self) -> &str {
        &self.default
    }

    pub fn get(&self, name: &str) -> Result<&Agent, AgentsError> {
        self.agents.get(name).ok_or_else(|| AgentsError::Unknown {
            name: name.to_string(),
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
    pub fn agents(&self) -> impl Iterator<Item = (&str, &Agent)> {
        self.agents
            .iter()
            .map(|(name, agent)| (name.as_str(), agent))
    }

    /// Every harness, by name.
    pub fn harnesses(&self) -> impl Iterator<Item = (&str, &Harness)> {
        self.harnesses
            .iter()
            .map(|(name, harness)| (name.as_str(), harness))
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

fn not_a_name(what: &str, name: &str) -> String {
    format!("`{name}` is not {what} name: use letters, digits, `-` and `_`")
}

fn is_name(raw: &str) -> bool {
    !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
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
        agents.line(agents.get(name).unwrap())
    }

    #[test]
    fn the_file_a_new_machine_starts_with_reads() {
        let agents = parse(TEMPLATE).unwrap();
        assert_eq!(agents.default_name(), "claude");
        assert_eq!(agents.harnesses().count(), 1);
    }

    #[test]
    fn with_nothing_configured_there_is_claude() {
        let agents = parse("").unwrap();
        assert_eq!(agents.default_name(), "claude");
        assert_eq!(line(&agents, "claude"), "'claude'");
        assert_eq!(agents.agents().count(), 1);
        assert_eq!(agents.harnesses().count(), 1);
    }

    #[test]
    fn an_agent_starts_its_harness_with_its_config_model_and_arguments() {
        let agents = parse(TWO).unwrap();
        assert_eq!(agents.default_name(), "opus");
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
        assert_eq!(one.default_name(), "work");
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
        let error = agents.get("sonnet").unwrap_err().to_string();
        assert!(error.contains("`claude`, `opus`"), "{error}");
    }
}
