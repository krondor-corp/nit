//! `nit worktree list`.

use std::fmt;

use clap::Args;
use nit_core::worktree;
use serde::Serialize;

use super::{repo_here, LocalError};
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct List {}

#[derive(Serialize)]
pub struct Row {
    pub branch: Option<String>,
    pub head: String,
    pub path: String,
    /// Whether nit made it (it is under `.nit/`).
    pub managed: bool,
}

#[derive(Serialize)]
pub struct ListOutput {
    pub worktrees: Vec<Row>,
}

impl Render for ListOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |row: &Row| row.branch.clone().unwrap_or_else(|| "(detached)".into());
        let width = self
            .worktrees
            .iter()
            .map(|row| name(row).len())
            .max()
            .unwrap_or(0);
        for (i, row) in self.worktrees.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            // nit's own are marked; the rest are listed so nothing checked
            // out is a surprise.
            let mark = if row.managed { "*" } else { " " };
            write!(
                f,
                "{mark} {:<width$}  {}  {}",
                name(row),
                row.head,
                row.path
            )?;
        }
        Ok(())
    }
}

impl Op for List {
    type Output = Output<ListOutput>;
    type Error = LocalError;

    fn run(&self, _ctx: &Ctx) -> Result<Self::Output, LocalError> {
        let repo = repo_here()?;
        let worktrees = worktree::list(&repo)?
            .into_iter()
            .map(|w| Row {
                branch: w.branch,
                head: w.head,
                path: w.path.to_string_lossy().to_string(),
                managed: w.managed,
            })
            .collect();
        Ok(Output(ListOutput { worktrees }))
    }
}
