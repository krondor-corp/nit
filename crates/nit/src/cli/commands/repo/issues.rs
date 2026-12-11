//! `nit repo issues [REPO]` — a repo's open Linear issues and pickup
//! rules, and what pickup would do with each.

use std::fmt;

use clap::Args;
use nit_api::pickup::{PickupDecision, PickupRepo};
use nit_api::repos::RepoIssues;

use crate::cli::commands::repo::here;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

impl Render for PickupRepo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repo)?;
        if let Some(error) = &self.error {
            write!(f, "\n  ✗ {error}")?;
        }
        for rule in &self.rules {
            let draft = if rule.draft { ", draft" } else { "" };
            write!(
                f,
                "\n  rule {} -> {}{draft}: {}",
                rule.rule, rule.agent, rule.says
            )?;
        }
        if self.error.is_none() && self.issues.is_empty() {
            write!(f, "\n  no open issues")?;
        }
        let width = self.issues.iter().map(|i| i.identifier.len()).max();
        let width = width.unwrap_or(0);
        for issue in &self.issues {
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
        Ok(())
    }
}

#[derive(Args, Debug, Clone)]
pub struct Issues {
    /// A registered repo's name (see `nit repo ls`); else the one you are in
    pub repo: Option<String>,
}

impl Op for Issues {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<PickupRepo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let repo = match &self.repo {
            Some(repo) => repo.clone(),
            None => here(&ctx, "name one")?,
        };
        Ok(Output(ctx.client.call(&RepoIssues { repo })?))
    }
}
