//! `nit worker send REPO BRANCH TEXT`.

use std::fmt;

use clap::Args;
use nit_api::workers::{WorkerSend, WorkerSendOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Send {
    pub repo: String,

    pub branch: String,

    /// What to say: the next message in its task thread, delivered as
    /// threads are
    pub text: String,
}

impl Render for WorkerSendOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "said in its task thread {}", self.thread)
    }
}

impl Op for Send {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<WorkerSendOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&WorkerSend {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            text: self.text.clone(),
        })?))
    }
}
