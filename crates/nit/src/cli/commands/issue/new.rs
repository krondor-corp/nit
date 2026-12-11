//! `nit issue new` — file a Linear issue for a project, for one of its
//! pickup rules (so the rule's agent takes it) or none. What an agent in
//! a worker's session runs to record work for later.

use std::fmt;

use clap::Args;
use nit_api::linear::{IssueNew, IssueNewOutput, IssuePriority, IssueState};

use crate::cli::commands::repo::here;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

impl Render for IssueNewOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.identifier, self.url)?;
        match (&self.rule, &self.agent) {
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
    /// The project it is for, as the config names it; its repo need not
    /// be on this machine
    #[arg(long, conflicts_with = "repo")]
    pub project: Option<String>,
    /// The repo it is for, where it has one project; else the one you
    /// are in
    #[arg(long)]
    pub repo: Option<String>,
    /// Who it is assigned to: `me` (whoever the key of the project's
    /// Linear profile is), or one user's email or name, bot users
    /// included
    #[arg(long)]
    pub assignee: Option<String>,
    /// A label Linear has, by name; repeat it for more
    #[arg(long = "label")]
    pub labels: Vec<String>,
    /// Its priority: none, low, medium, high or urgent
    #[arg(long)]
    pub priority: Option<IssuePriority>,
    /// The project's pickup rule it is for, by name (`nit repo issues`
    /// lists them; one written in place in a repo's list goes by its number):
    /// it is filed so that rule's agent takes it.
    /// --label adds to the rule's labels; --assignee and --priority
    /// replace its own
    #[arg(long)]
    pub rule: Option<String>,
    /// Which of the rule's alternatives (`any`), counting from 1
    #[arg(long, requires = "rule")]
    pub alternative: Option<usize>,
    /// Its state: triage, backlog, unstarted (the default) or started.
    /// Pickup takes only an unstarted issue
    #[arg(long)]
    pub state: Option<IssueState>,
    /// An issue that blocks it: KRO-12; repeat it for more. Pickup leaves
    /// it until they are all done
    #[arg(long = "blocked-by")]
    pub blocked_by: Vec<String>,
}

impl Op for New {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<IssueNewOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let repo = match (&self.project, &self.repo) {
            (Some(_), _) => None,
            (None, Some(repo)) => Some(repo.clone()),
            (None, None) => Some(here(&ctx, "name one with --project or --repo")?),
        };
        Ok(Output(ctx.client.call(&IssueNew {
            project: self.project.clone(),
            repo,
            title: self.title.clone(),
            description: self.description.clone(),
            rule: self.rule.clone(),
            assignee: self.assignee.clone(),
            labels: self.labels.clone(),
            priority: self.priority,
            alternative: self.alternative,
            state: self.state,
            blocked_by: self.blocked_by.clone(),
        })?))
    }
}
