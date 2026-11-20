//! `nit repo add NAME PATH`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoAdd, RepoInfo};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Add {
    /// What to call it: lowercase letters, digits and dashes
    pub name: String,

    /// An absolute path on the server's machine, inside the checkout
    pub path: String,
}

impl Render for RepoInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {}", self.name, self.path)
    }
}

impl Op for Add {
    type Output = Output<RepoInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&RepoAdd {
            name: self.name.clone(),
            path: self.path.clone(),
        })?))
    }
}
