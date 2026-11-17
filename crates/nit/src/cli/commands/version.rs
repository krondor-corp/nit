//! `nit version` — print the CLI's version.

use std::convert::Infallible;
use std::fmt;

use clap::Args;

use crate::cli::ctx::Ctx;
use crate::cli::op::Op;

#[derive(Args)]
pub struct Version {}

pub struct VersionOutput;

impl fmt::Display for VersionOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "nit {}", env!("CARGO_PKG_VERSION"))
    }
}

impl Op for Version {
    type Output = VersionOutput;
    type Error = Infallible;

    fn run(&self, _ctx: &Ctx) -> Result<VersionOutput, Infallible> {
        Ok(VersionOutput)
    }
}
