//! `nit hook ACTIVITY` — what an agent's hooks run, to tell the server
//! what a worker is doing.
//!
//! It must never get in an agent's way: outside a worker's session it
//! does nothing, and it succeeds whatever the server says.
//!
//! What its harness gave it on its input is read as a step (a prompt, a
//! tool call, a stop) and reported with it. A tool waits for the hook
//! that reports its start, so that report gives up fast on a slow daemon:
//! the step is lost, the agent is not held up.
//!
//! When the agent is stopping and the daemon says it may not yet (it has
//! threads to answer, or new ones to take up), the hook prints the
//! harness's answer for that on stdout, and the agent carries on. Each
//! harness is answered in its own words, so a hook says whose it is.

use std::convert::Infallible;
use std::env;
use std::fmt;
use std::io;
use std::time::Duration;

use clap::{Args, ValueEnum};
use nit_api::workers::{Step, StepKind, StepStatus, WorkerPrompt, WorkerReport};
use nit_api::worktrees::Activity;
use nit_core::config::{self, Provider, WORKER_ENV};
use serde_json::Value;

use crate::cli::op::Op;
use crate::context::{AppCtx, Ctx};

/// How long a tool call's report may take before the hook gives up on
/// it: the tool waits for it.
const TOOL_REPORT: Duration = Duration::from_secs(2);
/// How long any other report may take: the harness gives up on the hook
/// itself after a few seconds.
const REPORT: Duration = Duration::from_secs(5);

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
    /// Did something that changes nothing of what it is doing: only its
    /// step is reported
    Step,
}

impl Reported {
    /// What the agent is doing, to the daemon: `None` for a step that
    /// says nothing of that.
    fn activity(self) -> Option<Activity> {
        match self {
            Reported::Started | Reported::Step => None,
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

/// What the harness gave the hook on its input: JSON, or nothing.
struct Given(Value);

impl Given {
    fn read() -> Self {
        let input = io::read_to_string(io::stdin()).unwrap_or_default();
        Self(serde_json::from_str(&input).unwrap_or(Value::Null))
    }

    /// The session the hook ran in, when its harness names its sessions.
    fn session(&self, provider: Provider) -> Option<String> {
        provider.session_of(&self.0).map(str::to_string)
    }

    /// The step it describes, in the wire's words.
    fn step(&self, provider: Provider) -> Option<Step> {
        let step = provider.step_of(&self.0)?;
        Some(Step {
            kind: match step.kind {
                config::StepKind::Prompt => StepKind::Prompt,
                config::StepKind::Tool => StepKind::Tool,
                config::StepKind::Stopped => StepKind::Stopped,
                config::StepKind::Waiting => StepKind::Waiting,
                config::StepKind::Compacted => StepKind::Compacted,
            },
            tool: step.tool,
            subject: step.subject,
            status: step.status.map(|status| match status {
                config::StepStatus::Running => StepStatus::Running,
                config::StepStatus::Ok => StepStatus::Ok,
                config::StepStatus::Failed => StepStatus::Failed,
            }),
            text: step.text,
            input: step.input,
            output: step.output,
            session: step.session,
            tool_use_id: step.tool_use_id,
        })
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
        let answer = match self.activity {
            Reported::Started => ctx
                .client
                .call(&WorkerPrompt { worker })
                .ok()
                .and_then(|told| provider.prompt_answer(&told.prompt)),
            reported => {
                let given = Given::read();
                let step = given.step(provider);
                let within = match &step {
                    Some(step) if step.kind == StepKind::Tool => TOOL_REPORT,
                    _ => REPORT,
                };
                let report = WorkerReport {
                    worker,
                    activity: reported.activity(),
                    session: given.session(provider),
                    step,
                };
                ctx.client
                    .call_within(&report, within)
                    .ok()
                    .and_then(|report| report.hold)
                    .map(|reason| provider.hold_answer(&reason))
            }
        };
        Ok(HookOutput(answer.or_else(|| provider.quiet_answer())))
    }
}
