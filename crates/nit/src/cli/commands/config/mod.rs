//! `nit config …` — everything the account sets, in one place: the
//! config file (harnesses, agents, each repo's pickup rules), the
//! briefing workers are given, the Linear connections, and nit's hooks
//! in each harness. All of it is the daemon's to read and write; these
//! commands ask it to.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;

use clap::Args;
use nit_api::agents::{AgentLs, AgentLsOutput, ConfigGet, ConfigGetOutput, ConfigSet};

use crate::cli::client::ClientError;
use crate::cli::commands::agent::AgentCommand;
use crate::cli::commands::briefing::BriefingCommand;
use crate::cli::commands::linear::LinearCommand;
use crate::cli::commands::ServerError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::editor::{self, EditorError};
use crate::cli::op::{command_enum, Op, Output, Render};
use crate::cli::ui;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum ConfigCommand {
        /// Print the config file: harnesses, agents, repos' pickup rules
        Show(Show),
        /// Edit it in $EDITOR; a mistake is refused, not saved
        Edit(Edit),
        /// The harnesses and agents as the daemon finds them, and nit's hooks in each harness
        #[command(subcommand)]
        Agent(AgentCommand),
        /// What every worker's agent is told first: show, edit, reset
        #[command(subcommand)]
        Briefing(BriefingCommand),
        /// The Linear API keys nit reads issues through
        #[command(subcommand)]
        Linear(LinearCommand),
    }
}

impl Render for ConfigGetOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.toml.trim_end())
    }
}

#[derive(Args)]
pub struct Show {}

impl Op for Show {
    type Output = Output<ConfigGetOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let config = ctx.client()?.call(&ConfigGet {})?;
        ui::progress(&config.path);
        Ok(Output(config))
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
    #[error("the config was not changed; what you typed is in {}", saved.display())]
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
        let before = client.call(&ConfigGet {})?;

        let draft = env::temp_dir().join(format!("nit-{}-config.toml", process::id()));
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
        match client.call(&ConfigSet {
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
