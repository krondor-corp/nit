//! `nit config agent …` — the harnesses and agents on the daemon's
//! machine, and nit's hooks in each harness's settings.

pub mod ls;
pub mod remove;
pub mod setup;
pub mod status;

use std::fmt;

use nit_api::agents::{AgentHooks, AgentHooksOutput, HooksAction};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{command_enum, Output, Render};

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum AgentCommand {
        /// List the harnesses and agents a worker can run
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Report whether nit's hooks are in each harness's settings
        Status(status::Status),
        /// Install nit's hooks into each harness's settings
        Setup(setup::Setup),
        /// Remove nit's hooks from each harness's settings
        Remove(remove::Remove),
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

/// Ask the daemon to look at, install or remove nit's hooks: what the
/// three hook commands are.
fn hooks(
    ctx: &Ctx,
    action: HooksAction,
    dry_run: bool,
) -> Result<Output<AgentHooksOutput>, ServerError> {
    Ok(Output(ctx.client()?.call(&AgentHooks { action, dry_run })?))
}
