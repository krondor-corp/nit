//! `nit version` — print this nit's version.

use std::convert::Infallible;
use std::fmt;

use clap::Args;
use nit_core::VERSION;

use crate::cli::op::Op;
use crate::context::AppCtx;

/// Print the version
#[derive(Args, Debug, Clone)]
pub struct Version {}

#[derive(Debug)]
pub struct VersionOutput;

impl fmt::Display for VersionOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "nit {VERSION}")
    }
}

impl Op for Version {
    type Context = ();
    type Error = Infallible;
    type Output = VersionOutput;

    fn build_context(&self, _app: AppCtx) -> Result<(), Infallible> {
        Ok(())
    }

    fn run(&self, _: ()) -> Result<VersionOutput, Infallible> {
        Ok(VersionOutput)
    }
}
