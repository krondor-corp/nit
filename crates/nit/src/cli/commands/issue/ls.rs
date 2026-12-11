//! `nit issue ls --team KEY`.

use std::fmt;

use clap::Args;
use nit_api::linear::{IssueLs, IssueLsOutput, IssueState};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {
    /// The team's key, as in its issue ids: KRO
    #[arg(short, long)]
    pub team: String,

    /// The Linear profile the team is in: needed only where more than one has
    /// a team of that key
    #[arg(long)]
    pub profile: Option<String>,

    /// Only this project (repeatable)
    #[arg(short, long = "project")]
    pub projects: Vec<String>,

    /// Only issues with this label (repeatable: all of them)
    #[arg(short, long = "label")]
    pub labels: Vec<String>,

    /// Only states of this type (repeatable): triage, backlog, unstarted,
    /// started, completed, canceled, duplicate
    #[arg(short, long = "state")]
    pub states: Vec<IssueState>,

    /// Only issues assigned to the key's own user
    #[arg(long)]
    pub mine: bool,
}

impl Render for IssueLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return write!(f, "no issues match");
        }
        let id = self.issues.iter().map(|i| i.identifier.len()).max();
        let state = self.issues.iter().map(|i| i.state.as_str().len()).max();
        let (id, state) = (id.unwrap_or(0), state.unwrap_or(0));
        for (i, issue) in self.issues.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{:<id$}  {:<state$}  {}",
                issue.identifier,
                issue.state.as_str(),
                issue.title
            )?;
            let open: Vec<&str> = issue
                .blocked_by
                .iter()
                .filter(|b| !b.done)
                .map(|b| b.identifier.as_str())
                .collect();
            if !open.is_empty() {
                write!(f, "  (blocked by {})", open.join(", "))?;
            }
        }
        Ok(())
    }
}

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<IssueLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&IssueLs {
            team: self.team.clone(),
            profile: self.profile.clone(),
            projects: self.projects.clone(),
            labels: self.labels.clone(),
            states: self.states.clone(),
            mine: self.mine,
        })?))
    }
}
