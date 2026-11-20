//! `nit worker send REPO BRANCH TEXT`.

use std::fmt;

use clap::Args;
use nit_api::workers::{WorkerSend, WorkerSendOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Send {
    pub repo: String,

    pub branch: String,

    /// Typed into the worker's session, followed by Enter
    pub text: String,
}

impl Render for WorkerSendOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sent to {}", self.session)
    }
}

impl Op for Send {
    type Output = Output<WorkerSendOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorkerSend {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            text: self.text.clone(),
        })?))
    }
}
