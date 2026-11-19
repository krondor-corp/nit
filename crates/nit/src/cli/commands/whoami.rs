//! `nit whoami` — which key this machine uses, and the workspace it acts
//! in, as the server sees them.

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
        writeln!(f, "key: \"{}\" ({}…)", self.api_key, self.key_prefix)?;
        write!(f, "workspace: {}", self.workspace)?;
        if self.workspace_name != self.workspace {
            write!(f, " ({})", self.workspace_name)?;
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
