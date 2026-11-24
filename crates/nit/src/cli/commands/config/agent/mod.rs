//! `nit config agent …` — the harnesses and agents on the daemon's
//! machine, and nit's hooks and MCP server in each harness's config.

pub mod ls;
pub mod remove;
pub mod setup;
pub mod status;

use std::fmt;

use clap::Args;
use nit_api::agents::{AgentHooks, AgentHooksOutput, HooksAction};

use crate::cli::commands::ServerError;
use crate::cli::op::{LogSink, Op, Output, Render};
use crate::context::{AppCtx, Ctx};

/// The harnesses and agents, and nit's hooks and MCP server in each harness
#[derive(Args, Debug, Clone)]
pub struct Agent {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List the harnesses and agents a worker can run
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Report whether nit's hooks and MCP server are in each harness's config
    (Status, status::Status),
    /// Install nit's hooks and MCP server into each harness's config
    (Setup, setup::Setup),
    /// Remove nit's hooks and MCP server from each harness's config
    (Remove, remove::Remove),
}

impl Op for Agent {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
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
            writeln!(f, "{names:<width$}  hooks {:<8}  {}", file.hooks, file.path)?;
            write!(
                f,
                "{:<width$}  mcp   {:<8}  {}",
                "", file.mcp, file.mcp_path
            )?;
        }
        if self.dry_run && self.files.iter().any(|file| file.changed) {
            write!(f, "\n(dry run: nothing was changed)")?;
        }
        Ok(())
    }
}

/// Ask the daemon to look at, install or remove nit's hooks and MCP
/// server: what the three commands are.
fn hooks(
    ctx: &Ctx,
    action: HooksAction,
    dry_run: bool,
) -> Result<Output<AgentHooksOutput>, ServerError> {
    Ok(Output(ctx.client.call(&AgentHooks { action, dry_run })?))
}
