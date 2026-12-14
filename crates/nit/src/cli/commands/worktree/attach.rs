//! `nit worktree attach PATH`.

use std::fmt;

use clap::Args;
use nit_api::worktrees::{WorktreeAttach, WorktreeInfo};

use crate::cli::commands::worker::attach::absolute;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Attach {
    /// The worktree: any directory in it. Never the repo's main checkout
    pub path: String,
}

/// What `attach` prints: the worktree, and that it is nit's now.
#[derive(Debug)]
pub struct Attached(pub WorktreeInfo);

impl serde::Serialize for Attached {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Render for Attached {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.render(f)?;
        write!(
            f,
            "\nnit tracks it now: `nit wt rm` removes it, and a worker started in it ends \
             when its PR merges, taking the worktree and its local branch"
        )
    }
}

impl Op for Attach {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<Attached>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(Attached(ctx.client.call(&WorktreeAttach {
            path: absolute(&self.path)?,
        })?)))
    }
}
