//! `nit docs ls [PREFIX]`.

use std::fmt;

use clap::Args;
use nit_api::docs::{DocLs, DocLsOutput};

use super::DocsError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Ls {
    /// Only documents at or under this path
    pub prefix: Option<String>,

    /// Only documents with this tag (repeat for several: all must match)
    #[arg(short, long = "tag")]
    pub tags: Vec<String>,
}

impl Render for DocLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.documents.is_empty() {
            return write!(f, "no documents");
        }
        let width = self
            .documents
            .iter()
            .map(|d| d.path.len())
            .max()
            .unwrap_or(0);
        for (i, doc) in self.documents.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{:<width$}  v{:<3} {:>7}",
                doc.path,
                doc.version,
                size(doc.size)
            )?;
            if !doc.tags.is_empty() {
                write!(f, "  {}", doc.tags.join(" "))?;
            }
        }
        Ok(())
    }
}

/// `812 B`, `3.4 KB`, `1.0 MB`.
pub(super) fn size(bytes: i64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{:.1} MB", b / (KB * KB))
    }
}

impl Op for Ls {
    type Output = Output<DocLsOutput>;
    type Error = DocsError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DocsError> {
        Ok(Output(ctx.client()?.call(&DocLs {
            prefix: self.prefix.clone(),
            tags: self.tags.clone(),
        })?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_at_a_glance() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(812), "812 B");
        assert_eq!(size(3482), "3.4 KB");
        assert_eq!(size(1024 * 1024), "1.0 MB");
    }
}
