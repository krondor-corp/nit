//! `nit agent …` — set agents up to work under nit.
//!
//! Local commands: they change the agent's own settings on this machine
//! and never call the server. Run `nit agent setup` once per account on
//! the machine workers run on. Claude Code is the one agent so far.

pub mod claude;

use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Serialize;
use serde_json::{json, Value};

use crate::cli::ctx::Ctx;
use crate::cli::op::{command_enum, Op, Output, Render};
use claude::Installed;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum AgentCommand {
        /// Report whether nit's hooks are installed (changes nothing)
        Status(Status),
        /// Install nit's hooks into the agent's settings
        Setup(Setup),
        /// Remove nit's hooks from the agent's settings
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
}

/// What a command found or did, for one agent.
#[derive(Debug, Serialize)]
pub struct Report {
    pub agent: &'static str,
    pub path: String,
    /// `current`, `outdated` or `missing`: how the hooks are now.
    pub hooks: &'static str,
    /// Whether the file was (or, under `--dry-run`, would be) changed.
    pub changed: bool,
    pub dry_run: bool,
}

impl Render for Report {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Claude Code")?;
        write!(f, "  hooks  {:<8}  {}", self.hooks, self.path)?;
        if self.changed && self.dry_run {
            write!(f, "\n(dry run: nothing was changed)")?;
        }
        Ok(())
    }
}

fn word(installed: Installed) -> &'static str {
    match installed {
        Installed::Current => "current",
        Installed::Outdated => "outdated",
        Installed::Missing => "missing",
    }
}

/// Which of the agent's configurations a command acts on.
#[derive(Args)]
pub struct Target {
    /// The agent's config directory, when it isn't the default: the one a
    /// session is started with as CLAUDE_CONFIG_DIR
    #[arg(long, value_name = "DIR")]
    pub config_dir: Option<PathBuf>,
}

impl Target {
    fn settings_path(&self) -> Result<PathBuf, AgentError> {
        match &self.config_dir {
            Some(dir) => Ok(claude::settings_in(dir)),
            None => claude::settings_path().ok_or(AgentError::NoSettingsDir),
        }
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

fn report(path: &Path, settings: &Value, changed: bool, dry_run: bool) -> Output<Report> {
    Output(Report {
        agent: "claude",
        path: path.display().to_string(),
        hooks: word(claude::installed(settings)),
        changed,
        dry_run,
    })
}

#[derive(Args)]
pub struct Status {
    #[command(flatten)]
    pub target: Target,
}

impl Op for Status {
    type Output = Output<Report>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        let path = self.target.settings_path()?;
        let settings = read(&path)?;
        Ok(report(&path, &settings, false, false))
    }
}

#[derive(Args)]
pub struct Setup {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub target: Target,
}

impl Op for Setup {
    type Output = Output<Report>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        let path = self.target.settings_path()?;
        let before = read(&path)?;
        let mut after = before.clone();
        claude::install(&mut after).ok_or_else(|| AgentError::Unreadable {
            path: path.clone(),
            msg: "its `hooks` is not a table of events".to_string(),
        })?;
        let changed = after != before;
        if changed && !self.dry_run {
            write(&path, &after)?;
        }
        let shown = if self.dry_run { &before } else { &after };
        Ok(report(&path, shown, changed, self.dry_run))
    }
}

#[derive(Args)]
pub struct Remove {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub target: Target,
}

impl Op for Remove {
    type Output = Output<Report>;
    type Error = AgentError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, AgentError> {
        let path = self.target.settings_path()?;
        let before = read(&path)?;
        let mut after = before.clone();
        claude::remove(&mut after);
        let changed = after != before;
        if changed && !self.dry_run {
            write(&path, &after)?;
        }
        let shown = if self.dry_run { &before } else { &after };
        Ok(report(&path, shown, changed, self.dry_run))
    }
}
