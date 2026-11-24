//! `nit hook ACTIVITY` — what an agent's hooks run, to tell the server
//! what a worker is doing.
//!
//! It must never get in an agent's way: outside a worker's session it
//! does nothing, and it succeeds whatever the server says.

use std::convert::Infallible;
use std::env;

use clap::{Args, ValueEnum};
use nit_api::workers::{Activity, WorkerReport};

use crate::cli::ctx::Ctx;
use crate::cli::op::{NoOutput, Op};

/// The worker a session belongs to. Set by the server in every session
/// it starts.
pub const WORKER_ENV: &str = "NIT_WORKER";

#[derive(Args)]
pub struct Hook {
    /// What the agent is doing
    #[arg(value_enum)]
    pub activity: Reported,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Reported {
    /// In a turn
    Working,
    /// Finished its turn
    Idle,
    /// Stopped on a question only a person can answer
    Waiting,
}

impl Reported {
    /// The word this is on the command line.
    pub fn word(self) -> &'static str {
        match self {
            Reported::Working => "working",
            Reported::Idle => "idle",
            Reported::Waiting => "waiting",
        }
    }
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

impl Op for Hook {
    type Output = NoOutput;
    type Error = Infallible;

    fn run(&self, ctx: &Ctx) -> Result<NoOutput, Infallible> {
        let Some(worker) = env::var(WORKER_ENV).ok().filter(|w| !w.is_empty()) else {
            return Ok(NoOutput);
        };
        // A hook that failed would only be noise in the agent's session;
        // the daemon's own view of the session is the fallback. And a
        // hook never starts a daemon: with none running there is nobody
        // to tell.
        let _ = ctx.client_as_is().call(&WorkerReport {
            worker,
            activity: self.activity.into(),
        });
        Ok(NoOutput)
    }
}
