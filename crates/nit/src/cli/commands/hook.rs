//! `nit hook ACTIVITY` — what an agent's hooks run, to tell the server
//! what a worker is doing.
//!
//! It must never get in an agent's way: outside a worker's session it
//! does nothing, and it succeeds whatever the server says.
//!
//! When the agent is stopping and the daemon says it may not yet (it has
//! threads to answer, or new ones to take up), the hook prints the
//! harness's answer for that on stdout, and the agent carries on.

use std::convert::Infallible;
use std::env;
use std::fmt;

use clap::{Args, ValueEnum};
use nit_api::workers::WorkerReport;
use nit_api::worktrees::Activity;
use nit_core::config::WORKER_ENV;
use serde_json::json;

use crate::cli::op::Op;
use crate::context::{AppCtx, Ctx};

/// Report what an agent is doing (run by its hooks, not by hand)
#[derive(Args, Debug, Clone)]
pub struct Hook {
    /// What the agent is doing
    #[arg(value_enum)]
    pub activity: Reported,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Reported {
    /// In a turn
    Working,
    /// Finished its turn
    Idle,
    /// Stopped on a question only a person can answer
    Waiting,
}

impl From<Reported> for Activity {
    fn from(reported: Reported) -> Self {
        match reported {
            Reported::Working => Activity::Working,
            Reported::Idle => Activity::Idle,
            Reported::Waiting => Activity::Waiting,
        }
    }
}

/// What the hook says to the harness: nothing, or that the agent is to
/// carry on, and why.
#[derive(Debug)]
pub struct HookOutput(Option<String>);

impl fmt::Display for HookOutput {
    /// Claude Code's answer to a Stop hook that keeps the agent going.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(reason) => write!(f, "{}", json!({ "decision": "block", "reason": reason })),
            None => Ok(()),
        }
    }
}

impl Op for Hook {
    type Context = Ctx;
    type Error = Infallible;
    type Output = HookOutput;

    /// A hook never starts a daemon: with none running there is nobody
    /// to tell.
    fn build_context(&self, app: AppCtx) -> Result<Ctx, Infallible> {
        Ok(Ctx::as_is(app))
    }

    fn run(&self, ctx: Ctx) -> Result<HookOutput, Infallible> {
        let Some(worker) = env::var(WORKER_ENV).ok().filter(|w| !w.is_empty()) else {
            return Ok(HookOutput(None));
        };
        // A hook that failed would only be noise in the agent's session;
        // the daemon's own view of the session is the fallback.
        let report = ctx.client.call(&WorkerReport {
            worker,
            activity: self.activity.into(),
        });
        Ok(HookOutput(report.ok().and_then(|report| report.hold)))
    }
}
