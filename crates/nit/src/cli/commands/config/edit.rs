//! `nit config edit` — the config file in `$EDITOR`. The daemon checks
//! what comes back whole and refuses a mistake, or a change made in the
//! meantime; what was typed is kept either way.

use std::path::PathBuf;

use clap::Args;
use nit_api::agents::{AgentLs, AgentLsOutput, ConfigGet, ConfigSet};

use crate::cli::client::ClientError;
use crate::cli::editor::{Draft, DraftError};
use crate::cli::op::{Op, Output};
use crate::cli::ui;
use crate::context::{AppCtx, ContextError, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Edit {}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Draft(#[from] DraftError),
    #[error("the config was not changed ({reason}); what you typed is in {}", saved.display())]
    Rejected { reason: ClientError, saved: PathBuf },
}

impl Op for Edit {
    type Context = Ctx;
    type Error = EditError;
    type Output = Output<AgentLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, EditError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, EditError> {
        let client = ctx.client;
        let before = client.call(&ConfigGet {})?;
        let draft = Draft::edit("config.toml", &before.toml)?;
        if draft.text() == before.toml {
            draft.discard();
            ui::progress("no change");
            return Ok(Output(client.call(&AgentLs {})?));
        }
        let change = ConfigSet {
            toml: draft.text().to_string(),
            expect_revision: Some(before.revision),
        };
        match client.call(&change) {
            Ok(saved) => {
                draft.discard();
                ui::success(&format!("saved {}", saved.path));
                Ok(Output(saved))
            }
            Err(reason) => Err(EditError::Rejected {
                reason,
                saved: draft.path().to_path_buf(),
            }),
        }
    }
}
