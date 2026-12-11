//! `nit issue new` — file a Linear issue for a repo, for one of its
//! pickup rules (so the rule's agent takes it) or none. What an agent in
//! a worker's session runs to record work for later.

use std::env;
use std::fmt;
use std::path::Path;

use clap::Args;
use nit_api::linear::{IssueNew, IssueNewOutput, IssuePriority, IssueState};
use nit_api::repos::RepoLs;

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

impl Render for IssueNewOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.identifier, self.url)?;
        match (self.rule, &self.agent) {
            (Some(rule), Some(agent)) => write!(f, "\nrule {rule} takes it: {agent} starts on it"),
            _ => write!(f, "\nno pickup rule takes it"),
        }
    }
}

#[derive(Args, Debug, Clone)]
pub struct New {
    /// Its title
    pub title: String,
    /// What it says, in Markdown
    #[arg(long, short, default_value = "")]
    pub description: String,
    /// The repo it is for; else the one you are in
    #[arg(long)]
    pub repo: Option<String>,
    /// Who it is assigned to: `me` (whoever the daemon's Linear key is),
    /// or one user's email or name, bot users included
    #[arg(long)]
    pub assignee: Option<String>,
    /// A label Linear has, by name; repeat it for more
    #[arg(long = "label")]
    pub labels: Vec<String>,
    /// Its priority: none, low, medium, high or urgent
    #[arg(long)]
    pub priority: Option<IssuePriority>,
    /// The repo's pickup rule it is for, counting from 1 (`nit issue
    /// pickup` lists them): it is filed so that rule's agent takes it.
    /// --label adds to the rule's labels; --assignee and --priority
    /// replace its own
    #[arg(long)]
    pub rule: Option<usize>,
    /// Which of the rule's alternatives (`any`), counting from 1
    #[arg(long, requires = "rule")]
    pub alternative: Option<usize>,
    /// Its state: triage, backlog, unstarted (the default) or started.
    /// Pickup takes only an unstarted issue
    #[arg(long)]
    pub state: Option<IssueState>,
}

impl Op for New {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<IssueNewOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let repo = match &self.repo {
            Some(repo) => repo.clone(),
            None => repo_here(&ctx)?,
        };
        Ok(Output(ctx.client.call(&IssueNew {
            repo,
            title: self.title.clone(),
            description: self.description.clone(),
            rule: self.rule,
            assignee: self.assignee.clone(),
            labels: self.labels.clone(),
            priority: self.priority,
            alternative: self.alternative,
            state: self.state,
        })?))
    }
}

/// The repo whose checkout (or one of whose worktrees) you are in.
fn repo_here(ctx: &Ctx) -> Result<String, ServerError> {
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
        .ok_or_else(|| {
            ServerError::Usage("you aren't in a repo nit knows: name one with --repo".to_string())
        })
}
