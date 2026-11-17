//! `nit worktree create <branch>`.

use std::fmt;

use clap::Args;
use nit_core::{worktree, CreateOptions, Created, Source};
use serde::Serialize;

use super::{repo_here, LocalError};
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};
use crate::cli::ui;

#[derive(Args)]
pub struct Create {
    /// The branch: an existing one, one on the remote, or a new name
    pub branch: String,

    /// What a new branch forks from (default: nit.toml's base, else the
    /// remote's default branch, else HEAD)
    #[arg(short, long)]
    pub base: Option<String>,

    /// Skip nit.toml's copy and on_create steps
    #[arg(long)]
    pub no_setup: bool,
}

/// What `create` prints: the path, so `cd "$(nit wt create x)"` works.
#[derive(Serialize)]
pub struct CreateOutput {
    pub path: String,
    pub branch: String,
    /// `local`, `remote`, or `new`.
    pub source: &'static str,
    /// What it tracks (`remote`) or forked from (`new`).
    pub from: Option<String>,
}

impl Render for CreateOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.path)
    }
}

impl From<Created> for CreateOutput {
    fn from(created: Created) -> Self {
        let (source, from) = match created.source {
            Source::Local => ("local", None),
            Source::Remote(remote) => ("remote", Some(remote)),
            Source::New(base) => ("new", Some(base)),
        };
        Self {
            path: created.path.to_string_lossy().to_string(),
            branch: created.branch,
            source,
            from,
        }
    }
}

impl Op for Create {
    type Output = Output<CreateOutput>;
    type Error = LocalError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, LocalError> {
        let repo = repo_here()?;
        let created = worktree::create(
            &repo,
            &self.branch,
            &CreateOptions {
                base: self.base.clone(),
                no_setup: self.no_setup,
            },
        )?;
        let output = CreateOutput::from(created);
        let branch = ui::highlight(&output.branch);
        ui::success(&match (output.source, &output.from) {
            ("remote", Some(remote)) => format!("worktree for {branch}, tracking {remote}"),
            ("new", Some(base)) => format!("worktree for the new branch {branch}, from {base}"),
            _ => format!("worktree for {branch}"),
        });
        Ok(Output(output))
    }
}
