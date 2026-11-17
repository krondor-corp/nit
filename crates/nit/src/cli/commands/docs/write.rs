//! `nit docs write PATH [--file F]` — a document's whole content, from a
//! file or stdin.

use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use clap::Args;
use nit_api::docs::{DocWrite, DocWritten};

use crate::cli::client::ClientError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Write {
    /// Where to write, e.g. skills/review.md
    pub path: String,

    /// Read the content from this file (default: stdin)
    #[arg(short, long)]
    pub file: Option<PathBuf>,

    /// Set the document's tags to these (repeat; default: keep its tags)
    #[arg(short, long = "tag")]
    pub tags: Vec<String>,

    /// Only write if the document is at this version (0: only if new)
    #[arg(long)]
    pub expect: Option<i64>,
}

#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("{path}: {source}")]
    Read {
        path: String,
        #[source]
        source: io::Error,
    },
}

impl Render for DocWritten {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.created, self.changed) {
            (true, _) => write!(f, "created {} (v{})", self.path, self.version),
            (false, true) => write!(f, "wrote {} (v{})", self.path, self.version),
            (false, false) => write!(f, "{} is unchanged (v{})", self.path, self.version),
        }
    }
}

impl Op for Write {
    type Output = Output<DocWritten>;
    type Error = WriteError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, WriteError> {
        let client = ctx.client()?;
        let content = match &self.file {
            Some(file) => fs::read_to_string(file).map_err(|source| WriteError::Read {
                path: file.display().to_string(),
                source,
            })?,
            None => {
                let mut text = String::new();
                io::stdin()
                    .read_to_string(&mut text)
                    .map_err(|source| WriteError::Read {
                        path: "stdin".to_string(),
                        source,
                    })?;
                text
            }
        };
        Ok(Output(client.call(&DocWrite {
            path: self.path.clone(),
            content,
            tags: (!self.tags.is_empty()).then(|| self.tags.clone()),
            expect_version: self.expect,
        })?))
    }
}
