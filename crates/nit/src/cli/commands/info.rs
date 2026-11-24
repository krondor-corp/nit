//! `nit info` — what the server is and what it can be asked.

use std::fmt;

use clap::Args;
use nit_api::server::{ServerInfo, ServerInfoOutput};

use crate::cli::client::ClientError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, ContextError, Ctx};

/// What the daemon is and what it can be asked
#[derive(Args, Debug, Clone)]
pub struct Info {}

#[derive(Debug, thiserror::Error)]
pub enum InfoError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
}

impl Render for ServerInfoOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} {}", self.name, self.version)?;
        writeln!(f, "procedures: {}", self.procedures.join(", "))?;
        write!(f, "mcp tools:  {}", self.mcp_tools.join(", "))
    }
}

impl Op for Info {
    type Context = Ctx;
    type Error = InfoError;
    type Output = Output<ServerInfoOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, InfoError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, InfoError> {
        Ok(Output(ctx.client.call(&ServerInfo {})?))
    }
}
