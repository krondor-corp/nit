//! `nit docs rm PATH`.

use std::fmt;

use clap::Args;
use nit_api::docs::{DocRm, DocRmOutput};

use super::DocsError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Rm {
    /// The document's path
    pub path: String,
}

impl Render for DocRmOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deleted {} (its history is kept)", self.path)
    }
}

impl Op for Rm {
    type Output = Output<DocRmOutput>;
    type Error = DocsError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DocsError> {
        Ok(Output(ctx.client()?.call(&DocRm {
            path: self.path.clone(),
            expect_version: None,
        })?))
    }
}
