//! `nit worker attach PATH [--session ID | --new]`, and
//! `nit worker attach --from-session [ID] REPO BRANCH [--base REF]`.

use std::env;
use std::fmt;
use std::path::Path;

use chrono::{DateTime, Local};
use clap::Args;
use nit_api::workers::{PrMode, ResumedSession, WorkerAttach, WorkerAttached, WorkerMoveIn};
use uuid::Uuid;

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

/// Make a worktree made outside nit a worker, where it is, resuming the
/// agent's session there: the one given, else the newest had there. Or,
/// with --from-session, move a conversation had outside a worktree (in
/// the main checkout, say) into a new one
#[derive(Args, Debug, Clone)]
pub struct Attach {
    /// The worktree: any directory in it, never the repo's main checkout.
    /// With --from-session: the repo, and the branch of the new worktree
    #[arg(value_name = "PATH | REPO BRANCH", num_args = 1..=2, required = true)]
    pub targets: Vec<String>,

    /// The agent's session to resume there (Claude Code's session id;
    /// default: the newest had there, in the config dir of the agent's
    /// harness, else your own, copied from there)
    #[arg(short, long, conflicts_with = "new")]
    pub session: Option<String>,

    /// Start a new session there instead
    #[arg(long)]
    pub new: bool,

    /// Move this Claude Code session, had outside any worktree nit has
    /// (the main checkout, or a worktree that is gone), into a new
    /// worktree on BRANCH, made as `nit spawn` makes one. Without an id,
    /// lists the sessions had in the main checkout to pick from
    #[arg(long, value_name = "ID", num_args = 0..=1, conflicts_with = "new")]
    pub from_session: Option<Option<String>>,

    /// With --from-session: what a new branch forks from (default: the
    /// repo's base)
    #[arg(short, long, requires = "from_session")]
    pub base: Option<String>,

    /// The Linear issue it is for (default: the one its branch names)
    #[arg(short, long)]
    pub issue: Option<String>,

    /// Which agent runs it (default: the repo's in the config, else the
    /// default); it must be of the harness the session was had in
    #[arg(short, long)]
    pub agent: Option<String>,

    /// The agent opens its PR as a draft, and hears it only while it is
    /// one (default: ready for review, heard while open)
    #[arg(long)]
    pub draft: bool,

    /// The first message of its task thread (default: nit's, that it is
    /// a nit worker now and should carry on). With --from-session, said
    /// after nit says where the conversation has moved from
    #[arg(long)]
    pub say: Option<String>,
}

/// What `attach` prints: the worker, the session it resumes, and how it
/// ends.
#[derive(Debug)]
pub struct Attached(pub WorkerAttached);

impl serde::Serialize for Attached {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Render for Attached {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.worker.render(f)?;
        if let Some(session) = &self.0.session {
            write!(f, "\n{}", Resumed(session))?;
        }
        write!(
            f,
            "\nit ends as any worker: when its PR merges, its session, this worktree and its \
             local branch go"
        )
    }
}

/// The session a worker resumes: which, from when, what was first said
/// in it, and where it was copied from.
struct Resumed<'a>(&'a ResumedSession);

impl fmt::Display for Resumed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let session = self.0;
        let which = if session.newest {
            "the newest had there"
        } else {
            "the one given"
        };
        write!(f, "resuming session {}, {which}", session.id)?;
        if let Some(at) = session
            .written_at
            .as_deref()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
        {
            write!(
                f,
                ", last written {}",
                at.with_timezone(&Local).format("%b %d %H:%M")
            )?;
        }
        if let Some(prompt) = &session.first_prompt {
            write!(f, "\n  first said: {}", cut(prompt, 100))?;
        }
        if let Some(from) = &session.moved_from {
            write!(f, "\n  moved from {from}")?;
        }
        if let (Some(from), Some(to)) = (&session.copied_from, &session.file) {
            write!(
                f,
                "\n  copied from {from}\n  to {to} (the original is left as it was)"
            )?;
        }
        Ok(())
    }
}

/// `text`, at most `max` characters of it.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

impl Op for Attach {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<Attached>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let pr_mode = self.draft.then_some(PrMode::Draft);
        let Some(from) = &self.from_session else {
            let [path] = self.targets.as_slice() else {
                return Err(ServerError::Usage(
                    "give the worktree's path; a repo and a branch are for --from-session"
                        .to_string(),
                ));
            };
            return Ok(Output(Attached(ctx.client.call(&WorkerAttach {
                path: absolute(path)?,
                session: self.session.clone(),
                new: self.new,
                issue: self.issue.clone(),
                agent: self.agent.clone(),
                pr_mode,
                say: self.say.clone(),
            })?)));
        };
        // `--from-session REPO BRANCH` gives the flag no id: what it took
        // is the repo.
        let mut words: Vec<&str> = from
            .iter()
            .chain(&self.targets)
            .map(String::as_str)
            .collect();
        let mut session = self.session.clone();
        if words
            .first()
            .is_some_and(|word| Uuid::parse_str(word).is_ok())
        {
            if session.is_some() {
                return Err(ServerError::Usage(
                    "give the session once: --from-session ID or --session ID".to_string(),
                ));
            }
            session = Some(words.remove(0).to_string());
        }
        let [repo, branch] = words.as_slice() else {
            return Err(ServerError::Usage(
                "give the repo and the branch of the new worktree: nit worker attach \
                 --from-session [ID] REPO BRANCH"
                    .to_string(),
            ));
        };
        Ok(Output(Attached(ctx.client.call(&WorkerMoveIn {
            repo: repo.to_string(),
            branch: branch.to_string(),
            session,
            base: self.base.clone(),
            issue: self.issue.clone(),
            agent: self.agent.clone(),
            pr_mode,
            say: self.say.clone(),
        })?)))
    }
}

/// `path`, from the current directory if it is relative: the daemon has
/// its own.
pub fn absolute(path: &str) -> Result<String, ServerError> {
    let cwd = env::current_dir()
        .map_err(|e| ServerError::Usage(format!("could not read the current directory: {e}")))?;
    Ok(cwd.join(Path::new(path)).to_string_lossy().to_string())
}
