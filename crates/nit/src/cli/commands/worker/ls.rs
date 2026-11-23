//! `nit worker ls [REPO]`.

use std::fmt;

use clap::Args;
use nit_api::workers::{WorkerLs, WorkerLsOutput};

use super::describe;
use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Ls {
    /// Only this repo's workers
    pub repo: Option<String>,
}

impl Render for WorkerLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.workers.is_empty() {
            return write!(f, "no workers: start one with `nit spawn <repo> <branch>`");
        }
        let names: Vec<String> = self
            .workers
            .iter()
            .map(|w| format!("{} {}", w.repo, w.branch))
            .collect();
        let states: Vec<String> = self.workers.iter().map(describe).collect();
        let name_width = names.iter().map(String::len).max().unwrap_or(0);
        let state_width = states.iter().map(String::len).max().unwrap_or(0);
        for (i, worker) in self.workers.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{:<name_width$}  {:<state_width$}", names[i], states[i])?;
            if let Some(agent) = &worker.agent {
                write!(f, "  {agent}")?;
            }
            if let Some(session) = &worker.session {
                write!(f, "  {} {session}", worker.mux)?;
            }
            // The first line says what went wrong; `--json` has it all.
            if let Some(line) = worker.error.as_deref().and_then(|e| e.lines().next()) {
                write!(f, "\n    {line}")?;
            }
        }
        Ok(())
    }
}

impl Op for Ls {
    type Output = Output<WorkerLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorkerLs {
            repo: self.repo.clone(),
        })?))
    }
}
