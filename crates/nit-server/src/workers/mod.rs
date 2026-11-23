//! Workers: one line of work each — a worktree of a registered repo, and
//! an agent in a multiplexer session there.
//!
//! A worker's state is this row, changed as things happen. Setting one
//! up is in [`spawn`].
//!
//! NOTE(canonical): a worker's row changes only through the methods
//! here.

pub mod spawn;

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use nit_api::workers::{Activity, Phase, WorkerState};

use crate::db::Database;
use crate::mux::Multiplexer;
use crate::repos::Repo;

const SELECT: &str = "SELECT w.id, w.workspace_id, w.repo_id, r.name AS repo, \
     r.path AS repo_path, w.branch, w.base, p.branch AS parent, w.prompt, w.agent, \
     w.path, w.mux, w.session, w.state, w.phase, w.activity, w.error, w.api_key_id, \
     w.created_at, w.updated_at \
     FROM workers w JOIN repos r ON r.id = w.repo_id \
     LEFT JOIN workers p ON p.id = w.parent_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Worker {
    id: Uuid,
    workspace_id: Uuid,
    repo_id: Uuid,
    repo: String,
    repo_path: String,
    branch: String,
    base: Option<String>,
    parent: Option<String>,
    prompt: Option<String>,
    agent: Option<String>,
    path: Option<String>,
    mux: String,
    session: Option<String>,
    state: String,
    phase: Option<String>,
    activity: Option<String>,
    error: Option<String>,
    api_key_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("`{0}` is not a branch name")]
    InvalidBranch(String),
    #[error("`{repo}` already has a worker on `{branch}`")]
    Taken { repo: String, branch: String },
    #[error("`{repo}` has no worker on `{branch}`: see `nit worker ls {repo}`")]
    NotFound { repo: String, branch: String },
    #[error("no worker `{0}`")]
    UnknownId(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// What a spawn asks for.
pub struct NewWorker<'a> {
    pub repo: &'a Repo,
    pub branch: &'a str,
    pub base: Option<&'a str>,
    pub parent: Option<&'a Worker>,
    pub prompt: Option<&'a str>,
    pub agent: Option<&'a str>,
    pub mux: &'a str,
}

/// An enum as the text the database holds: its wire name.
fn text<T: Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    }
}

fn parsed<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_value(Value::String(text.to_string())).ok()
}

impl Worker {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn repo_id(&self) -> Uuid {
        self.repo_id
    }

    /// The repo's name.
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// The repo's main checkout.
    pub fn repo_path(&self) -> &Path {
        Path::new(&self.repo_path)
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// The branch of the worker this one reports to.
    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    pub fn prompt(&self) -> Option<&str> {
        self.prompt.as_deref()
    }

    /// The agent it runs: the one its spawn named, or, once setup has
    /// reached the session, the one that was chosen for it.
    pub fn agent(&self) -> Option<&str> {
        self.agent.as_deref()
    }

    /// The worktree this worker made or is making. Unset when setup
    /// failed before making one — a worktree that was already there is
    /// not this worker's.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref().map(Path::new)
    }

    pub fn mux(&self) -> &str {
        &self.mux
    }

    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    pub fn state(&self) -> WorkerState {
        parsed(&self.state).unwrap_or(WorkerState::Failed)
    }

    pub fn phase(&self) -> Option<Phase> {
        self.phase.as_deref().and_then(parsed)
    }

    pub fn activity(&self) -> Option<Activity> {
        self.activity.as_deref().and_then(parsed)
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn api_key_id(&self) -> Option<Uuid> {
        self.api_key_id
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub fn updated_at(&self) -> &DateTime<Utc> {
        &self.updated_at
    }

    /// What its session is grouped under in the multiplexer: its repo.
    pub fn group(&self) -> String {
        format!("nit-{}", self.repo)
    }

    /// The worker in a few words, for logs.
    pub fn label(&self) -> String {
        format!("{} {}", self.repo, self.branch)
    }

    /// Record a new worker, `starting`. A branch has one worker: of two
    /// spawns of the same branch, the second gets [`WorkerError::Taken`].
    pub async fn create(db: &Database, new: &NewWorker<'_>) -> Result<Self, WorkerError> {
        let branch = new.branch;
        if branch.is_empty() || branch.starts_with('-') || branch.contains(char::is_whitespace) {
            return Err(WorkerError::InvalidBranch(branch.to_string()));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let inserted = sqlx::query(
            "INSERT INTO workers (id, workspace_id, repo_id, branch, base, parent_id, prompt, \
             agent, mux, state, phase, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(new.repo.workspace_id())
        .bind(new.repo.id())
        .bind(branch)
        .bind(new.base)
        .bind(new.parent.map(Worker::id))
        .bind(new.prompt)
        .bind(new.agent)
        .bind(new.mux)
        .bind(text(WorkerState::Starting))
        .bind(text(Phase::Worktree))
        .bind(now)
        .bind(now)
        .execute(&**db)
        .await;
        match inserted {
            Ok(_) => Ok(Self::by_id(db, id).await?),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(WorkerError::Taken {
                repo: new.repo.name().to_string(),
                branch: branch.to_string(),
            }),
            Err(e) => Err(e.into()),
        }
    }

    async fn by_id(db: &Database, id: Uuid) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.id = ?"))
            .bind(id)
            .fetch_one(&**db)
            .await
    }

    /// The worker with this id, as its session knows it (`NIT_WORKER`).
    pub async fn find_by_id(
        db: &Database,
        workspace_id: Uuid,
        id: &str,
    ) -> Result<Self, WorkerError> {
        let unknown = || WorkerError::UnknownId(id.to_string());
        let uuid = Uuid::parse_str(id).map_err(|_| unknown())?;
        sqlx::query_as(&format!("{SELECT} WHERE w.id = ? AND w.workspace_id = ?"))
            .bind(uuid)
            .bind(workspace_id)
            .fetch_optional(&**db)
            .await?
            .ok_or_else(unknown)
    }

    pub async fn find(
        db: &Database,
        workspace_id: Uuid,
        repo: &str,
        branch: &str,
    ) -> Result<Self, WorkerError> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE w.workspace_id = ? AND r.name = ? AND w.branch = ?"
        ))
        .bind(workspace_id)
        .bind(repo)
        .bind(branch)
        .fetch_optional(&**db)
        .await?
        .ok_or_else(|| WorkerError::NotFound {
            repo: repo.to_string(),
            branch: branch.to_string(),
        })
    }

    /// The workspace's workers, by repo then oldest first; one repo's
    /// when `repo` is given.
    pub async fn list(
        db: &Database,
        workspace_id: Uuid,
        repo: Option<&str>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE w.workspace_id = ?1 AND (?2 IS NULL OR r.name = ?2) \
             ORDER BY r.name, w.created_at, w.branch"
        ))
        .bind(workspace_id)
        .bind(repo)
        .fetch_all(&**db)
        .await
    }

    async fn reload(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        *self = Self::by_id(db, self.id).await?;
        Ok(())
    }

    /// Setup has moved on to `phase`.
    pub async fn enter(&mut self, db: &Database, phase: Phase) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET phase = ?, updated_at = ? WHERE id = ?")
            .bind(text(phase))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// The agent that was chosen for it.
    pub async fn choose_agent(&mut self, db: &Database, agent: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET agent = ?, updated_at = ? WHERE id = ?")
            .bind(agent)
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// The worktree at `path` is this worker's to remove; `None` when it
    /// turned out not to be.
    pub async fn claim_worktree(
        &mut self,
        db: &Database,
        path: Option<&Path>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET path = ?, updated_at = ? WHERE id = ?")
            .bind(path.map(|p| p.to_string_lossy().to_string()))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Setup failed in the phase it was in. What was made is kept.
    pub async fn fail(&mut self, db: &Database, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET state = ?, error = ?, updated_at = ? WHERE id = ?")
            .bind(text(WorkerState::Failed))
            .bind(error)
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Its session is up.
    pub async fn started(
        &mut self,
        db: &Database,
        session: &str,
        api_key_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE workers SET state = ?, phase = NULL, session = ?, api_key_id = ?, \
             updated_at = ? WHERE id = ?",
        )
        .bind(text(WorkerState::Running))
        .bind(session)
        .bind(api_key_id)
        .bind(Utc::now())
        .bind(self.id)
        .execute(&**db)
        .await?;
        self.reload(db).await
    }

    /// What the agent's hook says it is doing.
    pub async fn report(&mut self, db: &Database, activity: Activity) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET activity = ?, updated_at = ? WHERE id = ?")
            .bind(text(activity))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Look at a running worker's session, and record it as exited if it
    /// is gone. Asked when the worker is read, not on a timer: nothing
    /// here can go stale. A multiplexer that can't be asked changes
    /// nothing.
    pub async fn observe(&mut self, db: &Database, mux: &dyn Multiplexer) {
        if self.state() != WorkerState::Running || self.mux != mux.name() {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        match mux.alive(&session).await {
            Ok(true) => {}
            Ok(false) => {
                let marked = sqlx::query(
                    "UPDATE workers SET state = ?, activity = NULL, updated_at = ? \
                     WHERE id = ? AND state = ?",
                )
                .bind(text(WorkerState::Exited))
                .bind(Utc::now())
                .bind(self.id)
                .bind(text(WorkerState::Running))
                .execute(&**db)
                .await;
                if let Err(e) = marked.and(self.reload(db).await) {
                    tracing::warn!("could not record {} as exited: {e}", self.label());
                }
            }
            Err(e) => tracing::warn!("could not ask {} about {session}: {e}", mux.name()),
        }
    }

    pub async fn delete(self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM workers WHERE id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Workers still `starting` belong to a server that stopped mid-setup:
    /// nothing is setting them up any more. Run once, at startup.
    pub async fn fail_interrupted(db: &Database) -> Result<u64, sqlx::Error> {
        let done =
            sqlx::query("UPDATE workers SET state = ?, error = ?, updated_at = ? WHERE state = ?")
                .bind(text(WorkerState::Failed))
                .bind("the server stopped while this worker was being set up")
                .bind(Utc::now())
                .bind(text(WorkerState::Starting))
                .execute(&**db)
                .await?;
        Ok(done.rows_affected())
    }
}
