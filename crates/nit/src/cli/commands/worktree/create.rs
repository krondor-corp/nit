//! `nit worktree create <branch>`.

use std::fmt;
use std::thread::sleep;
use std::time::Duration;

use clap::Args;
use nit_api::worktrees::{WorktreeCreate, WorktreeInfo, WorktreeLs, WorktreeState};

use super::{Where, WorktreeError};
use crate::cli::client::Client;
use crate::cli::op::{Op, Output, Render};
use crate::cli::ui;
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Create {
    /// The branch: an existing one, one on the remote, or a new name
    pub branch: String,

    /// What a new branch forks from (default: the repo's `base` in the
    /// config, else the remote's default branch)
    #[arg(short, long)]
    pub base: Option<String>,

    #[command(flatten)]
    pub place: Where,
}

/// What `create` prints: the path, so `cd "$(nit wt create x)"` works.
#[derive(Debug)]
pub struct Made(pub WorktreeInfo);

impl serde::Serialize for Made {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Render for Made {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.path.as_deref().unwrap_or_default())
    }
}

/// Setup runs in the daemon, and can take as long as the repo's
/// `on_create` does: wait for it.
fn settled(client: &Client, made: WorktreeInfo) -> Result<WorktreeInfo, WorktreeError> {
    let mut current = made;
    let mut told = false;
    while current.state == WorktreeState::Starting {
        sleep(Duration::from_millis(150));
        if !told {
            ui::progress(&format!("setting up {}…", current.branch));
            told = true;
        }
        let listed = client.call(&WorktreeLs {
            repo: Some(current.repo.clone()),
            ..WorktreeLs::default()
        })?;
        match listed.worktrees.into_iter().find(|w| w.id == current.id) {
            Some(now) => current = now,
            None => return Err(WorktreeError::NotFound(current.branch)),
        }
    }
    Ok(current)
}

impl Op for Create {
    type Context = Ctx;
    type Error = WorktreeError;
    type Output = Output<Made>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, WorktreeError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, WorktreeError> {
        let (repo, path) = self.place.named()?;
        let client = ctx.client;
        let made = client.call(&WorktreeCreate {
            repo,
            path,
            branch: self.branch.clone(),
            base: self.base.clone(),
        })?;
        let made = settled(&client, made)?;
        if made.state == WorktreeState::Failed {
            return Err(WorktreeError::Failed {
                branch: made.branch,
                error: made.error.unwrap_or_default(),
            });
        }
        ui::success(&format!(
            "worktree for {} in {}",
            ui::highlight(&made.branch),
            made.repo
        ));
        Ok(Output(Made(made)))
    }
}
