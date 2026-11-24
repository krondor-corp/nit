//! `nit pickup …` — what the pickup rules would do with each issue, and
//! picking up now. The rules themselves are in the config (`nit config
//! edit`).

use std::fmt;

use clap::Args;
use nit_api::pickup::{PickupLs, PickupLsOutput, PickupRun, PickupRunOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{command_enum, Op, Output, Render};

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum PickupCommand {
        /// Show what pickup would do with each unstarted issue (changes nothing)
        #[command(visible_alias = "list")]
        Ls(Ls),
        /// Pick up now, without waiting for the timer
        Run(Run),
    }
}

impl Render for PickupLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} of {} picked-up workers running",
            self.active, self.max_workers
        )?;
        if self.repos.is_empty() {
            return write!(
                f,
                "\nno repo has pickup rules: add some with `nit config edit`"
            );
        }
        for repo in &self.repos {
            write!(f, "\n{}", repo.repo)?;
            if let Some(error) = &repo.error {
                write!(f, "\n  ✗ {error}")?;
            }
            if repo.error.is_none() && repo.issues.is_empty() {
                write!(f, "\n  no unstarted issues")?;
            }
            let width = repo.issues.iter().map(|i| i.identifier.len()).max();
            let width = width.unwrap_or(0);
            for issue in &repo.issues {
                let what = match issue.decision.as_str() {
                    "take" => format!(
                        "rule {} -> {}",
                        issue.rule.unwrap_or(0),
                        issue.agent.as_deref().unwrap_or("?")
                    ),
                    "blocked" => format!("blocked by {}", issue.blocked_by.join(", ")),
                    "tracked" => format!(
                        "already on {}",
                        issue.branch.as_deref().unwrap_or("a worktree")
                    ),
                    _ => "no rule matches".to_string(),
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

impl Render for PickupRunOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.started.is_empty() && self.waiting.is_empty() && self.failed.is_empty() {
            return write!(f, "nothing to pick up");
        }
        let mut lines = Vec::new();
        for started in &self.started {
            lines.push(format!(
                "started {} -> {} in {} on {}",
                started.issue, started.agent, started.repo, started.branch
            ));
            if let Some(why) = &started.not_moved {
                lines.push(format!("  not moved in Linear: {why}"));
            }
        }
        if !self.waiting.is_empty() {
            lines.push(format!("waiting for room: {}", self.waiting.join(", ")));
        }
        for failed in &self.failed {
            lines.push(format!("✗ {failed}"));
        }
        write!(f, "{}", lines.join("\n"))
    }
}

#[derive(Args)]
pub struct Ls {}

impl Op for Ls {
    type Output = Output<PickupLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&PickupLs {})?))
    }
}

#[derive(Args)]
pub struct Run {}

impl Op for Run {
    type Output = Output<PickupRunOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&PickupRun {})?))
    }
}
