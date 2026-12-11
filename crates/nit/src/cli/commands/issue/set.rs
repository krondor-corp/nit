//! `nit issue set KRO-12 …` — change an issue after it is filed: only
//! what is named changes.

use clap::Args;
use nit_api::linear::{IssueInfo, IssuePriority, IssueSet, IssueState};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Set {
    /// The issue: KRO-12, or a branch name with one in it
    pub issue: String,
    /// The Linear profile it is in: needed only where more than one has
    /// a team of its key
    #[arg(long)]
    pub profile: Option<String>,
    /// Its state: backlog, unstarted, started, completed or canceled. It
    /// moves to its team's first state of that type
    #[arg(long)]
    pub state: Option<IssueState>,
    /// Its title
    #[arg(long)]
    pub title: Option<String>,
    /// What it says, in Markdown: all of it
    #[arg(long, short)]
    pub description: Option<String>,
    /// Who it is assigned to: `me` (whoever the key of its Linear
    /// profile is), `none`, or one user's email or name, bot users
    /// included
    #[arg(long)]
    pub assignee: Option<String>,
    /// A label Linear has, by name, to add; repeat it for more. Its
    /// other labels stay
    #[arg(long = "label")]
    pub add_labels: Vec<String>,
    /// A label to take off, by name; repeat it for more
    #[arg(long = "unlabel")]
    pub remove_labels: Vec<String>,
    /// Its priority: none, low, medium, high or urgent
    #[arg(long)]
    pub priority: Option<IssuePriority>,
    /// An issue that blocks it, to add: KRO-12; repeat it for more. What
    /// else blocks it stays
    #[arg(long = "blocked-by")]
    pub blocked_by: Vec<String>,
    /// An issue that blocks it, to take off; repeat it for more
    #[arg(long = "unblocked-by")]
    pub unblocked_by: Vec<String>,
}

impl Op for Set {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<IssueInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&IssueSet {
            issue: self.issue.clone(),
            profile: self.profile.clone(),
            state: self.state,
            title: self.title.clone(),
            description: self.description.clone(),
            assignee: self.assignee.clone(),
            add_labels: self.add_labels.clone(),
            remove_labels: self.remove_labels.clone(),
            priority: self.priority,
            blocked_by: self.blocked_by.clone(),
            unblocked_by: self.unblocked_by.clone(),
        })?))
    }
}
