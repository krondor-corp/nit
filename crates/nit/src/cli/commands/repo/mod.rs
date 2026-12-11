//! `nit repo …` — the checkouts on the server's machine that work is
//! spawned in. Server commands: each is one procedure.

pub mod add;
pub mod issues;
pub mod ls;
pub mod prune;
pub mod rm;

use std::env;
use std::path::Path;

use clap::Args;
use nit_api::repos::RepoLs;

use crate::cli::commands::ServerError;
use crate::cli::op::{LogSink, Op};
use crate::context::{AppCtx, Ctx};

/// The repos work is spawned in
#[derive(Args, Debug, Clone)]
pub struct Repo {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Register a checkout on the server's machine, by name
    (Add, add::Add),
    /// List the registered repos
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// List a repo's open Linear issues and pickup rules (see `nit issue pickup` for all repos)
    (Issues, issues::Issues),
    /// Forget a repo (nothing on disk is touched)
    (Rm, rm::Rm),
    /// Let go of the snapshots of its removed workers (their threads' diffs)
    (Prune, prune::Prune),
}

impl Op for Repo {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
    }
}

/// The repo whose checkout (or one of whose worktrees) you are in.
pub fn here(ctx: &Ctx, hint: &str) -> Result<String, ServerError> {
    let here = env::current_dir()
        .and_then(|dir| dir.canonicalize())
        .map_err(|e| ServerError::Usage(format!("where you are: {e}")))?;
    let repos = ctx.client.call(&RepoLs {})?.repos;
    repos
        .into_iter()
        .filter(|repo| {
            Path::new(&repo.path)
                .canonicalize()
                .is_ok_and(|root| here.starts_with(root))
        })
        .max_by_key(|repo| repo.path.len())
        .map(|repo| repo.name)
        .ok_or_else(|| ServerError::Usage(format!("you aren't in a repo nit knows: {hint}")))
}
