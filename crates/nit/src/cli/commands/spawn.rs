//! `nit spawn REPO BRANCH [PROMPT]` — start a worker on the server.

use std::fmt;

use clap::Args;
use nit_api::workers::WorkerSpawn;
use nit_api::worktrees::WorktreeInfo;

use crate::cli::commands::worktree::describe;
use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Spawn {
    /// A registered repo (see `nit repo ls`)
    pub repo: String,

    /// The branch to work on. A worktree nit tracks for it is used;
    /// otherwise one is made
    pub branch: String,

    /// What to tell the agent to do
    #[arg(conflicts_with = "prompt_flag")]
    pub prompt: Option<String>,

    /// The same, as a flag
    #[arg(short = 'p', long = "prompt", value_name = "PROMPT")]
    pub prompt_flag: Option<String>,

    /// What a new branch forks from: any ref, or another worker's branch
    #[arg(short, long)]
    pub base: Option<String>,

    /// The branch of the worker this one reports to
    #[arg(long)]
    pub parent: Option<String>,

    /// Which agent on the server's machine to start (see `nit agent ls`
    /// there); otherwise the repo's nit.toml, else the default
    #[arg(short, long)]
    pub agent: Option<String>,
}

impl Render for WorktreeInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}  {}", self.repo, self.branch, describe(self))?;
        if let Some(error) = &self.error {
            write!(f, "\n{error}")?;
        }
        Ok(())
    }
}

impl Op for Spawn {
    type Output = Output<WorktreeInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorkerSpawn {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            base: self.base.clone(),
            parent: self.parent.clone(),
            prompt: self.prompt.clone().or_else(|| self.prompt_flag.clone()),
            agent: self.agent.clone(),
        })?))
    }
}
