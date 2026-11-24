//! Worktrees: what nit tracks. A worktree nit made, in a registered
//! repo, is a row here; an agent's session is something it may have, and
//! one that has is a worker.
//!
//! State is the row. It is changed as things happen and never inferred
//! by scanning a repo: a worktree made by hand is not nit's.

pub mod spawn;

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use nit_api::worktrees::{Activity, Phase, WorktreeState};

use crate::db::Database;
use crate::mux::Multiplexer;
use crate::repos::Repo;

const SELECT: &str = "SELECT w.id, w.repo_id, r.name AS repo, \
     r.path AS repo_path, w.branch, w.base, p.branch AS parent, w.prompt, w.agent, w.issue, w.picked_up, \
     w.path, w.mux, w.session, w.state, w.phase, w.activity, w.error, w.api_key_id, \
     w.created_at, w.updated_at \
     FROM worktrees w JOIN repos r ON r.id = w.repo_id \
     LEFT JOIN worktrees p ON p.id = w.parent_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Worktree {
    id: Uuid,
    repo_id: Uuid,
    repo: String,
    repo_path: String,
    branch: String,
    base: Option<String>,
    parent: Option<String>,
    prompt: Option<String>,
    agent: Option<String>,
    issue: Option<String>,
    picked_up: bool,
    path: Option<String>,
    mux: Option<String>,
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
pub enum WorktreeError {
    #[error("`{0}` is not a branch name")]
    InvalidBranch(String),
    #[error("nit already tracks a worktree for `{branch}` in `{repo}`")]
    Taken { repo: String, branch: String },
    #[error("`{repo}` already has a worker on `{branch}`")]
    Busy { repo: String, branch: String },
    #[error("{issue} is already being worked in `{repo}`, on `{branch}`")]
    IssueTaken {
        issue: String,
        repo: String,
        branch: String,
    },
    #[error("nit tracks no worktree for `{branch}` in `{repo}`: see `nit wt ls`")]
    NotFound { repo: String, branch: String },
    #[error("no worker `{0}`")]
    UnknownId(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A worktree to make.
pub struct NewWorktree<'a> {
    pub repo: &'a Repo,
    pub branch: &'a str,
    pub base: Option<&'a str>,
    /// The Linear issue it is for.
    pub issue: Option<&'a str>,
}

/// An agent to start in a worktree.
pub struct NewAgent<'a> {
    pub parent: Option<&'a Worktree>,
    pub prompt: Option<&'a str>,
    /// Which agent, when the spawn names one.
    pub agent: Option<&'a str>,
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

impl Worktree {
    pub fn id(&self) -> Uuid {
        self.id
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

    /// The Linear issue it is for, as `KRO-12`.
    pub fn issue(&self) -> Option<&str> {
        self.issue.as_deref()
    }

    /// Whether pickup started its agent, by a rule, and not a person.
    pub fn picked_up(&self) -> bool {
        self.picked_up
    }

    /// The multiplexer its agent's session is in.
    pub fn mux(&self) -> Option<&str> {
        self.mux.as_deref()
    }

    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    pub fn state(&self) -> WorktreeState {
        parsed(&self.state).unwrap_or(WorktreeState::Failed)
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

    /// Record a new worktree, `starting`. A branch has one: of two
    /// requests for the same branch, the second gets
    /// [`WorktreeError::Taken`].
    pub async fn create(db: &Database, new: &NewWorktree<'_>) -> Result<Self, WorktreeError> {
        let branch = new.branch;
        if branch.is_empty() || branch.starts_with('-') || branch.contains(char::is_whitespace) {
            return Err(WorktreeError::InvalidBranch(branch.to_string()));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let inserted = sqlx::query(
            "INSERT INTO worktrees (id, repo_id, branch, base, issue, state, phase, created_at, \
             updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(new.repo.id())
        .bind(branch)
        .bind(new.base)
        .bind(new.issue)
        .bind(text(WorktreeState::Starting))
        .bind(text(Phase::Worktree))
        .bind(now)
        .bind(now)
        .execute(&**db)
        .await;
        match inserted {
            Ok(_) => Ok(Self::by_id(db, id).await?),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(WorktreeError::Taken {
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

    /// The worktree at `path`, if it is one nit tracks.
    pub async fn find_by_path(db: &Database, path: &Path) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.path = ?"))
            .bind(path.to_string_lossy().as_ref())
            .fetch_optional(&**db)
            .await
    }

    /// The worktree that is for this Linear issue, if nit tracks one.
    pub async fn find_by_issue(db: &Database, issue: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.issue = ?"))
            .bind(issue)
            .fetch_optional(&**db)
            .await
    }

    /// The worker with this id, as its session knows it (`NIT_WORKER`).
    pub async fn find_by_id(db: &Database, id: &str) -> Result<Self, WorktreeError> {
        let unknown = || WorktreeError::UnknownId(id.to_string());
        let uuid = Uuid::parse_str(id).map_err(|_| unknown())?;
        sqlx::query_as(&format!("{SELECT} WHERE w.id = ?"))
            .bind(uuid)
            .fetch_optional(&**db)
            .await?
            .ok_or_else(unknown)
    }

    pub async fn find(db: &Database, repo: &str, branch: &str) -> Result<Self, WorktreeError> {
        sqlx::query_as(&format!("{SELECT} WHERE r.name = ? AND w.branch = ?"))
            .bind(repo)
            .bind(branch)
            .fetch_optional(&**db)
            .await?
            .ok_or_else(|| WorktreeError::NotFound {
                repo: repo.to_string(),
                branch: branch.to_string(),
            })
    }

    /// Every worktree, by repo then oldest first; one repo's when `repo`
    /// is given, and only those with an agent when `agents`.
    pub async fn list(
        db: &Database,
        repo: Option<&str>,
        agents: bool,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE (?1 IS NULL OR r.name = ?1) AND (NOT ?2 OR w.agent IS NOT NULL \
             OR w.session IS NOT NULL) ORDER BY r.name, w.created_at, w.branch"
        ))
        .bind(repo)
        .bind(agents)
        .fetch_all(&**db)
        .await
    }

    async fn reload(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        *self = Self::by_id(db, self.id).await?;
        Ok(())
    }

    /// Setup has moved on to `phase`.
    pub async fn enter(&mut self, db: &Database, phase: Phase) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET phase = ?, updated_at = ? WHERE id = ?")
            .bind(text(phase))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Ask for an agent in this worktree. Only one that has none running
    /// can be given one: a worktree being set up, with a session up, or
    /// whose own setup failed, is [`WorktreeError::Busy`]. Leaves it `starting`, at the phase
    /// `from`.
    pub async fn want_agent(
        &mut self,
        db: &Database,
        agent: &NewAgent<'_>,
        from: Phase,
    ) -> Result<(), WorktreeError> {
        let asked = sqlx::query(
            "UPDATE worktrees SET parent_id = ?, prompt = ?, agent = ?, state = ?, phase = ?, \
             activity = NULL, error = NULL, session = NULL, picked_up = 0, updated_at = ? \
             WHERE id = ? AND (state IN (?, ?) OR (state = ? AND phase = ?) \
             OR (state = ? AND phase = ?))",
        )
        .bind(agent.parent.map(Worktree::id))
        .bind(agent.prompt)
        .bind(agent.agent)
        .bind(text(WorktreeState::Starting))
        .bind(text(from))
        .bind(Utc::now())
        .bind(self.id)
        .bind(text(WorktreeState::Ready))
        .bind(text(WorktreeState::Exited))
        // One that was just made for this, and nothing else has touched.
        .bind(text(WorktreeState::Starting))
        .bind(text(Phase::Worktree))
        // One whose worktree is fine and whose agent never started.
        .bind(text(WorktreeState::Failed))
        .bind(text(Phase::Session))
        .execute(&**db)
        .await?;
        if asked.rows_affected() == 0 {
            return Err(WorktreeError::Busy {
                repo: self.repo.clone(),
                branch: self.branch.clone(),
            });
        }
        Ok(self.reload(db).await?)
    }

    /// The Linear issue it is for.
    pub async fn set_issue(&mut self, db: &Database, issue: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET issue = ?, updated_at = ? WHERE id = ?")
            .bind(issue)
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Pickup started this one's agent: it counts against the cap.
    pub async fn mark_picked_up(db: &Database, id: &str) -> Result<(), sqlx::Error> {
        let Ok(id) = Uuid::parse_str(id) else {
            return Ok(());
        };
        sqlx::query("UPDATE worktrees SET picked_up = 1 WHERE id = ?")
            .bind(id)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// How many workers pickup started are starting or running now.
    pub async fn picked_up_active(db: &Database) -> Result<u32, sqlx::Error> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM worktrees WHERE picked_up = 1 AND state IN (?, ?)",
        )
        .bind(text(WorktreeState::Starting))
        .bind(text(WorktreeState::Running))
        .fetch_one(&**db)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// It is made, and has no agent.
    pub async fn ready(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET state = ?, phase = NULL, updated_at = ? WHERE id = ?")
            .bind(text(WorktreeState::Ready))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// The agent that was chosen for it.
    pub async fn choose_agent(&mut self, db: &Database, agent: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET agent = ?, updated_at = ? WHERE id = ?")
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
        sqlx::query("UPDATE worktrees SET path = ?, updated_at = ? WHERE id = ?")
            .bind(path.map(|p| p.to_string_lossy().to_string()))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.reload(db).await
    }

    /// Setup failed in the phase it was in. What was made is kept.
    pub async fn fail(&mut self, db: &Database, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET state = ?, error = ?, updated_at = ? WHERE id = ?")
            .bind(text(WorktreeState::Failed))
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
        mux: &str,
        session: &str,
        api_key_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE worktrees SET state = ?, phase = NULL, mux = ?, session = ?, \
             api_key_id = ?, updated_at = ? WHERE id = ?",
        )
        .bind(text(WorktreeState::Running))
        .bind(mux)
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
        sqlx::query("UPDATE worktrees SET activity = ?, updated_at = ? WHERE id = ?")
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
        if self.state() != WorktreeState::Running || self.mux.as_deref() != Some(mux.name()) {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        match mux.alive(&session).await {
            Ok(true) => {}
            Ok(false) => {
                let marked = sqlx::query(
                    "UPDATE worktrees SET state = ?, activity = NULL, updated_at = ? \
                     WHERE id = ? AND state = ?",
                )
                .bind(text(WorktreeState::Exited))
                .bind(Utc::now())
                .bind(self.id)
                .bind(text(WorktreeState::Running))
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
        sqlx::query("DELETE FROM worktrees WHERE id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Workers still `starting` belong to a server that stopped mid-setup:
    /// nothing is setting them up any more. Run once, at startup.
    pub async fn fail_interrupted(db: &Database) -> Result<u64, sqlx::Error> {
        let done = sqlx::query(
            "UPDATE worktrees SET state = ?, error = ?, updated_at = ? WHERE state = ?",
        )
        .bind(text(WorktreeState::Failed))
        .bind("the daemon stopped while this was being set up")
        .bind(Utc::now())
        .bind(text(WorktreeState::Starting))
        .execute(&**db)
        .await?;
        Ok(done.rows_affected())
    }
}
