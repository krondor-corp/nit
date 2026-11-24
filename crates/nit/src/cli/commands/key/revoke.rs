//! `nit key revoke`.

use std::fmt;

use clap::Args;
use nit_api::keys::{KeyInfo, KeyRevoke};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Revoke {
    /// The start of the key's token, as `nit key ls` shows it
    pub prefix: String,
}

impl Render for KeyInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "revoked \"{}\" ({})", self.name, self.prefix)
    }
}

impl Op for Revoke {
    type Output = Output<KeyInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&KeyRevoke {
            prefix: self.prefix.clone(),
        })?))
    }
}
