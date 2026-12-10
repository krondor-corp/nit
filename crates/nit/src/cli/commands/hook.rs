//! `nit hook ACTIVITY` — what an agent's hooks run, to tell the server
//! what a worker is doing.
//!
//! It must never get in an agent's way: outside a worker's session it
//! does nothing, and it succeeds whatever the server says.
//!
//! When the agent is stopping and the daemon says it may not yet (it has
//! threads to answer, or new ones to take up), the hook prints the
//! harness's answer for that on stdout, and the agent carries on. Each
//! harness is answered in its own words, so a hook says whose it is.

use std::convert::Infallible;
use std::env;
use std::fmt;
use std::io;

use clap::{Args, ValueEnum};
use nit_api::workers::{WorkerPrompt, WorkerReport};
use nit_api::worktrees::Activity;
use nit_core::config::{Provider, WORKER_ENV};
use serde_json::Value;

use crate::cli::op::Op;
use crate::context::{AppCtx, Ctx};

/// Report what an agent is doing (run by its hooks, not by hand)
#[derive(Args, Debug, Clone)]
pub struct Hook {
    /// What the agent is doing
    #[arg(value_enum)]
    pub activity: Reported,
    /// The harness whose hook this is
    #[arg(long, default_value_t = Provider::ClaudeCode)]
    pub provider: Provider,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Reported {
    /// Started its session: answered with the system prompt, for a
    /// harness told it by its hook
    Started,
    /// In a turn
    Working,
    /// Finished its turn
    Idle,
    /// Stopped on a question only a person can answer
    Waiting,
}

impl Reported {
    /// What the agent is doing, to the daemon; `None` for a session
    /// starting, which is not yet doing anything.
    fn activity(self) -> Option<Activity> {
        match self {
            Reported::Started => None,
            Reported::Working => Some(Activity::Working),
            Reported::Idle => Some(Activity::Idle),
            Reported::Waiting => Some(Activity::Waiting),
        }
    }
}

/// What the hook says to the harness, in the harness's words: nothing,
/// the system prompt, or that the agent is to carry on, and why.
#[derive(Debug)]
pub struct HookOutput(Option<Value>);

impl fmt::Display for HookOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(answer) => write!(f, "{answer}"),
            None => Ok(()),
        }
    }
}

impl Hook {
    /// The session the hook ran in, when its harness names its sessions:
    /// read from what the harness gave the hook on its input.
    fn session(&self) -> Option<String> {
        if !self.provider.names_sessions() {
            return None;
        }
        let input = io::read_to_string(io::stdin()).ok()?;
        let input: Value = serde_json::from_str(&input).ok()?;
        self.provider.session_of(&input).map(str::to_string)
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
        let provider = self.provider;
        let Some(worker) = env::var(WORKER_ENV).ok().filter(|w| !w.is_empty()) else {
            return Ok(HookOutput(provider.quiet_answer()));
        };
        // A hook that failed would only be noise in the agent's session;
        // the daemon's own view of the session is the fallback.
        let answer = match self.activity.activity() {
            None => ctx
                .client
                .call(&WorkerPrompt { worker })
                .ok()
                .and_then(|told| provider.prompt_answer(&told.prompt)),
            Some(activity) => ctx
                .client
                .call(&WorkerReport {
                    worker,
                    activity,
                    session: self.session(),
                })
                .ok()
                .and_then(|report| report.hold)
                .map(|reason| provider.hold_answer(&reason)),
        };
        Ok(HookOutput(answer.or_else(|| provider.quiet_answer())))
    }
}
