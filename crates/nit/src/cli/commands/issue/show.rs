//! `nit issue show KRO-12`.

use std::fmt;

use clap::Args;
use nit_api::linear::{IssueGet, IssueInfo};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Show {
    /// The issue: KRO-12, or a branch name with one in it
    pub issue: String,

    /// Which Linear connection (default: whichever has the issue)
    #[arg(long)]
    pub connection: Option<String>,
}

impl Render for IssueInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}  {}", self.identifier, self.title)?;
        write!(f, "{} · {}", self.state, self.team)?;
        if let Some(project) = &self.project {
            write!(f, " · {project}")?;
        }
        if !self.labels.is_empty() {
            write!(f, " · {}", self.labels.join(", "))?;
        }
        write!(f, "\n{}", self.url)?;
        if let Some(parent) = &self.parent {
            write!(f, "\nparent: {parent}")?;
        }
        for blocker in &self.blocked_by {
            let done = if blocker.done { " (done)" } else { "" };
            write!(f, "\nblocked by: {}{done}", blocker.identifier)?;
        }
        if let Some(description) = &self.description {
            write!(f, "\n\n{}", description.trim())?;
        }
        for document in &self.documents {
            write!(
                f,
                "\n\n--- Linked document: {} ({}) ---\n{}",
                document.title,
                document.url,
                document.content.trim()
            )?;
        }
        Ok(())
    }
}

impl Op for Show {
    type Output = Output<IssueInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&IssueGet {
            issue: self.issue.clone(),
            connection: self.connection.clone(),
        })?))
    }
}
