//! `nit docs cat PATH` — the document's content, as it is, on stdout.

use std::fmt;

use clap::Args;
use nit_api::docs::{DocCat, DocCatOutput};

use super::DocsError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Cat {
    /// The document's path
    pub path: String,

    /// An earlier version (default: the latest)
    #[arg(long)]
    pub version: Option<i64>,
}

impl Render for DocCatOutput {
    /// Just the content, so it pipes and redirects as the file it is.
    /// The version and tags are in `--json`.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.content.strip_suffix('\n').unwrap_or(&self.content))
    }
}

impl Op for Cat {
    type Output = Output<DocCatOutput>;
    type Error = DocsError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DocsError> {
        Ok(Output(ctx.client()?.call(&DocCat {
            path: self.path.clone(),
            version: self.version,
        })?))
    }
}
