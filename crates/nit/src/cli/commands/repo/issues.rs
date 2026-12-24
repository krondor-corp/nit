//! `nit repo issues [REPO]` — a project's open Linear issues and pickup
//! rules, and what pickup would do with each: the repo's one project, or
//! the one named with `--project`.

use std::fmt;

use clap::Args;
use nit_api::pickup::{PickupDecision, PickupProject};
use nit_api::repos::RepoIssues;

use crate::cli::commands::repo::here;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

impl Render for PickupProject {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        heading(self, f)?;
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

/// A project's name, the repo (or home) it is worked in, and why it is not worked here if it
/// isn't.
pub fn heading(board: &PickupProject, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}", board.project)?;
    if let Some(repo) = board.repo.as_ref().filter(|repo| **repo != board.project) {
        write!(f, " (in {repo})")?;
    }
    if let Some(away) = &board.away {
        write!(f, "\n  not on this machine: {away}")?;
    }
    Ok(())
}

#[derive(Args, Debug, Clone)]
pub struct Issues {
    /// A registered repo's name (see `nit repo ls`), where it has one
    /// project; else the one you are in
    pub repo: Option<String>,
    /// A project's name, as the config has it, instead of a repo
    #[arg(long, conflicts_with = "repo")]
    pub project: Option<String>,
}

impl Op for Issues {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<PickupProject>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let repo = match (&self.project, &self.repo) {
            (Some(_), _) => None,
            (None, Some(repo)) => Some(repo.clone()),
            (None, None) => Some(here(&ctx, "name one, or a --project")?),
        };
        Ok(Output(ctx.client.call(&RepoIssues {
            repo,
            project: self.project.clone(),
        })?))
    }
}
