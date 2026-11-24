//! `nit key create`.

use std::fmt;

use clap::Args;
use nit_api::keys::{KeyCreate, KeyCreated};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};
use crate::cli::ui;

#[derive(Args)]
pub struct Create {
    /// What the key is for: a machine, an agent
    #[arg(long, default_value = "default")]
    pub name: String,
}

impl Render for KeyCreated {
    /// The token alone, so it can be piped or captured.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.token)
    }
}

impl Op for Create {
    type Output = Output<KeyCreated>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let created = ctx.client()?.call(&KeyCreate {
            name: self.name.clone(),
        })?;
        ui::progress(&format!(
            "a key \"{}\". This is the only time it is shown.",
            created.key.name
        ));
        Ok(Output(created))
    }
}
