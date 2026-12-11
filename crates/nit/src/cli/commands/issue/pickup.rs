//! `nit issue pickup` — what the pickup rules would do with each
//! unstarted issue. It changes nothing: the daemon is what picks up, on
//! its timer. The rules are in the config (`nit config edit`).

use std::fmt;

use clap::Args;
use nit_api::pickup::{PickupDecision, PickupLs, PickupLsOutput};

use crate::cli::commands::repo::issues::heading;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

impl Render for PickupLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} of {} picked-up workers running",
            self.active, self.max_workers
        )?;
        if self.projects.is_empty() {
            return write!(
                f,
                "\nno project has pickup rules: add some with `nit config edit`"
            );
        }
        for repo in &self.projects {
            f.write_str("\n")?;
            heading(repo, f)?;
            if let Some(error) = &repo.error {
                write!(f, "\n  ✗ {error}")?;
            }
            for rule in &repo.rules {
                let draft = if rule.draft { ", draft" } else { "" };
                write!(
                    f,
                    "\n  rule {} -> {}{draft}: {}",
                    rule.rule, rule.agent, rule.says
                )?;
            }
            if repo.error.is_none() && repo.away.is_none() && repo.issues.is_empty() {
                write!(f, "\n  no unstarted issues")?;
            }
            let width = repo.issues.iter().map(|i| i.identifier.len()).max();
            let width = width.unwrap_or(0);
            for issue in &repo.issues {
                let what = match &issue.decision {
                    PickupDecision::Take { rule, agent } => format!("rule {rule} -> {agent}"),
                    PickupDecision::Blocked { blocked_by } => {
                        format!("blocked by {}", blocked_by.join(", "))
                    }
                    PickupDecision::Tracked { branch } => format!("already on {branch}"),
                    PickupDecision::NoRule => "no rule matches".to_string(),
                    PickupDecision::NotUnstarted => format!("not unstarted ({})", issue.state),
                };
                write!(
                    f,
                    "\n  {:<width$}  {:<24}  {}",
                    issue.identifier, what, issue.title
                )?;
            }
        }
        Ok(())
    }
}

#[derive(Args, Debug, Clone)]
pub struct Pickup {}

impl Op for Pickup {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<PickupLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&PickupLs {})?))
    }
}
