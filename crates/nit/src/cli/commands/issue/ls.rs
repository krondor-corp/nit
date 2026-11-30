//! `nit issue ls --team KEY`.

use std::fmt;

use clap::Args;
use nit_api::linear::{IssueLs, IssueLsOutput, StateKind};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {
    /// The team's key, as in its issue ids: KRO
    #[arg(short, long)]
    pub team: String,

    /// Only this project (repeatable)
    #[arg(short, long = "project")]
    pub projects: Vec<String>,

    /// Only issues with this label (repeatable: all of them)
    #[arg(short, long = "label")]
    pub labels: Vec<String>,

    /// Only this kind of state (repeatable): triage, backlog, unstarted,
    /// started, completed, canceled
    #[arg(short, long = "state")]
    pub states: Vec<StateKind>,

    /// Only issues assigned to the connection's own user
    #[arg(long)]
    pub mine: bool,

    /// Which Linear connection, when there is more than one
    #[arg(long)]
    pub connection: Option<String>,
}

impl Render for IssueLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return write!(f, "no issues match");
        }
        let id = self.issues.iter().map(|i| i.identifier.len()).max();
        let state = self.issues.iter().map(|i| i.state.len()).max();
        let (id, state) = (id.unwrap_or(0), state.unwrap_or(0));
        for (i, issue) in self.issues.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{:<id$}  {:<state$}  {}",
                issue.identifier, issue.state, issue.title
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
            projects: self.projects.clone(),
            labels: self.labels.clone(),
            states: self.states.clone(),
            mine: self.mine,
            connection: self.connection.clone(),
        })?))
    }
}
