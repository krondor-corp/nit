//! `nit spawn REPO [BRANCH] [PROMPT] [--issue ID]` — start a worker.

use std::fmt;

use clap::Args;
use nit_api::workers::PrMode;
use nit_api::workers::WorkerSpawn;
use nit_api::worktrees::WorktreeInfo;

use crate::cli::commands::worktree::describe;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

/// Start a worker: a worktree and an agent in it, or an agent in a
/// profile's home
#[derive(Args, Debug, Clone)]
pub struct Spawn {
    /// A registered repo (see `nit repo ls`), or a profile's name, to work
    /// in its home: no worktree, branch or PR
    pub repo: String,

    /// The branch to work on. A worktree nit tracks for it is used;
    /// otherwise one is made. Leave out with --issue to use Linear's
    /// branch name for the issue. In a home, the worker's name (the
    /// issue's id, if left out)
    #[arg(required_unless_present = "issue")]
    pub branch: Option<String>,

    /// A Linear issue to work on (KRO-12): the agent is given it and the
    /// documents it links to
    #[arg(short, long)]
    pub issue: Option<String>,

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

    /// Which agent on the server's machine to start (see `nit config agent ls`
    /// there); otherwise the repo's in the config, else the default
    #[arg(short, long)]
    pub agent: Option<String>,

    /// The agent opens its PR as a draft, and hears it only while it is
    /// one (default: ready for review, heard while open)
    #[arg(long)]
    pub draft: bool,
}

impl Render for WorktreeInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}  {}", self.repo, self.branch, describe(self))?;
        if let Some(issue) = &self.issue {
            write!(f, "  {issue}")?;
        }
        if let Some(error) = &self.error {
            write!(f, "\n{error}")?;
        }
        Ok(())
    }
}

impl Op for Spawn {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<WorktreeInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&WorkerSpawn {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            issue: self.issue.clone(),
            base: self.base.clone(),
            parent: self.parent.clone(),
            prompt: self.prompt.clone().or_else(|| self.prompt_flag.clone()),
            agent: self.agent.clone(),
            pr_mode: self.draft.then_some(PrMode::Draft),
        })?))
    }
}
