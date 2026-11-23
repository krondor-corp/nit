//! `nit agent …` — the harnesses and agents on this machine, and setting
//! the harnesses up to work under nit.
//!
//! Local commands, run on the machine workers run on: they never call
//! the server. `ls` and `edit` are the machine's `agents.toml` (which
//! harnesses are installed, and the agents made of them); `setup`,
//! `status` and `remove` are nit's hooks in each harness's own settings.
//! Claude Code is the one provider so far.

pub mod claude;

use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process;

use clap::Args;
use nit_core::agents::agents_path;
use nit_core::{Agents, AgentsError, Harness, Provider};
use serde::Serialize;
use serde_json::{json, Value};

use crate::cli::ctx::Ctx;
use crate::cli::editor::{self, EditorError};
use crate::cli::op::{command_enum, Op, Output, Render};
use claude::Installed;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum AgentCommand {
        /// List the harnesses and agents on this machine
        #[command(visible_alias = "list")]
        Ls(Ls),
        /// Edit the harnesses and agents on this machine in $EDITOR
        Edit(Edit),
        /// Report whether nit's hooks are in each harness's settings
        Status(Status),
        /// Install nit's hooks into each harness's settings
        Setup(Setup),
        /// Remove nit's hooks from each harness's settings
        Remove(Remove),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("could not find Claude Code's settings: set CLAUDE_CONFIG_DIR or HOME")]
    NoSettingsDir,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{path} is not JSON nit can edit ({msg}); it was left as it is")]
    Unreadable { path: PathBuf, msg: String },
    #[error(transparent)]
    Agents(#[from] AgentsError),
    #[error(transparent)]
    Editor(#[from] EditorError),
    /// What was typed is kept, not lost.
    #[error("agents.toml was not changed; what you typed is in {}", saved.display())]
    Rejected {
        #[source]
        source: AgentsError,
        saved: PathBuf,
    },
}

fn word(installed: Installed) -> &'static str {
    match installed {
        Installed::Current => "current",
        Installed::Outdated => "outdated",
        Installed::Missing => "missing",
    }
}

/// The file a harness keeps its settings in: where nit's hooks go.
fn settings_of(harness: &Harness) -> Result<PathBuf, AgentError> {
    match harness.provider() {
        Provider::ClaudeCode => match harness.config_dir() {
            Some(dir) => Ok(claude::settings_in(dir)),
            None => claude::settings_path().ok_or(AgentError::NoSettingsDir),
        },
    }
}

/// The settings file as JSON; `{}` when there isn't one yet.
fn read(path: &Path) -> Result<Value, AgentError> {
    match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => serde_json::from_str(&text).map_err(|e| AgentError::Unreadable {
            path: path.to_path_buf(),
            msg: e.to_string(),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(source) => Err(AgentError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Replace the settings file in one step: a session reading it mid-write
/// never sees half of it.
fn write(path: &Path, settings: &Value) -> Result<(), AgentError> {
    let io = |source| AgentError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut text = serde_json::to_string_pretty(settings).map_err(|e| io(e.into()))?;
    text.push('\n');
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    let partial = path.with_extension("json.nit-partial");
    fs::write(&partial, text).map_err(io)?;
    fs::rename(&partial, path).map_err(io)
}

/// What a command found or did, for one settings file.
#[derive(Debug, Serialize)]
pub struct Report {
    /// The harnesses that keep their settings in this file.
    pub harnesses: Vec<String>,
    pub path: String,
    /// `current`, `outdated` or `missing`: how the hooks are now.
    pub hooks: &'static str,
    /// Whether the file was (or, under `--dry-run`, would be) changed.
    pub changed: bool,
    pub dry_run: bool,
}

/// One report per settings file.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct Reports(pub Vec<Report>);

impl Render for Reports {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.0.iter().map(|r| r.harnesses.join(", ")).collect();
        let width = names.iter().map(String::len).max().unwrap_or(0);
        for (i, (report, names)) in self.0.iter().zip(&names).enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{names:<width$}  hooks {:<8}  {}",
                report.hooks, report.path
            )?;
        }
        if self.0.iter().any(|r| r.changed && r.dry_run) {
            write!(f, "\n(dry run: nothing was changed)")?;
        }
        Ok(())
    }
}

/// Apply `change` to each harness's settings, once per file, writing the
/// ones it changed.
fn each_settings(
    dry_run: bool,
    change: impl Fn(&Path, &mut Value) -> Result<(), AgentError>,
) -> Result<Output<Reports>, AgentError> {
    let mut files: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for (name, harness) in Agents::load()?.harnesses() {
        files
            .entry(settings_of(harness)?)
            .or_default()
            .push(name.to_string());
    }
    let mut reports = Vec::new();
    for (path, harnesses) in files {
        let before = read(&path)?;
        let mut after = before.clone();
        change(&path, &mut after)?;
        let changed = after != before;
        if changed && !dry_run {
            write(&path, &after)?;
        }
        let shown = if dry_run { &before } else { &after };
        reports.push(Report {
            harnesses,
            path: path.display().to_string(),
            hooks: word(claude::installed(shown)),
            changed,
            dry_run,
        });
    }
    Ok(Output(Reports(reports)))
}

#[derive(Args)]
pub struct Status {}

impl Op for Status {
    type Output = Output<Reports>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        each_settings(false, |_, _| Ok(()))
    }
}

#[derive(Args)]
pub struct Setup {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Setup {
    type Output = Output<Reports>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        each_settings(self.dry_run, |path, settings| {
            claude::install(settings).ok_or_else(|| AgentError::Unreadable {
                path: path.to_path_buf(),
                msg: "its `hooks` is not a table of events".to_string(),
            })
        })
    }
}

#[derive(Args)]
pub struct Remove {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Remove {
    type Output = Output<Reports>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        each_settings(self.dry_run, |_, settings| {
            claude::remove(settings);
            Ok(())
        })
    }
}

/// What a new `agents.toml` starts as.
const TEMPLATE: &str = r#"# The harnesses and agents on this machine.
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

/// One harness, as `nit agent ls` shows it.
#[derive(Debug, Serialize)]
pub struct ListedHarness {
    pub name: String,
    pub provider: &'static str,
    pub bin: String,
    /// The installed version, when the program could be asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Why nit can't use it: not there, or too old.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Its settings file.
    pub settings: String,
    /// `current`, `outdated` or `missing`: nit's hooks in its settings.
    pub hooks: &'static str,
}

/// One agent, as `nit agent ls` shows it.
#[derive(Debug, Serialize)]
pub struct ListedAgent {
    pub name: String,
    /// Whether a spawn that names no agent gets this one.
    pub default: bool,
    pub harness: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The `sh` line a session runs, before the prompt.
    pub line: String,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    /// The file these come from, whether or not it exists.
    pub path: String,
    pub harnesses: Vec<ListedHarness>,
    pub agents: Vec<ListedAgent>,
    /// Whether a command changed the file.
    pub changed: bool,
}

impl Render for Listing {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let widest = |lengths: &mut dyn Iterator<Item = usize>| lengths.max().unwrap_or(0);
        writeln!(f, "harnesses")?;
        let name = widest(&mut self.harnesses.iter().map(|h| h.name.len()));
        for harness in &self.harnesses {
            let version = harness.version.as_deref().unwrap_or("?");
            writeln!(
                f,
                "  {:<name$}  {} {version}  hooks {:<8}  {}",
                harness.name, harness.provider, harness.hooks, harness.settings
            )?;
            if let Some(problem) = &harness.problem {
                writeln!(f, "  {:<name$}  ✗ {problem}", "")?;
            }
        }
        writeln!(f, "agents")?;
        let name = widest(&mut self.agents.iter().map(|a| a.name.len()));
        let harness = widest(&mut self.agents.iter().map(|a| a.harness.len()));
        for agent in &self.agents {
            let mark = if agent.default { '*' } else { ' ' };
            let model = agent.model.as_deref().unwrap_or("(harness's model)");
            writeln!(
                f,
                "{mark} {:<name$}  {:<harness$}  {model}",
                agent.name, agent.harness
            )?;
        }
        write!(f, "{}", self.path)?;
        if self.changed {
            write!(f, " (saved)")?;
        }
        Ok(())
    }
}

fn listing(agents: &Agents, changed: bool) -> Result<Output<Listing>, AgentError> {
    let mut harnesses = Vec::new();
    for (name, harness) in agents.harnesses() {
        let settings = settings_of(harness)?;
        let (version, problem) = match harness.check() {
            Ok(version) => (Some(version.to_string()), None),
            Err(e) => (None, Some(e.to_string())),
        };
        harnesses.push(ListedHarness {
            name: name.to_string(),
            provider: harness.provider().name(),
            bin: harness.bin().to_string(),
            version,
            problem,
            hooks: word(claude::installed(&read(&settings)?)),
            settings: settings.display().to_string(),
        });
    }
    let listed = agents
        .agents()
        .map(|(name, agent)| ListedAgent {
            name: name.to_string(),
            default: name == agents.default_name(),
            harness: agent.harness().to_string(),
            model: agent.model().map(str::to_string),
            line: agents.line(agent),
        })
        .collect();
    Ok(Output(Listing {
        path: agents.path().display().to_string(),
        harnesses,
        agents: listed,
        changed,
    }))
}

#[derive(Args)]
pub struct Ls {}

impl Op for Ls {
    type Output = Output<Listing>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        listing(&Agents::load()?, false)
    }
}

#[derive(Args)]
pub struct Edit {}

impl Op for Edit {
    type Output = Output<Listing>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        let path = agents_path()?;
        let io = |at: &Path| {
            let at = at.to_path_buf();
            move |source| AgentError::Io { path: at, source }
        };
        let existing = match fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(io(&path)(e)),
        };
        let before = existing.as_deref().unwrap_or(TEMPLATE);

        // A copy is edited: the file workers are spawned from is only
        // ever replaced by one that reads.
        let draft = env::temp_dir().join(format!("nit-{}-agents.toml", process::id()));
        fs::write(&draft, before).map_err(io(&draft))?;
        if let Err(e) = editor::open(&draft) {
            let _ = fs::remove_file(&draft);
            return Err(e.into());
        }
        let after = fs::read_to_string(&draft).map_err(io(&draft))?;
        let agents = match Agents::parse(&path, &after) {
            Ok(agents) => agents,
            Err(source) => {
                return Err(AgentError::Rejected {
                    source,
                    saved: draft,
                })
            }
        };
        let changed = after != before;
        if changed {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(io(parent))?;
            }
            fs::rename(&draft, &path)
                .or_else(|_| fs::write(&path, &after))
                .map_err(io(&path))?;
        }
        let _ = fs::remove_file(&draft);
        listing(&agents, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_a_new_machine_starts_with_reads() {
        let agents = Agents::parse(Path::new("agents.toml"), TEMPLATE).unwrap();
        assert_eq!(agents.default_name(), "claude");
        assert_eq!(agents.harnesses().count(), 1);
    }
}
