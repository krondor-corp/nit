//! `nit tui`, and `nit` with no command — the terminal UI.

use clap::Args;

use crate::cli::op::{NoOutput, Op};
use crate::context::{AppCtx, ContextError, Ctx};
use crate::tui::{self, TuiError};

/// Workers, their diffs, and the threads on them, to read and comment on
/// (what `nit` alone opens)
#[derive(Args, Debug, Clone)]
pub struct Tui {}

#[derive(Debug, thiserror::Error)]
pub enum TuiCommandError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Tui(#[from] TuiError),
}

impl Op for Tui {
    type Context = Ctx;
    type Error = TuiCommandError;
    type Output = NoOutput;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, TuiCommandError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<NoOutput, TuiCommandError> {
        tui::run(&ctx)?;
        Ok(NoOutput)
    }
}
