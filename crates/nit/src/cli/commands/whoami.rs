//! `nit whoami` — who the server says you are.

use std::fmt;

use clap::Args;
use nit_api::auth::{WhoAmI, WhoAmIOutput};

use crate::cli::client::ClientError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Whoami {}

#[derive(Debug, thiserror::Error)]
pub enum WhoamiError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
}

impl Render for WhoAmIOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.email)?;
        if !self.name.is_empty() {
            write!(f, " ({})", self.name)?;
        }
        if self.is_admin {
            write!(f, ", admin")?;
        }
        writeln!(f)?;
        match &self.api_key {
            Some(key) => writeln!(f, "signed in with the key \"{key}\"")?,
            None => writeln!(f, "signed in with a {}", self.via)?,
        }
        write!(f, "workspace: {}", self.workspace)?;
        let others: Vec<&str> = self
            .workspaces
            .iter()
            .map(|w| w.slug.as_str())
            .filter(|slug| *slug != self.workspace)
            .collect();
        if !others.is_empty() {
            write!(f, " (also in: {})", others.join(", "))?;
        }
        Ok(())
    }
}

impl Op for Whoami {
    type Output = Output<WhoAmIOutput>;
    type Error = WhoamiError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, WhoamiError> {
        Ok(Output(ctx.client()?.call(&WhoAmI {})?))
    }
}
