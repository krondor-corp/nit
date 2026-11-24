//! `nit config agent ls` — the harnesses the daemon finds installed, and
//! the agents made of them.

use std::fmt;

use clap::Args;
use nit_api::agents::{AgentLs, AgentLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {}

impl Render for AgentLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let widest = |lengths: &mut dyn Iterator<Item = usize>| lengths.max().unwrap_or(0);
        writeln!(f, "harnesses")?;
        let name = widest(&mut self.harnesses.iter().map(|h| h.name.len()));
        for harness in &self.harnesses {
            let version = harness.version.as_deref().unwrap_or("?");
            writeln!(
                f,
                "  {:<name$}  {} {version}  hooks {:<8}  mcp {:<8}  {}",
                harness.name, harness.provider, harness.hooks, harness.mcp, harness.settings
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

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<AgentLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&AgentLs {})?))
    }
}
