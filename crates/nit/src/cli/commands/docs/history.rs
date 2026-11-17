//! `nit docs history PATH`.

use std::fmt;

use clap::Args;
use nit_api::docs::{DocHistory, DocHistoryOutput};

use super::ls::size;
use super::DocsError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct History {
    /// The document's path (a deleted document's history is still there)
    pub path: String,
}

impl Render for DocHistoryOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, v) in self.versions.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            let what = if v.deleted {
                "deleted".to_string()
            } else {
                size(v.size)
            };
            write!(
                f,
                "v{:<3} {}  {:>8}  {} via {}",
                v.version,
                v.created_at,
                what,
                v.author.as_deref().unwrap_or("(removed account)"),
                v.via,
            )?;
        }
        Ok(())
    }
}

impl Op for History {
    type Output = Output<DocHistoryOutput>;
    type Error = DocsError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DocsError> {
        Ok(Output(ctx.client()?.call(&DocHistory {
            path: self.path.clone(),
        })?))
    }
}
