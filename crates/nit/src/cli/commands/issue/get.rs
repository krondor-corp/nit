//! `nit issue get [KRO-12]` — with no issue named, the one the current
//! branch is for.

use std::env;
use std::fmt;
use std::io;

use clap::Args;
use nit_api::linear::{IssueGet, IssueInfo};

use crate::cli::client::ClientError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, ContextError, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Get {
    /// The issue: KRO-12, or a branch name with one in it. Left out, it
    /// is the issue this directory's branch is for
    pub issue: Option<String>,
    /// The Linear profile it is in: needed only where more than one has
    /// a team of its key
    #[arg(long)]
    pub profile: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum GetError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not read the current directory: {0}")]
    Cwd(io::Error),
}

impl Render for IssueInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}  {}", self.identifier, self.title)?;
        write!(f, "{} · {}", self.state, self.team)?;
        if let Some(project) = &self.project {
            write!(f, " · {project}")?;
        }
        if let Some(assignee) = &self.assignee {
            write!(f, " · {assignee}")?;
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

impl Op for Get {
    type Context = Ctx;
    type Error = GetError;
    type Output = Output<IssueInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, GetError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, GetError> {
        // With no issue named, the daemon works it out from where this
        // was run.
        let path = match &self.issue {
            Some(_) => None,
            None => {
                let cwd = env::current_dir().map_err(GetError::Cwd)?;
                Some(cwd.to_string_lossy().to_string())
            }
        };
        Ok(Output(ctx.client.call(&IssueGet {
            issue: self.issue.clone(),
            path,
            profile: self.profile.clone(),
        })?))
    }
}
