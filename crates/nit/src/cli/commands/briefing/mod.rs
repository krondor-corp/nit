//! `nit config briefing …` — what nit adds to the system prompt of every
//! worker's agent: where it is working, what it can call, how to
//! proceed. Yours to read and change.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;

use clap::Args;
use nit_api::briefing::{BriefingGet, BriefingInfo, BriefingReset, BriefingSet};

use crate::cli::client::ClientError;
use crate::cli::commands::ServerError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::editor::{self, EditorError};
use crate::cli::op::{command_enum, Op, Output, Render};
use crate::cli::ui;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum BriefingCommand {
        /// Print the briefing every worker's agent is given
        Show(Show),
        /// Edit it in $EDITOR
        Edit(Edit),
        /// Go back to the one nit ships
        Reset(Reset),
    }
}

impl Render for BriefingInfo {
    /// The text alone, so it can be piped or compared.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text.trim_end())
    }
}

fn say_which(info: &BriefingInfo) {
    if info.shipped {
        ui::progress("this is the briefing nit ships; `nit config briefing edit` makes it yours");
    } else {
        ui::progress(&format!("your own briefing ({})", info.path));
    }
}

#[derive(Args)]
pub struct Show {}

impl Op for Show {
    type Output = Output<BriefingInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let info = ctx.client()?.call(&BriefingGet {})?;
        say_which(&info);
        Ok(Output(info))
    }
}

#[derive(Args)]
pub struct Reset {}

impl Op for Reset {
    type Output = Output<BriefingInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let info = ctx.client()?.call(&BriefingReset {})?;
        ui::success("back to the briefing nit ships");
        Ok(Output(info))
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
    /// What was typed is kept, not lost.
    #[error("the briefing was not changed; what you typed is in {}", saved.display())]
    Rejected {
        #[source]
        source: ClientError,
        saved: PathBuf,
    },
}

impl Op for Edit {
    type Output = Output<BriefingInfo>;
    type Error = EditError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, EditError> {
        let client = ctx.client()?;
        let before = client.call(&BriefingGet {})?;
        let draft = env::temp_dir().join(format!("nit-{}-briefing.md", process::id()));
        fs::write(&draft, &before.text).map_err(EditError::Temp)?;
        if let Err(e) = editor::open(&draft) {
            let _ = fs::remove_file(&draft);
            return Err(e.into());
        }
        let after = fs::read_to_string(&draft).map_err(EditError::Temp)?;
        if after == before.text {
            let _ = fs::remove_file(&draft);
            ui::progress("no change");
            return Ok(Output(before));
        }
        match client.call(&BriefingSet {
            text: after,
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
