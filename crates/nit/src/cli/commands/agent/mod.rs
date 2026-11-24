//! `nit agent …` — the harnesses and agents on the daemon's machine, and
//! nit's hooks in each harness's settings.
//!
//! All of it is the daemon's to read and write (`agents.toml`, and each
//! harness's own settings file): these commands only ask.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;

use clap::Args;
use nit_api::agents::{
    AgentConfig, AgentConfigure, AgentHooks, AgentHooksOutput, AgentLs, AgentLsOutput, HooksAction,
};

use crate::cli::client::ClientError;
use crate::cli::commands::ServerError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::editor::{self, EditorError};
use crate::cli::op::{command_enum, Op, Output, Render};
use crate::cli::ui;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum AgentCommand {
        /// List the harnesses and agents a worker can run
        #[command(visible_alias = "list")]
        Ls(Ls),
        /// Edit the harnesses and agents in $EDITOR (agents.toml)
        Edit(Edit),
        /// Report whether nit's hooks are in each harness's settings
        Status(Status),
        /// Install nit's hooks into each harness's settings
        Setup(Setup),
        /// Remove nit's hooks from each harness's settings
        Remove(Remove),
    }
}

impl Render for AgentLsOutput {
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
        write!(f, "{}", self.path)
    }
}

impl Render for AgentHooksOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.files.iter().map(|r| r.harnesses.join(", ")).collect();
        let width = names.iter().map(String::len).max().unwrap_or(0);
        for (i, (file, names)) in self.files.iter().zip(&names).enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{names:<width$}  hooks {:<8}  {}", file.hooks, file.path)?;
        }
        if self.dry_run && self.files.iter().any(|file| file.changed) {
            write!(f, "\n(dry run: nothing was changed)")?;
        }
        Ok(())
    }
}

#[derive(Args)]
pub struct Ls {}

impl Op for Ls {
    type Output = Output<AgentLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&AgentLs {})?))
    }
}

fn hooks(
    ctx: &Ctx,
    action: HooksAction,
    dry_run: bool,
) -> Result<Output<AgentHooksOutput>, ServerError> {
    Ok(Output(ctx.client()?.call(&AgentHooks { action, dry_run })?))
}

#[derive(Args)]
pub struct Status {}

impl Op for Status {
    type Output = Output<AgentHooksOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        hooks(ctx, HooksAction::Status, false)
    }
}

#[derive(Args)]
pub struct Setup {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Setup {
    type Output = Output<AgentHooksOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        hooks(ctx, HooksAction::Setup, self.dry_run)
    }
}

#[derive(Args)]
pub struct Remove {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Remove {
    type Output = Output<AgentHooksOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        hooks(ctx, HooksAction::Remove, self.dry_run)
    }
}

#[derive(Args)]
pub struct Edit {}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not use a temporary file for the editor: {0}")]
    Temp(#[source] io::Error),
    #[error(transparent)]
    Editor(#[from] EditorError),
    /// The daemon refused it (a mistake in it, or someone changed the
    /// file first). What was typed is kept, not lost.
    #[error("agents.toml was not changed; what you typed is in {}", saved.display())]
    Rejected {
        #[source]
        source: ClientError,
        saved: PathBuf,
    },
}

impl Op for Edit {
    type Output = Output<AgentLsOutput>;
    type Error = EditError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, EditError> {
        let client = ctx.client()?;
        let before = client.call(&AgentConfig {})?;

        let draft = env::temp_dir().join(format!("nit-{}-agents.toml", process::id()));
        fs::write(&draft, &before.toml).map_err(EditError::Temp)?;
        if let Err(e) = editor::open(&draft) {
            let _ = fs::remove_file(&draft);
            return Err(e.into());
        }
        let after = fs::read_to_string(&draft).map_err(EditError::Temp)?;
        if after == before.toml {
            let _ = fs::remove_file(&draft);
            ui::progress("no change");
            return Ok(Output(client.call(&AgentLs {})?));
        }
        match client.call(&AgentConfigure {
            toml: after,
            expect_revision: Some(before.revision),
        }) {
            Ok(saved) => {
                let _ = fs::remove_file(&draft);
                ui::success(&format!("saved {}", saved.path));
                Ok(Output(saved))
            }
            // Leave the file: it is the only copy of what was typed.
            Err(source) => Err(EditError::Rejected {
                source,
                saved: draft,
            }),
        }
    }
}
