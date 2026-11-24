//! `nit repo add NAME PATH`. The daemon is on this machine, so a
//! relative path is taken from here before it is sent.

use std::fmt;
use std::io;
use std::path::{self, PathBuf};

use clap::Args;
use nit_api::repos::{RepoAdd, RepoInfo};

use crate::cli::client::ClientError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, ContextError, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Add {
    /// What to call it: lowercase letters, digits and dashes
    pub name: String,

    /// Where it is checked out: its root, or anywhere inside it
    pub path: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum AddError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not read the current directory: {0}")]
    Cwd(#[from] io::Error),
}

impl Render for RepoInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {}", self.name, self.path)
    }
}

impl Op for Add {
    type Context = Ctx;
    type Error = AddError;
    type Output = Output<RepoInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, AddError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, AddError> {
        let path = path::absolute(&self.path)?;
        Ok(Output(ctx.client.call(&RepoAdd {
            name: self.name.clone(),
            path: path.to_string_lossy().to_string(),
        })?))
    }
}
