//! `nit logout` — forget the saved login on this machine.
//!
//! The key itself stays valid on the server until it is revoked there;
//! revoking from the CLI is on the roadmap.

use clap::Args;

use crate::cli::config::{self, Config, ConfigError};
use crate::cli::ctx::Ctx;
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;

#[derive(Args)]
pub struct Logout {}

impl Op for Logout {
    type Output = NoOutput;
    type Error = ConfigError;

    fn run(&self, ctx: &Ctx) -> Result<NoOutput, ConfigError> {
        if ctx.saved.api_key.is_none() {
            ui::progress("not logged in");
            return Ok(NoOutput);
        }
        // Keep the server, so `nit login` goes back to the same place.
        let path = config::save(&Config {
            server: ctx.saved.server.clone(),
            api_key: None,
        })?;
        ui::success(&format!("logged out ({})", path.display()));
        Ok(NoOutput)
    }
}
