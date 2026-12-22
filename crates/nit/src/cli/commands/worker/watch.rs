//! `nit worker watch REPO BRANCH` — a worker's steps and state, a line
//! each, as they come.
//!
//! It listens before it reads, so nothing falls between the two, and
//! what it is told twice it prints once. When the daemon stops it waits
//! for the next one, and reads what it missed. It ends with the worktree.

use std::collections::BTreeSet;
use std::io::{self, ErrorKind, Write};
use std::thread;
use std::time::Duration;

use chrono::{DateTime, Local};
use clap::Args;
use nit_api::events::Change;
use nit_api::workers::{StepInfo, StepStatus, WorkerSteps, MAX_STEPS};
use nit_api::worktrees::{WorktreeInfo, WorktreeLs};
use nit_view::{Mark, Shown};
use serde_json::{json, Value};

use crate::cli::client::ClientError;
use crate::cli::commands::worktree::describe;
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;
use crate::context::{AppCtx, ContextError, Ctx};

/// How many of the steps already taken are printed first.
const BEFORE: u32 = 10;

/// How long after the daemon stops it is listened for again.
const AGAIN: Duration = Duration::from_secs(1);

#[derive(Args, Debug, Clone)]
pub struct Watch {
    pub repo: String,

    pub branch: String,
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("no worker on `{branch}` in `{repo}`: see `nit worker ls`")]
    NoWorker { repo: String, branch: String },
    #[error("could not print: {0}")]
    Print(#[from] io::Error),
}

impl Op for Watch {
    type Context = Ctx;
    type Error = WatchError;
    type Output = NoOutput;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, WatchError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<NoOutput, WatchError> {
        let mut watching = Watching {
            watch: self,
            ctx: &ctx,
            seen: Seen::default(),
            state: None,
        };
        match watching.follow() {
            // Whoever read it (`| head`) has read enough.
            Err(WatchError::Print(e)) if e.kind() == ErrorKind::BrokenPipe => Ok(NoOutput),
            ended => ended.map(|()| NoOutput),
        }
    }
}

struct Watching<'a> {
    watch: &'a Watch,
    ctx: &'a Ctx,
    seen: Seen,
    /// The state last printed.
    state: Option<String>,
}

/// Why there is nothing more to hear.
enum Ended {
    /// The daemon stopped.
    Stream,
    /// The worker was removed.
    Worker,
}

impl Watching<'_> {
    fn follow(&mut self) -> Result<(), WatchError> {
        if self.worker()?.is_none() {
            return Err(WatchError::NoWorker {
                repo: self.watch.repo.clone(),
                branch: self.watch.branch.clone(),
            });
        }
        loop {
            match self.listen() {
                Ok(Ended::Worker) => return Ok(()),
                Ok(Ended::Stream) => ui::progress("the daemon stopped: waiting for it"),
                // Still not there, or gone as it was asked.
                Err(WatchError::Client(ClientError::Transport { .. })) => {}
                Err(error) => return Err(error),
            }
            thread::sleep(AGAIN);
        }
    }

    /// Print what is heard until the stream, or the worker, ends.
    fn listen(&mut self) -> Result<Ended, WatchError> {
        for change in self.ctx.client.listen()? {
            if !self.heard(change)? {
                return Ok(Ended::Worker);
            }
        }
        Ok(Ended::Stream)
    }

    /// Print what `change` says of the worker; whether there is still one.
    fn heard(&mut self, change: Change) -> Result<bool, WatchError> {
        let of = change.worker();
        if of.is_some_and(|of| of != (self.watch.repo.as_str(), self.watch.branch.as_str())) {
            return Ok(true);
        }
        match change {
            Change::Step { step, .. } => self.step(&step)?,
            Change::Thread { .. } => {}
            // The stream's first event, too: what was done until now.
            Change::Lagged {} => {
                self.catch_up()?;
                return self.look();
            }
            Change::Worker { .. } => return self.look(),
        }
        Ok(true)
    }

    fn worker(&self) -> Result<Option<WorktreeInfo>, ClientError> {
        let listed = self.ctx.client.call(&WorktreeLs {
            repo: Some(self.watch.repo.clone()),
            ..WorktreeLs::default()
        })?;
        Ok(listed
            .worktrees
            .into_iter()
            .find(|w| w.branch == self.watch.branch && w.agent.is_some()))
    }

    /// Print the worker's state if it is not what was last printed;
    /// whether there is still a worker.
    fn look(&mut self) -> Result<bool, WatchError> {
        let worker = self.worker()?;
        let state = worker.as_ref().map_or("removed".to_string(), describe);
        if self.state.as_ref() != Some(&state) {
            let data = match &worker {
                Some(worker) => json!({ "state": worker.state, "activity": worker.activity }),
                None => json!({ "state": "removed" }),
            };
            print(&Local::now(), &state, &data)?;
            self.state = Some(state);
        }
        Ok(worker.is_some())
    }

    /// Print the steps not heard of: the last few, the first time.
    fn catch_up(&mut self) -> Result<(), WatchError> {
        let mut after = self.seen.settled();
        loop {
            let limit = after.map_or(BEFORE, |_| MAX_STEPS);
            let read = self.ctx.client.call(&WorkerSteps {
                repo: self.watch.repo.clone(),
                branch: self.watch.branch.clone(),
                after,
                brief: true,
                limit: Some(limit),
                ..WorkerSteps::default()
            })?;
            for step in &read.steps {
                self.step(step)?;
            }
            if after.is_none() || read.steps.len() < limit as usize {
                return Ok(());
            }
            after = read.steps.last().map(|step| step.seq);
        }
    }

    fn step(&mut self, step: &StepInfo) -> Result<(), WatchError> {
        if !self.seen.news(step) {
            return Ok(());
        }
        // A step ends later than it began: said when it did.
        let at = step.ended_at.as_deref().unwrap_or(&step.at);
        let at = DateTime::parse_from_rfc3339(at)
            .map_or_else(|_| Local::now(), |at| at.with_timezone(&Local));
        let line = match step.mark(true) {
            Mark::Note => step.words(),
            mark => format!("{} {}", mark.glyph(), step.words()),
        };
        print(&at, &line, &json!({ "step": step }))?;
        Ok(())
    }
}

/// One line: `line` with when, or `data` under `--json`.
fn print(at: &DateTime<Local>, line: &str, data: &Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    match ui::is_json() {
        true => writeln!(out, "{data}")?,
        false => writeln!(
            out,
            "{} {line}",
            ui::dim(&at.format("%H:%M:%S").to_string())
        )?,
    }
    out.flush()
}

/// Which steps have been printed. A tool call is printed as it starts,
/// and as it ends.
#[derive(Debug, Default)]
struct Seen {
    last: Option<i64>,
    running: BTreeSet<i64>,
}

impl Seen {
    /// Whether `step` says something not printed yet; it is then taken
    /// to be.
    fn news(&mut self, step: &StepInfo) -> bool {
        let running = step.step.status == Some(StepStatus::Running);
        let new = self.last.is_none_or(|last| step.seq > last);
        if new {
            self.last = Some(step.seq);
        }
        match running {
            true => {
                if new {
                    self.running.insert(step.seq);
                }
                new
            }
            false => self.running.remove(&step.seq) || new,
        }
    }

    /// The step up to which nothing more can be news.
    fn settled(&self) -> Option<i64> {
        match self.running.first() {
            Some(first) => Some(first - 1),
            None => self.last,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(seq: i64, status: &str) -> StepInfo {
        serde_json::from_value(json!({
            "seq": seq, "at": "2026-12-22T10:00:00Z", "kind": "tool", "tool": "Bash",
            "status": status,
        }))
        .unwrap()
    }

    #[test]
    fn a_call_is_printed_as_it_starts_and_as_it_ends_and_neither_twice() {
        let mut seen = Seen::default();
        assert!(seen.news(&step(1, "running")));
        assert!(!seen.news(&step(1, "running")), "heard, then read");
        assert!(seen.news(&step(2, "ok")));
        // What is read again starts at the call still running.
        assert_eq!(seen.settled(), Some(0));
        assert!(seen.news(&step(1, "ok")));
        assert!(!seen.news(&step(1, "ok")) && !seen.news(&step(2, "ok")));
        assert!(!seen.news(&step(1, "running")), "older news of it");
        assert_eq!(seen.settled(), Some(2));
    }
}
