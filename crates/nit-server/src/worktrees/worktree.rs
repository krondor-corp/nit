//! [`Worktree`] — a worktree nit tracks, and its queries.
//!
//! State is the row. It is changed as things happen (each change is a
//! method here) and never inferred by scanning a repo: a worktree made
//! by hand is not nit's until it is given to nit ([`Worktree::attach`]).

use std::path::Path;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use nit_api::events::Change;
use nit_api::linear::IssueState;
use nit_api::workers::PrMode;
use nit_api::worktrees::{Activity, Phase, WorktreeState};
use nit_core::config::{Home, STANDING};
use nit_core::names::{AgentName, Branch, IssueId, ProfileName, RepoName};

use super::doing::{Doing, Heard};
use super::issue_told::IssueTold;
use super::run::AgentRun;
use crate::database::{Database, DbText, DbUuid};
use crate::repos::Repo;
use crate::state::AppState;
use crate::steps::Transcript;

/// A worktree, with its repo's name and checkout, its worker's session
/// (the `sessions` row, if it has one) and its parent's branch joined
/// in: what every read gives. A worktree has one worker for now, so the
/// two are read as one.
const SELECT: &str = r#"
    SELECT w.id, r.name AS repo, r.path AS repo_path, r.home_of, w.branch, w.base,
           p.branch AS parent, w.path, w.issue, w.issue_state, w.issue_title,
           w.issue_description, w.issue_comments_to, w.pr_number, w.pr_url, w.pr_draft,
           w.pr_state, w.state, w.phase, w.error,
           s.agent, s.run, s.harness_session,
           COALESCE(s.session_used, 0) AS session_used,
           s.transcript, COALESCE(s.transcript_read, 0) AS transcript_read,
           COALESCE(s.picked_up, 0) AS picked_up,
           s.mux, s.mux_session AS session, s.activity,
           COALESCE(s.stops_held, 0) AS stops_held,
           COALESCE(s.pr_mode, 'ready') AS pr_mode,
           w.created_at, w.updated_at
    FROM worktrees w
    JOIN repos r ON r.id = w.repo_id
    LEFT JOIN sessions s ON s.worktree_id = w.id
    LEFT JOIN worktrees p ON p.id = s.parent_id
"#;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Worktree {
    id: DbUuid,
    repo: DbText<RepoName>,
    repo_path: String,
    /// The profile whose home it sits in; `None` for a worktree.
    home_of: Option<DbText<ProfileName>>,
    branch: DbText<Branch>,
    base: Option<String>,
    parent: Option<DbText<Branch>>,
    path: Option<String>,
    issue: Option<DbText<IssueId>>,
    issue_state: Option<DbText<IssueState>>,
    /// What its agent was last told of the issue: [`IssueTold`].
    issue_title: Option<String>,
    issue_description: Option<String>,
    issue_comments_to: Option<DateTime<Utc>>,
    pr_number: Option<i64>,
    pr_url: Option<String>,
    pr_draft: Option<bool>,
    pr_state: Option<String>,
    pr_mode: DbText<PrMode>,
    state: DbText<WorktreeState>,
    phase: Option<DbText<Phase>>,
    error: Option<String>,
    agent: Option<DbText<AgentName>>,
    /// JSON: [`AgentRun`].
    run: Option<String>,
    harness_session: Option<String>,
    session_used: bool,
    /// Where its harness keeps the session's transcript, as its hooks
    /// said, and how many bytes of it have been read.
    transcript: Option<String>,
    transcript_read: i64,
    picked_up: bool,
    mux: Option<String>,
    session: Option<String>,
    activity: Option<DbText<Activity>>,
    stops_held: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum WorktreeError {
    #[error("nit already tracks a worktree for `{branch}` in `{repo}`")]
    Taken { repo: RepoName, branch: Branch },
    #[error("`{repo}` already has a worker on `{branch}`")]
    Busy { repo: RepoName, branch: Branch },
    #[error("{issue} is already being worked in `{repo}`, on `{branch}`")]
    IssueTaken {
        issue: IssueId,
        repo: RepoName,
        branch: Branch,
    },
    #[error("nit tracks no worktree for `{branch}` in `{repo}`: see `nit wt ls`")]
    NotFound { repo: RepoName, branch: Branch },
    #[error("no worker `{0}`")]
    UnknownId(Uuid),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A worktree to make; or, where `repo` is a profile's home, a place in
/// it for one more worker, with nothing to make.
pub struct NewWorktree<'a> {
    pub repo: &'a Repo,
    /// In a home, the worker's name: there are no branches there.
    pub branch: &'a Branch,
    /// What a new branch forks from: any ref. `None` is the repo's
    /// default.
    pub base: Option<&'a str>,
    /// The Linear issue it is for.
    pub issue: Option<&'a IssueId>,
}

/// A worktree made outside nit, given to it where it is.
pub struct Attached<'a> {
    pub repo: &'a Repo,
    pub branch: &'a Branch,
    /// Where it is: its top directory.
    pub path: &'a Path,
    /// The Linear issue it is for.
    pub issue: Option<&'a IssueId>,
    /// Its worker, when it is given one; `None` for a worktree with no
    /// agent.
    pub worker: Option<AttachedWorker<'a>>,
}

/// The worker of a worktree given to nit: the agent it runs, and the
/// session in its harness it continues.
pub struct AttachedWorker<'a> {
    pub run: &'a AgentRun,
    pub session: Uuid,
    /// Whether the session is one the harness has, to resume; else it is
    /// started new under that id.
    pub used: bool,
    pub pr_mode: PrMode,
}

/// A worktree's PR, as last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr {
    pub number: u64,
    pub url: String,
    pub draft: bool,
    /// `open`, `merged` or `closed`.
    pub state: String,
}

/// An agent to start in a worktree.
pub struct NewAgent<'a> {
    /// The worktree whose agent this one reports to.
    pub parent: Option<&'a Worktree>,
    /// How it opens its PR. `None` keeps what it was started with (or
    /// `ready`, for its first start).
    pub pr_mode: Option<PrMode>,
    /// Which agent, when the spawn names one.
    pub agent: Option<&'a AgentName>,
}

impl Worktree {
    pub fn id(&self) -> Uuid {
        self.id.into()
    }

    /// Its repo's name.
    pub fn repo(&self) -> &RepoName {
        &self.repo
    }

    /// Its repo's main checkout.
    pub fn repo_path(&self) -> &Path {
        Path::new(&self.repo_path)
    }

    /// The profile whose home it sits in, as its standing worker or as
    /// one of any number beside it; `None` for a worktree.
    ///
    /// NOTE(canonical): this is what to ask before anything of git's. A
    /// home is no checkout: a worker there has no base, diff, snapshot
    /// or PR, and its directory is never nit's to remove. Whether it is
    /// the one the profile is talked to through is
    /// [`Worktree::standing_for`].
    pub fn home_of(&self) -> Option<&ProfileName> {
        self.home_of.as_deref()
    }

    /// The profile whose standing worker it is: the one worker in its
    /// home that Telegram, schedules and the profile's own prompt are
    /// for. `None` for any other in the home, and for a worktree.
    pub fn standing_for(&self) -> Option<&ProfileName> {
        self.home_of().filter(|_| self.branch.as_str() == STANDING)
    }

    /// Its branch; in a home, its name there.
    pub fn branch(&self) -> &Branch {
        &self.branch
    }

    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// The branch of the worktree whose agent this one's reports to.
    pub fn parent(&self) -> Option<&Branch> {
        self.parent.as_deref()
    }

    /// Where it is. Unset when setup failed before making one — a
    /// worktree that was already there is not nit's to remove.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref().map(Path::new)
    }

    /// The Linear issue it is for.
    pub fn issue(&self) -> Option<&IssueId> {
        self.issue.as_deref()
    }

    /// Where its issue was when nit last looked: first as the spawn read
    /// it. A closing nit has yet to act on is not here.
    pub fn issue_state(&self) -> Option<IssueState> {
        self.issue_state.as_deref().copied()
    }

    /// Its issue is now `state`. Whether that is news: of two looks that
    /// find the same change, one acts on it.
    pub async fn saw_issue(
        &mut self,
        state: IssueState,
        db: &Database,
    ) -> Result<bool, sqlx::Error> {
        let seen = sqlx::query(
            "UPDATE worktrees SET issue_state = ? WHERE id = ? AND issue_state IS NOT ?",
        )
        .bind(state.as_str())
        .bind(self.id)
        .bind(state.as_str())
        .execute(&**db)
        .await?;
        self.changed(db).await?;
        Ok(seen.rows_affected() == 1)
    }

    /// What its agent was last told of its issue; `None` when that is
    /// not known (a worker from before nit kept it).
    pub fn issue_told(&self) -> Option<IssueTold> {
        Some(IssueTold {
            title: self.issue_title.clone()?,
            description: self.issue_description.clone()?,
            comments_to: self.issue_comments_to,
        })
    }

    /// Its agent has now been told `told` of its issue.
    pub async fn told_issue(&mut self, told: &IssueTold, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE worktrees SET issue_title = ?, issue_description = ?, issue_comments_to = ? \
             WHERE id = ?",
        )
        .bind(&told.title)
        .bind(&told.description)
        .bind(told.comments_to)
        .bind(self.id)
        .execute(&**db)
        .await?;
        self.changed(db).await
    }

    /// Every worktree with a worker that is on an issue: what the issue
    /// watch looks at.
    pub async fn ls_on_issues(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE s.worktree_id IS NOT NULL AND w.issue IS NOT NULL \
             ORDER BY r.name, w.created_at"
        ))
        .fetch_all(&**db)
        .await
    }

    /// Its branch's PR, once nit has found it.
    pub fn pr(&self) -> Option<Pr> {
        Some(Pr {
            number: u64::try_from(self.pr_number?).ok()?,
            url: self.pr_url.clone()?,
            draft: self.pr_draft.unwrap_or(false),
            state: self.pr_state.clone()?,
        })
    }

    /// How its worker opens its PR, and how long the PR is heard.
    pub fn pr_mode(&self) -> PrMode {
        *self.pr_mode
    }

    /// Its PR, as just read.
    pub async fn set_pr(&mut self, pr: &Pr, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE worktrees SET pr_number = ?, pr_url = ?, pr_draft = ?, pr_state = ? \
             WHERE id = ?",
        )
        .bind(i64::try_from(pr.number).unwrap_or(i64::MAX))
        .bind(&pr.url)
        .bind(pr.draft)
        .bind(&pr.state)
        .bind(self.id)
        .execute(&**db)
        .await?;
        self.changed(db).await
    }

    /// Whether `what` about its PR is new: recorded now if it is, so it
    /// is said once (`check:<name>@<sha>`, `conflict@<sha>`).
    pub async fn first_report(&self, what: &str, db: &Database) -> Result<bool, sqlx::Error> {
        let added =
            sqlx::query("INSERT OR IGNORE INTO pr_reports (worktree_id, what) VALUES (?, ?)")
                .bind(self.id)
                .bind(what)
                .execute(&**db)
                .await?;
        Ok(added.rows_affected() == 1)
    }

    /// Every worktree with a worker whose PR is open, not found yet, or
    /// merged: what the PR watch looks at. A worker in a home has no PR. (A merged PR ends its worker;
    /// one still here is one whose ending failed, to be tried again.)
    pub async fn ls_watched(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE s.worktree_id IS NOT NULL AND w.path IS NOT NULL \
             AND r.home_of IS NULL \
             AND (w.pr_state IS NULL OR w.pr_state IN ('open', 'merged')) \
             ORDER BY r.name, w.created_at"
        ))
        .fetch_all(&**db)
        .await
    }

    pub fn state(&self) -> WorktreeState {
        *self.state
    }

    /// While starting, the step under way; once failed, the one that
    /// failed.
    pub fn phase(&self) -> Option<Phase> {
        self.phase.as_deref().copied()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The agent in it: the one its spawn named, or, once setup has
    /// reached the session, the one that was chosen for it.
    pub fn agent(&self) -> Option<&AgentName> {
        self.agent.as_deref()
    }

    /// What its agent was started with, once it has been.
    pub fn run(&self) -> Option<AgentRun> {
        self.run
            .as_deref()
            .and_then(|run| serde_json::from_str(run).ok())
    }

    /// Its agent's session in the harness, once it has been started:
    /// what resuming the worker continues.
    pub fn harness_session(&self) -> Option<Uuid> {
        self.harness_session
            .as_deref()
            .and_then(|id| Uuid::parse_str(id).ok())
    }

    /// Whether its session has been used (its agent's hooks have
    /// reported from it), so the harness has it to resume. nit's record,
    /// not the harness's files, decides.
    pub fn session_used(&self) -> bool {
        self.session_used
    }

    /// Whether pickup started its agent, by a rule, and not a person.
    /// Where its harness keeps its session's transcript, when a hook has
    /// said.
    pub fn transcript(&self) -> Option<&Path> {
        self.transcript.as_deref().map(Path::new)
    }

    /// How many bytes of its transcript have been read.
    pub fn transcript_read(&self) -> u64 {
        u64::try_from(self.transcript_read).unwrap_or(0)
    }

    /// Its session's transcript is at `path`: read from its start, if it
    /// is not the one it was.
    pub async fn set_transcript(&mut self, path: &str, db: &Database) -> Result<(), sqlx::Error> {
        if self.transcript.as_deref() == Some(path) {
            return Ok(());
        }
        sqlx::query(
            "UPDATE sessions SET transcript = ?, transcript_read = 0 WHERE worktree_id = ?",
        )
        .bind(path)
        .bind(self.id)
        .execute(&**db)
        .await?;
        self.transcript = Some(path.to_string());
        self.transcript_read = 0;
        Ok(())
    }

    /// Its transcript has been read to `read` bytes.
    pub async fn read_transcript_to(
        &mut self,
        read: u64,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        let read = i64::try_from(read).unwrap_or(i64::MAX);
        sqlx::query("UPDATE sessions SET transcript_read = ? WHERE worktree_id = ?")
            .bind(read)
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.transcript_read = read;
        Ok(())
    }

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

    /// How many times in a row its agent was kept from stopping with
    /// threads it had not answered.
    pub fn stops_held(&self) -> u32 {
        self.stops_held as u32
    }

    pub fn activity(&self) -> Option<Activity> {
        self.activity.as_deref().copied()
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub fn updated_at(&self) -> &DateTime<Utc> {
        &self.updated_at
    }

    /// Whether it has, or had, an agent: whether it is a worker.
    pub fn is_worker(&self) -> bool {
        self.agent.is_some() || self.session.is_some()
    }

    /// What its session is grouped under in the multiplexer: its repo.
    pub fn group(&self) -> String {
        format!("nit-{}", *self.repo)
    }

    /// The worktree in a few words, for logs.
    pub fn label(&self) -> String {
        format!("{} {}", *self.repo, *self.branch)
    }

    /// Record a new worktree, `starting`; in a home, which is there
    /// already, `ready` to be given its agent. A branch has one: of two
    /// requests for the same branch, the second gets
    /// [`WorktreeError::Taken`]. The table's unique constraint decides,
    /// not a check made first.
    pub async fn create(new: &NewWorktree<'_>, db: &Database) -> Result<Self, WorktreeError> {
        let id = DbUuid::new();
        let now = Utc::now();
        let (path, state, phase) = match new.repo.home_of() {
            Some(_) => (Some(new.repo.path()), WorktreeState::Ready, None),
            None => (None, WorktreeState::Starting, Some(Phase::Worktree)),
        };
        let inserted = sqlx::query(
            r#"
            INSERT INTO worktrees (id, repo_id, branch, base, path, issue, state, phase, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(id)
        .bind(DbUuid::from(new.repo.id()))
        .bind(new.branch.as_str())
        .bind(new.base)
        .bind(path.map(Path::to_string_lossy))
        .bind(new.issue.map(IssueId::to_string))
        .bind(state.as_str())
        .bind(phase.map(Phase::as_str))
        .bind(now)
        .bind(now)
        .execute(&**db)
        .await;
        match inserted {
            Ok(_) => {
                let made = Self::by_id(id, db).await?;
                made.say_changed(db);
                Ok(made)
            }
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(WorktreeError::Taken {
                repo: new.repo.name().clone(),
                branch: new.branch.clone(),
            }),
            Err(e) => Err(e.into()),
        }
    }

    /// Record a worktree made outside nit, where it is: `ready`, or with
    /// a worker, `starting` at its session (its setup phases are not
    /// nit's to run), with the agent it runs and the session it
    /// continues. Written together, or not at all. A branch nit already
    /// tracks is [`WorktreeError::Taken`].
    pub async fn attach(new: &Attached<'_>, db: &Database) -> Result<Self, WorktreeError> {
        let id = DbUuid::new();
        let now = Utc::now();
        let (state, phase) = match &new.worker {
            Some(_) => (WorktreeState::Starting, Some(Phase::Session)),
            None => (WorktreeState::Ready, None),
        };
        let mut tx = db.begin_write().await?;
        let inserted = sqlx::query(
            r#"
            INSERT INTO worktrees (id, repo_id, branch, path, issue, state, phase, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(id)
        .bind(DbUuid::from(new.repo.id()))
        .bind(new.branch.as_str())
        .bind(new.path.to_string_lossy().as_ref())
        .bind(new.issue.map(IssueId::to_string))
        .bind(state.as_str())
        .bind(phase.map(Phase::as_str))
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await;
        match inserted {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(WorktreeError::Taken {
                    repo: new.repo.name().clone(),
                    branch: new.branch.clone(),
                })
            }
            Err(e) => return Err(e.into()),
        }
        if let Some(worker) = &new.worker {
            let run = serde_json::to_string(worker.run).expect("an AgentRun is JSON");
            sqlx::query(
                "INSERT INTO sessions (worktree_id, agent, run, harness_session, session_used, \
                 pr_mode) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(&worker.run.agent)
            .bind(run)
            .bind(worker.session.to_string())
            .bind(i64::from(worker.used))
            .bind(worker.pr_mode.as_str())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        let made = Self::by_id(id, db).await?;
        made.say_changed(db);
        Ok(made)
    }

    /// Record the standing worker of the profile whose home `home` is,
    /// in the directory it sits in: `ready`, with no session until
    /// something is said to it. One already there is left as it is.
    pub async fn stand(home: &Repo, db: &Database) -> Result<Self, sqlx::Error> {
        let branch = Home::standing();
        let now = Utc::now();
        let made = sqlx::query(
            r#"
            INSERT INTO worktrees (id, repo_id, branch, path, state, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT (repo_id, branch) DO NOTHING
            "#,
        )
        .bind(DbUuid::new())
        .bind(DbUuid::from(home.id()))
        .bind(branch.as_str())
        .bind(home.path().to_string_lossy().as_ref())
        .bind(WorktreeState::Ready.as_str())
        .bind(now)
        .bind(now)
        .execute(&**db)
        .await?;
        let standing: Self =
            sqlx::query_as(&format!("{SELECT} WHERE w.repo_id = ? AND w.branch = ?"))
                .bind(DbUuid::from(home.id()))
                .bind(branch.as_str())
                .fetch_one(&**db)
                .await?;
        if made.rows_affected() == 1 {
            standing.say_changed(db);
        }
        Ok(standing)
    }

    /// Every standing worker at work now: its session being started, or
    /// its agent in the middle of a turn.
    pub async fn ls_standing_at_work(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE r.home_of IS NOT NULL AND w.branch = ? \
             AND (w.state = ? OR (w.state = ? AND s.activity = ?))"
        ))
        .bind(STANDING)
        .bind(WorktreeState::Starting.as_str())
        .bind(WorktreeState::Running.as_str())
        .bind(Activity::Working.as_str())
        .fetch_all(&**db)
        .await
    }

    async fn by_id(id: DbUuid, db: &Database) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.id = ?"))
            .bind(id)
            .fetch_one(&**db)
            .await
    }

    pub async fn find_by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.id = ?"))
            .bind(DbUuid::from(id))
            .fetch_optional(&**db)
            .await
    }

    pub async fn find_by_branch(
        repo: &RepoName,
        branch: &Branch,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE r.name = ? AND w.branch = ?"))
            .bind(repo.as_str())
            .bind(branch.as_str())
            .fetch_optional(&**db)
            .await
    }

    /// The worktree that is for this Linear issue.
    pub async fn find_by_issue(
        issue: &IssueId,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.issue = ?"))
            .bind(issue.to_string())
            .fetch_optional(&**db)
            .await
    }

    /// The worktree at `path`. A home is never one: any number of workers
    /// may be in it, and its path says which of them no more than its
    /// profile does.
    pub async fn find_by_path(path: &Path, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE w.path = ? AND r.home_of IS NULL"))
            .bind(path.to_string_lossy().as_ref())
            .fetch_optional(&**db)
            .await
    }

    /// The worktree for `branch` in `repo`, which must be one nit tracks.
    pub async fn tracked(
        repo: &RepoName,
        branch: &Branch,
        db: &Database,
    ) -> Result<Self, WorktreeError> {
        Self::find_by_branch(repo, branch, db)
            .await?
            .ok_or_else(|| WorktreeError::NotFound {
                repo: repo.clone(),
                branch: branch.clone(),
            })
    }

    /// Every worktree, by repo then oldest first.
    pub async fn ls(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} ORDER BY r.name, w.created_at, w.branch"))
            .fetch_all(&**db)
            .await
    }

    /// One repo's worktrees, oldest first.
    pub async fn ls_by_repo(repo: &RepoName, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE r.name = ? ORDER BY w.created_at, w.branch"
        ))
        .bind(repo.as_str())
        .fetch_all(&**db)
        .await
    }

    /// How many workers pickup started are starting or running now.
    pub async fn count_picked_up(db: &Database) -> Result<u32, sqlx::Error> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM worktrees w JOIN sessions s ON s.worktree_id = w.id \
             WHERE s.picked_up = 1 AND w.state IN (?, ?)",
        )
        .bind(WorktreeState::Starting.as_str())
        .bind(WorktreeState::Running.as_str())
        .fetch_one(&**db)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// It was written: read it back, and say it changed.
    async fn changed(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        *self = Self::by_id(self.id, db).await?;
        self.say_changed(db);
        Ok(())
    }

    /// Say it changed, to whoever listens on `GET /events`.
    fn say_changed(&self, db: &Database) {
        db.changes().say(Change::Worker {
            worker: self.id().to_string(),
            repo: self.repo.to_string(),
            branch: self.branch.to_string(),
        });
    }

    /// Something of its worker's changed: so has it.
    async fn touch(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET updated_at = ? WHERE id = ?")
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// Setup has reached `phase`.
    pub async fn enter(&mut self, phase: Phase, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET phase = ?, updated_at = ? WHERE id = ?")
            .bind(phase.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// The worktree at `path` is nit's to remove; `None` when it turned
    /// out not to be.
    pub async fn claim(&mut self, path: Option<&Path>, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET path = ?, updated_at = ? WHERE id = ?")
            .bind(path.map(|p| p.to_string_lossy().to_string()))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// Setup failed in the phase it was in. What was made is kept.
    pub async fn fail(&mut self, error: &str, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET state = ?, error = ?, updated_at = ? WHERE id = ?")
            .bind(WorktreeState::Failed.as_str())
            .bind(error)
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// It is being taken down: `starting`, at the worktree phase, which no
    /// request for an agent can take. A worktree already starting stays so.
    pub async fn hold_for_removal(&self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE worktrees SET state = ?, phase = ?, updated_at = ? WHERE id = ? AND state != ?",
        )
        .bind(WorktreeState::Starting.as_str())
        .bind(Phase::Worktree.as_str())
        .bind(Utc::now())
        .bind(self.id)
        .bind(WorktreeState::Starting.as_str())
        .execute(&**db)
        .await?;
        self.say_changed(db);
        Ok(())
    }

    /// Its removal was refused: it is as it was, but for its session,
    /// which has ended if it had one.
    pub async fn release_from_removal(&self, db: &Database) -> Result<(), sqlx::Error> {
        if self.state() == WorktreeState::Starting {
            return Ok(());
        }
        let was = match self.state() {
            WorktreeState::Running => WorktreeState::Exited,
            other => other,
        };
        sqlx::query("UPDATE worktrees SET state = ?, phase = ?, updated_at = ? WHERE id = ?")
            .bind(was.as_str())
            .bind(self.phase().map(Phase::as_str))
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.say_changed(db);
        Ok(())
    }

    /// It is made, and has no agent.
    pub async fn ready(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET state = ?, phase = NULL, updated_at = ? WHERE id = ?")
            .bind(WorktreeState::Ready.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// Ask for an agent in this worktree. Only one that has none running
    /// can be given one: a worktree being set up, with a session up, or
    /// whose own setup failed, is [`WorktreeError::Busy`]. Leaves it
    /// `starting`, at the phase `from`, and no longer marked as picked
    /// up: whoever asks now is who started it.
    pub async fn want_agent(
        &mut self,
        agent: &NewAgent<'_>,
        from: Phase,
        db: &Database,
    ) -> Result<(), WorktreeError> {
        // Who may take it depends on who is asking. The spawn that just
        // made it takes it as it is; any other takes one with no agent
        // running in it, and never one still being made for someone else.
        let free = match from {
            Phase::Worktree => format!(
                "state = '{}' AND phase = '{}'",
                WorktreeState::Starting.as_str(),
                Phase::Worktree.as_str()
            ),
            Phase::Session => format!(
                "state IN ('{}', '{}') OR (state = '{}' AND phase = '{}')",
                WorktreeState::Ready.as_str(),
                WorktreeState::Exited.as_str(),
                WorktreeState::Failed.as_str(),
                Phase::Session.as_str()
            ),
        };
        let now = Utc::now();
        let mut tx = db.begin_write().await?;
        let asked = sqlx::query(&format!(
            "UPDATE worktrees SET state = ?, phase = ?, error = NULL, updated_at = ? \
             WHERE id = ? AND ({free})"
        ))
        .bind(WorktreeState::Starting.as_str())
        .bind(from.as_str())
        .bind(now)
        .bind(self.id)
        .execute(&mut *tx)
        .await?;
        if asked.rows_affected() == 0 {
            return Err(WorktreeError::Busy {
                repo: self.repo().clone(),
                branch: self.branch().clone(),
            });
        }
        sqlx::query(
            "INSERT INTO sessions (worktree_id, parent_id, agent, pr_mode) \
             VALUES (?, ?, ?, COALESCE(?, 'ready')) \
             ON CONFLICT (worktree_id) DO UPDATE SET parent_id = excluded.parent_id, \
             agent = excluded.agent, activity = NULL, turn = NULL, asking = '[]', mux_session = NULL, picked_up = 0, \
             pr_mode = COALESCE(?, sessions.pr_mode)",
        )
        .bind(self.id)
        .bind(agent.parent.map(|parent| parent.id))
        .bind(agent.agent.map(AgentName::as_str))
        .bind(agent.pr_mode.map(PrMode::as_str))
        .bind(agent.pr_mode.map(PrMode::as_str))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(self.changed(db).await?)
    }

    /// Its agent is started, for the first time: with `run`, in `session`.
    pub async fn record_run(
        &mut self,
        run: &AgentRun,
        session: Uuid,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        let run_json = serde_json::to_string(run).expect("an AgentRun is JSON");
        sqlx::query(
            "UPDATE sessions SET run = ?, harness_session = ?, session_used = 0, agent = ? \
             WHERE worktree_id = ?",
        )
        .bind(run_json)
        .bind(session.to_string())
        .bind(&run.agent)
        .bind(self.id)
        .execute(&**db)
        .await?;
        self.touch(db).await
    }

    /// The Linear issue it is for, the state it was read in, and what its
    /// agent is told of it.
    pub async fn set_issue(
        &mut self,
        issue: &IssueId,
        state: IssueState,
        told: &IssueTold,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE worktrees SET issue = ?, issue_state = ?, updated_at = ? WHERE id = ?")
            .bind(issue.to_string())
            .bind(state.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.told_issue(told, db).await
    }

    /// Pickup started this one's agent: it counts against the cap.
    /// Its agent was kept from stopping once more.
    pub async fn hold_stop(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE sessions SET stops_held = stops_held + 1 WHERE worktree_id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// Its agent stopped with nothing left unanswered.
    pub async fn release_stops(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        if self.stops_held == 0 {
            return Ok(());
        }
        sqlx::query("UPDATE sessions SET stops_held = 0 WHERE worktree_id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    pub async fn mark_picked_up(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE sessions SET picked_up = 1 WHERE worktree_id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// Its agent's session is up, in `mux`.
    pub async fn started(
        &mut self,
        mux: &str,
        session: &str,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE sessions SET mux = ?, mux_session = ? WHERE worktree_id = ?")
            .bind(mux)
            .bind(session)
            .bind(self.id)
            .execute(&**db)
            .await?;
        sqlx::query("UPDATE worktrees SET state = ?, phase = NULL, updated_at = ? WHERE id = ?")
            .bind(WorktreeState::Running.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.changed(db).await
    }

    /// What a hook in its session says of what it is doing ([`Doing`]),
    /// and the session it says it from, when its harness gave the session its
    /// id: nit's own for it is replaced.
    pub async fn report(
        &mut self,
        heard: &Heard<'_>,
        session: Option<Uuid>,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        // A hook ran in its session: the session has been used, unless
        // its harness names its own sessions and has not told us this
        // one yet (we must not resume under the id nit minted).
        let used = self.session_used()
            || session.is_some()
            || !self.run().is_some_and(|run| run.provider.names_sessions());
        // Subagents report at the same time as each other: what is heard is
        // added to what is there now.
        let mut tx = db.begin_write().await?;
        let row: Option<(Option<DbText<Activity>>, String)> =
            sqlx::query_as("SELECT turn, asking FROM sessions WHERE worktree_id = ?")
                .bind(self.id)
                .fetch_optional(&mut *tx)
                .await?;
        let (turn, asking) = row.unwrap_or_default();
        let mut doing = Doing {
            turn: turn.as_deref().copied(),
            asking: serde_json::from_str(&asking).unwrap_or_default(),
        };
        doing.hear(heard);
        sqlx::query(
            "UPDATE sessions SET activity = ?, turn = ?, asking = ?, session_used = ?, \
             harness_session = COALESCE(?, harness_session) WHERE worktree_id = ?",
        )
        .bind(doing.activity().map(Activity::as_str))
        .bind(doing.turn.map(Activity::as_str))
        .bind(serde_json::to_string(&doing.asking).expect("a list of ids is JSON"))
        .bind(i64::from(used))
        .bind(session.map(|id| id.to_string()))
        .bind(self.id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.touch(db).await
    }

    /// Look at a running worker's session, and record it as exited if it
    /// is gone (its transcript is then kept): before something that needs
    /// it (a delivery, opening it). A multiplexer that can't be asked
    /// changes nothing.
    pub async fn observe(&mut self, state: &AppState) {
        let mux = state.mux.as_ref();
        if self.state() != WorktreeState::Running || self.mux() != Some(mux.name()) {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        match mux.alive(&session).await {
            Ok(true) => {}
            Ok(false) => self.exited(state).await,
            Err(e) => tracing::warn!("could not ask {} about {session}: {e}", mux.name()),
        }
    }

    /// Look at every running worker's session, with one listing of
    /// `mux`'s, and record those gone as exited: what the daemon does on
    /// a timer, so a session that ends is heard of with nobody asking.
    pub async fn observe_running(state: &AppState) -> Result<(), sqlx::Error> {
        let (mux, db) = (state.mux.as_ref(), &state.db);
        let running: Vec<Self> = sqlx::query_as(&format!(
            "{SELECT} WHERE w.state = ? AND s.mux = ? AND s.mux_session IS NOT NULL"
        ))
        .bind(WorktreeState::Running.as_str())
        .bind(mux.name())
        .fetch_all(&**db)
        .await?;
        if running.is_empty() {
            return Ok(());
        }
        let there = match mux.running().await {
            Ok(there) => there,
            Err(e) => {
                tracing::warn!("could not list {}'s sessions: {e}", mux.name());
                return Ok(());
            }
        };
        for mut worker in running {
            if !worker
                .session()
                .is_some_and(|s| there.iter().any(|t| t == s))
            {
                worker.exited(state).await;
            }
        }
        Ok(())
    }

    /// Its session is gone: it has exited, unless it moved on meanwhile,
    /// and its transcript is kept.
    async fn exited(&mut self, state: &AppState) {
        let db = &state.db;
        let marked = async {
            sqlx::query(
                "UPDATE worktrees SET state = ?, updated_at = ? WHERE id = ? AND state = ?",
            )
            .bind(WorktreeState::Exited.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .bind(WorktreeState::Running.as_str())
            .execute(&**db)
            .await?;
            sqlx::query(
                "UPDATE sessions SET activity = NULL, turn = NULL, asking = '[]' \
                 WHERE worktree_id = ?",
            )
            .bind(self.id)
            .execute(&**db)
            .await?;
            self.changed(db).await
        };
        match marked.await {
            Ok(()) => Transcript::keep(self, state).await,
            Err(e) => tracing::warn!("could not record {} as exited: {e}", self.label()),
        }
    }

    pub async fn delete(self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM worktrees WHERE id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.say_changed(db);
        Ok(())
    }
}
