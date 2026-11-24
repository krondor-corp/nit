//! `nit key ls`.

use std::fmt;

use clap::Args;
use nit_api::keys::{KeyInfo, KeyLs, KeyLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Ls {}

fn state(key: &KeyInfo) -> String {
    match (&key.revoked_at, &key.last_used_at) {
        (Some(at), _) => format!("revoked {at}"),
        (None, Some(at)) => format!("last used {at}"),
        (None, None) => "never used".to_string(),
    }
}

impl Render for KeyLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.keys.is_empty() {
            return write!(f, "no keys: this account needs none on its own machine");
        }
        let width = self.keys.iter().map(|k| k.name.len()).max().unwrap_or(0);
        for (i, key) in self.keys.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{:<12} {:<width$}  {}", key.prefix, key.name, state(key))?;
        }
        Ok(())
    }
}

impl Op for Ls {
    type Output = Output<KeyLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&KeyLs {})?))
    }
}
