//! [`Thread`] — feedback for a worker, and its queries.
//!
//! A thread is on the worker (no anchor), a file, or lines of a file as
//! they were in a snapshot, quoted. It is with nit (`pending`), with the
//! agent (`delivered`), with you (`answered`), or done. Each change of
//! state is a method here; the agent's and yours are separate, so it is
//! always known who did what.

use chrono::{DateTime, Utc};
use sqlx::{Sqlite, Transaction};
use uuid::Uuid;

use nit_api::events::Change;
use nit_api::reviews::ReviewState;
use nit_api::threads::{Author, Outcome, Source, ThreadState};
use nit_core::names::{Branch, CommitId, RepoName};

use super::history::{Actor, Event};
use super::message::{Message, Said};
use super::review::Review;
use crate::database::{Database, DbText, DbUuid};
use crate::outbox::{Kind, Outbox};
use crate::worktrees::Worktree;

const COLUMNS: &str = "id, worktree_id, repo, branch, review_id, path, line_start, line_end, \
                       snapshot, quote, state, addressed_by, unread, task, agent_read_at, created_at, \
                       updated_at, source, external_id";

/// States the agent can still act in. The rest are closed: only you
/// reopen them, by following up.
const OPEN: [ThreadState; 3] = [
    ThreadState::Pending,
    ThreadState::Delivered,
    ThreadState::Answered,
];

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Thread {
    id: DbUuid,
    worktree_id: Option<DbUuid>,
    repo: DbText<RepoName>,
    branch: DbText<Branch>,
    review_id: Option<DbUuid>,
    path: Option<String>,
    line_start: Option<i64>,
    line_end: Option<i64>,
    snapshot: Option<DbText<CommitId>>,
    quote: Option<String>,
    state: DbText<ThreadState>,
    addressed_by: Option<DbText<CommitId>>,
    unread: bool,
    task: bool,
    source: DbText<Source>,
    external_id: Option<String>,
    agent_read_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum ThreadError {
    #[error("no thread `{0}`")]
    NotFound(Uuid),
    #[error("thread `{id}` is {state}: it is reopened by following it up")]
    Closed { id: Uuid, state: ThreadState },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// What a thread is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// The worker, not its code.
    Worker,
    File {
        path: String,
    },
    Lines {
        path: String,
        start: u32,
        end: u32,
        snapshot: CommitId,
        /// The lines as they were in the snapshot.
        quote: String,
    },
}

/// A thread to start.
pub struct NewThread<'a> {
    pub worktree: &'a Worktree,
    /// The review it is written in, if one is open.
    pub review: Option<&'a Review>,
    pub anchor: Anchor,
    /// Who started it, and what they said.
    pub author: Author,
    pub body: &'a str,
    /// The worktree as they saw it: its first message's snapshot.
    pub snapshot: Option<&'a CommitId>,
    /// Whether it is the worker's task, opened at spawn.
    pub task: bool,
    /// Where it was started, and its id there: a GitHub review thread's,
    /// whose first comment is `author_name`'s, with `message_id`.
    pub source: Source,
    pub external_id: Option<&'a str>,
    pub author_name: Option<&'a str>,
    pub message_id: Option<&'a str>,
}

impl<'a> NewThread<'a> {
    /// A thread started in nit, on `anchor`, by `author`.
    pub fn in_nit(worktree: &'a Worktree, anchor: Anchor, author: Author, body: &'a str) -> Self {
        Self {
            worktree,
            review: None,
            anchor,
            author,
            body,
            snapshot: None,
            task: false,
            source: Source::Nit,
            external_id: None,
            author_name: None,
            message_id: None,
        }
    }
}

impl Thread {
    pub fn id(&self) -> Uuid {
        self.id.into()
    }

    pub fn worktree(&self) -> Option<Uuid> {
        self.worktree_id.map(Into::into)
    }

    pub fn repo(&self) -> &RepoName {
        &self.repo
    }

    pub fn branch(&self) -> &Branch {
        &self.branch
    }

    pub fn review(&self) -> Option<Uuid> {
        self.review_id.map(Into::into)
    }

    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The lines it is on, first and last.
    pub fn lines(&self) -> Option<(u32, u32)> {
        match (self.line_start, self.line_end) {
            (Some(start), Some(end)) => Some((start as u32, end as u32)),
            _ => None,
        }
    }

    pub fn snapshot(&self) -> Option<&CommitId> {
        self.snapshot.as_deref()
    }

    pub fn quote(&self) -> Option<&str> {
        self.quote.as_deref()
    }

    pub fn state(&self) -> ThreadState {
        *self.state
    }

    pub fn addressed_by(&self) -> Option<&CommitId> {
        self.addressed_by.as_deref()
    }

    pub fn unread(&self) -> bool {
        self.unread
    }

    /// Whether it is its worker's task.
    pub fn task(&self) -> bool {
        self.task
    }

    /// Where it was started.
    pub fn source(&self) -> Source {
        *self.source
    }

    /// Its id where it was started: a GitHub review thread's.
    pub fn external_id(&self) -> Option<&str> {
        self.external_id.as_deref()
    }

    /// The thread started elsewhere as `external_id`, if it is here.
    pub async fn by_external(
        source: Source,
        external_id: &str,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE source = ? AND external_id = ?"
        ))
        .bind(source.as_str())
        .bind(external_id)
        .fetch_optional(&**db)
        .await
    }

    /// The next message in the conversation a profile's standing worker
    /// `standing` has with its person on Telegram: one thread, by the
    /// worker's id, so a worker removed and made again starts a new
    /// one. What the agent says in it is sent there.
    pub async fn in_conversation(
        standing: &Worktree,
        said: &Said<'_>,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        let known = standing.id().to_string();
        match Self::by_external(Source::Telegram, &known, db).await? {
            Some(mut thread) => {
                thread.follow_up(said, db).await?;
                Ok(thread)
            }
            None => {
                let new = NewThread {
                    source: Source::Telegram,
                    external_id: Some(&known),
                    ..NewThread::in_nit(standing, Anchor::Worker, said.author, said.body)
                };
                Self::create(&new, db).await
            }
        }
    }

    /// When the agent read it, since it was last given it.
    pub fn agent_read_at(&self) -> Option<DateTime<Utc>> {
        self.agent_read_at
    }

    /// The agent read it, from its own worker's session.
    pub async fn read_by_agent(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE threads SET agent_read_at = ? WHERE id = ?")
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        *self = Self::changed(self.id, db).await?;
        Ok(())
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    /// Everything said in it, in order.
    pub async fn messages(&self, db: &Database) -> Result<Vec<Message>, sqlx::Error> {
        Message::ls_by_thread(self.id(), db).await
    }

    /// Start a thread: its first message is what it says.
    pub async fn create(new: &NewThread<'_>, db: &Database) -> Result<Self, sqlx::Error> {
        let id = DbUuid::new();
        let now = Utc::now();
        let (path, start, end, snapshot, quote) = match &new.anchor {
            Anchor::Worker => (None, None, None, None, None),
            Anchor::File { path } => (Some(path.as_str()), None, None, None, None),
            Anchor::Lines {
                path,
                start,
                end,
                snapshot,
                quote,
            } => (
                Some(path.as_str()),
                Some(i64::from(*start)),
                Some(i64::from(*end)),
                Some(snapshot.as_str()),
                Some(quote.as_str()),
            ),
        };
        let mut tx = db.begin_write().await?;
        sqlx::query(&format!(
            "INSERT INTO threads ({COLUMNS}) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 0, ?, NULL, ?, ?, ?, ?)"
        ))
        .bind(id)
        .bind(DbUuid::from(new.worktree.id()))
        .bind(new.worktree.repo().as_str())
        .bind(new.worktree.branch().as_str())
        .bind(new.review.map(|review| DbUuid::from(review.id())))
        .bind(path)
        .bind(start)
        .bind(end)
        .bind(snapshot)
        .bind(quote)
        .bind(ThreadState::Pending.as_str())
        .bind(new.task)
        .bind(now)
        .bind(now)
        .bind(new.source.as_str())
        .bind(new.external_id)
        .execute(&mut *tx)
        .await?;
        let said = Said {
            snapshot: new.snapshot,
            author_name: new.author_name,
            external_id: new.message_id,
            ..Said::just(new.author, new.body)
        };
        let message = Message::create(id.into(), &said, &mut *tx).await?;
        let by = Actor {
            kind: new.author,
            name: new.author_name,
        };
        Event::record(
            id.into(),
            None,
            ThreadState::Pending,
            by,
            Some(message),
            &mut *tx,
        )
        .await?;
        tx.commit().await?;
        Self::changed(id, db).await
    }

    /// The thread `id` was written: read it back, and say it changed,
    /// to whoever listens on `GET /events`.
    async fn changed(id: DbUuid, db: &Database) -> Result<Self, sqlx::Error> {
        let thread: Self = sqlx::query_as(&format!("SELECT {COLUMNS} FROM threads WHERE id = ?"))
            .bind(id)
            .fetch_one(&**db)
            .await?;
        db.changes().say(Change::Thread {
            thread: thread.id().to_string(),
            worker: thread.worktree().map(|id| id.to_string()),
            repo: thread.repo.to_string(),
            branch: thread.branch.to_string(),
        });
        Ok(thread)
    }

    pub async fn find_by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM threads WHERE id = ?"))
            .bind(DbUuid::from(id))
            .fetch_optional(&**db)
            .await
    }

    /// The thread `id`, which must be there.
    pub async fn named(id: Uuid, db: &Database) -> Result<Self, ThreadError> {
        Self::find_by_id(id, db)
            .await?
            .ok_or(ThreadError::NotFound(id))
    }

    /// Every thread, newest first.
    pub async fn ls(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads ORDER BY created_at DESC, rowid DESC"
        ))
        .fetch_all(&**db)
        .await
    }

    /// A repo's threads, newest first: what the TUI, on one repo, reads.
    pub async fn ls_by_repo(repo: &RepoName, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE repo = ? ORDER BY created_at DESC, rowid DESC"
        ))
        .bind(repo.as_str())
        .fetch_all(&**db)
        .await
    }

    /// A worker's threads, newest first, whether or not its worktree is
    /// still tracked.
    pub async fn ls_by_worker(
        repo: &RepoName,
        branch: &Branch,
        db: &Database,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE repo = ? AND branch = ? \
             ORDER BY created_at DESC, rowid DESC"
        ))
        .bind(repo.as_str())
        .bind(branch.as_str())
        .fetch_all(&**db)
        .await
    }

    /// The threads of the worker `worktree`, newest first: what its own
    /// agent may list.
    pub async fn ls_by_worktree(worktree: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE worktree_id = ? \
             ORDER BY created_at DESC, rowid DESC"
        ))
        .bind(DbUuid::from(worktree))
        .fetch_all(&**db)
        .await
    }

    /// Threads with something in them you have not seen, newest first.
    pub async fn ls_unread(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE unread = 1 ORDER BY updated_at DESC, rowid DESC"
        ))
        .fetch_all(&**db)
        .await
    }

    /// A worker's task thread, if it has one.
    pub async fn task_of(worktree: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE worktree_id = ? AND task = 1"
        ))
        .bind(DbUuid::from(worktree))
        .fetch_optional(&**db)
        .await
    }

    /// Something for `worker`'s agent from outside nit (a failing check, a
    /// comment on its issue), said in its task thread, reopening it if it
    /// was closed. A worker started with nothing to do has no task: it is
    /// told in a thread on the worker.
    pub async fn say_in_task(
        worker: &Worktree,
        said: &Said<'_>,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        match Self::task_of(worker.id(), db).await? {
            Some(mut task) => task.follow_up(said, db).await,
            None => {
                let new = NewThread {
                    author_name: said.author_name,
                    message_id: said.external_id,
                    ..NewThread::in_nit(worker, Anchor::Worker, said.author, said.body)
                };
                Self::create(&new, db).await?;
                Ok(())
            }
        }
    }

    /// It was given to the agent as its session started, with its prompt:
    /// nothing is left to deliver, and it waits on the agent's answer.
    pub async fn given_at_start(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        let unread = self.unread;
        self.transition(ThreadState::Delivered, unread, Actor::NIT, None, db)
            .await?;
        Ok(())
    }

    /// The threads a worker's agent was given and has not answered.
    pub async fn ls_unanswered(worktree: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE worktree_id = ? AND state = ? \
             ORDER BY created_at, rowid"
        ))
        .bind(DbUuid::from(worktree))
        .bind(ThreadState::Delivered.as_str())
        .fetch_all(&**db)
        .await
    }

    /// The threads waiting to be delivered to a worker, oldest first.
    pub async fn ls_deliverable(worktree: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM threads WHERE id IN (SELECT t.id FROM threads t {DELIVERABLE}) \
             ORDER BY created_at, rowid"
        ))
        .bind(DbUuid::from(worktree))
        .bind(ThreadState::Pending.as_str())
        .bind(ReviewState::Open.as_str())
        .fetch_all(&**db)
        .await
    }

    /// `threads` reached the agent: they are its now. A thread is taken
    /// once, however many deliveries race for it, so what comes back is
    /// those this delivery took (the ones still waiting).
    ///
    /// NOTE(canonical): a thread is marked delivered only once it has
    /// been given. A delivery that may fail (typing into a session,
    /// starting one) does what it does first and takes the threads
    /// after, so one that fails leaves them waiting with nothing in
    /// their history.
    pub async fn given(threads: &[Self], db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        let mut tx = db.begin_write().await?;
        let now = Utc::now();
        let mut taken = Vec::new();
        for thread in threads {
            let took = sqlx::query(
                "UPDATE threads SET state = ?, agent_read_at = NULL, updated_at = ? \
                 WHERE id = ? AND state = ?",
            )
            .bind(ThreadState::Delivered.as_str())
            .bind(now)
            .bind(thread.id)
            .bind(ThreadState::Pending.as_str())
            .execute(&mut *tx)
            .await?;
            if took.rows_affected() == 0 {
                continue;
            }
            let (from, to) = (Some(ThreadState::Pending), ThreadState::Delivered);
            Event::record(thread.id.into(), from, to, Actor::NIT, None, &mut *tx).await?;
            taken.push(thread.id);
        }
        tx.commit().await?;
        let mut threads = Vec::new();
        for id in taken {
            threads.push(Self::changed(id, db).await?);
        }
        Ok(threads)
    }

    /// The agent says something (an answer, a question back, perhaps
    /// quoting code): the thread waits on you.
    pub async fn answer(&mut self, said: &Said<'_>, db: &Database) -> Result<(), ThreadError> {
        self.agent_says(ThreadState::Answered, said, db).await
    }

    /// The agent says it is done, how, and which commit did it.
    pub async fn resolve(
        &mut self,
        how: &str,
        commit: Option<&CommitId>,
        snapshot: Option<&CommitId>,
        db: &Database,
    ) -> Result<(), ThreadError> {
        let said = Said {
            snapshot,
            ..Said::just(Author::Agent, how)
        };
        self.agent_says(ThreadState::Resolved, &said, db).await?;
        if let Some(commit) = commit {
            sqlx::query("UPDATE threads SET addressed_by = ? WHERE id = ?")
                .bind(commit.as_str())
                .bind(self.id)
                .execute(&**db)
                .await?;
            *self = Self::changed(self.id, db).await?;
        }
        Ok(())
    }

    /// The agent will not act on it, and says why.
    pub async fn ignore(
        &mut self,
        why: &str,
        snapshot: Option<&CommitId>,
        db: &Database,
    ) -> Result<(), ThreadError> {
        let said = Said {
            snapshot,
            ..Said::just(Author::Agent, why)
        };
        self.agent_says(ThreadState::Ignored, &said, db).await
    }

    /// nit hands it back to you for an agent that would not answer it,
    /// saying so: it waits on you, as an answer does. In a thread from
    /// Telegram its person is waiting there, so the note is to be sent
    /// there too, in the same transaction.
    pub async fn hand_back(&mut self, note: &str, db: &Database) -> Result<(), ThreadError> {
        let mut tx = db.begin_write().await?;
        self.state = sqlx::query_scalar("SELECT state FROM threads WHERE id = ?")
            .bind(self.id)
            .fetch_one(&mut *tx)
            .await?;
        self.open_or_refused()?;
        let from = self.state();
        let said = Said::just(Author::Nit, note);
        let message = Message::create(self.id(), &said, &mut *tx).await?;
        if self.source() == Source::Telegram {
            Outbox::add(self.id(), Some(message), Kind::Tell, &mut *tx).await?;
        }
        Self::set_in(self.id, ThreadState::Answered, true, &mut tx).await?;
        let to = ThreadState::Answered;
        Event::record(
            self.id(),
            Some(from),
            to,
            Actor::NIT,
            Some(message),
            &mut *tx,
        )
        .await?;
        tx.commit().await?;
        *self = Self::changed(self.id, db).await?;
        Ok(())
    }

    /// nit says something in it that changes nothing about where it is
    /// (a reply that could not be posted): for you to see.
    pub async fn note(&mut self, note: &str, db: &Database) -> Result<(), sqlx::Error> {
        Message::create(self.id(), &Said::just(Author::Nit, note), &**db).await?;
        sqlx::query("UPDATE threads SET unread = 1, updated_at = ? WHERE id = ?")
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        *self = Self::changed(self.id, db).await?;
        Ok(())
    }

    /// You say more: it goes back to the agent, reopened if it was closed.
    pub async fn follow_up(&mut self, said: &Said<'_>, db: &Database) -> Result<(), sqlx::Error> {
        let by = Actor {
            kind: said.author,
            name: said.author_name,
        };
        self.transition(ThreadState::Pending, false, by, Some(said), db)
            .await?;
        Ok(())
    }

    /// You close it, saying why if you want it said.
    pub async fn close(
        &mut self,
        outcome: Outcome,
        reason: Option<&str>,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        let state = match outcome {
            Outcome::Resolved => ThreadState::Resolved,
            Outcome::Ignored => ThreadState::Ignored,
        };
        let said = reason.map(|reason| Said::just(Author::You, reason));
        let you = Actor::just(Author::You);
        self.transition(state, false, you, said.as_ref(), db)
            .await?;
        Ok(())
    }

    /// You have seen what is in it.
    pub async fn mark_read(&mut self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE threads SET unread = 0 WHERE id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        *self = Self::changed(self.id, db).await?;
        Ok(())
    }

    /// The agent says something, leaving the thread in `state`. For a
    /// thread from GitHub, what is to be posted there (the reply, and
    /// resolving it) goes in the outbox in the same transaction; for one
    /// from Telegram, the message to send there.
    async fn agent_says(
        &mut self,
        state: ThreadState,
        said: &Said<'_>,
        db: &Database,
    ) -> Result<(), ThreadError> {
        let mut tx = db.begin_write().await?;
        // Checked in the transaction, not on what was read before it: an
        // answer racing a close must not land on a closed thread.
        self.state = sqlx::query_scalar("SELECT state FROM threads WHERE id = ?")
            .bind(self.id)
            .fetch_one(&mut *tx)
            .await?;
        self.open_or_refused()?;
        let message = Message::create(self.id(), said, &mut *tx).await?;
        match self.source() {
            Source::Github => {
                Outbox::add(self.id(), Some(message), Kind::Reply, &mut *tx).await?;
                if state == ThreadState::Resolved {
                    Outbox::add(self.id(), None, Kind::Resolve, &mut *tx).await?;
                }
            }
            Source::Telegram => {
                Outbox::add(self.id(), Some(message), Kind::Tell, &mut *tx).await?;
            }
            Source::Nit => {}
        }
        let from = self.state();
        Self::set_in(self.id, state, true, &mut tx).await?;
        Event::record(
            self.id(),
            Some(from),
            state,
            Actor::just(Author::Agent),
            Some(message),
            &mut *tx,
        )
        .await?;
        tx.commit().await?;
        *self = Self::changed(self.id, db).await?;
        Ok(())
    }

    fn open_or_refused(&self) -> Result<(), ThreadError> {
        if OPEN.contains(&self.state()) {
            Ok(())
        } else {
            Err(ThreadError::Closed {
                id: self.id(),
                state: self.state(),
            })
        }
    }

    /// Move it to `state`, `by` someone, with what they `said` if they
    /// said something: the message, the state and the event recording
    /// the change in one transaction. The message's id, if one was said.
    ///
    /// NOTE(canonical): every change of a thread's state is this, or a
    /// transaction that records an [`Event`] beside it.
    async fn transition(
        &mut self,
        state: ThreadState,
        unread: bool,
        by: Actor<'_>,
        said: Option<&Said<'_>>,
        db: &Database,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        let mut tx = db.begin_write().await?;
        let from: DbText<ThreadState> =
            sqlx::query_scalar("SELECT state FROM threads WHERE id = ?")
                .bind(self.id)
                .fetch_one(&mut *tx)
                .await?;
        let message = match said {
            Some(said) => Some(Message::create(self.id(), said, &mut *tx).await?),
            None => None,
        };
        Self::set_in(self.id, state, unread, &mut tx).await?;
        Event::record(self.id(), Some(*from), state, by, message, &mut *tx).await?;
        tx.commit().await?;
        *self = Self::changed(self.id, db).await?;
        Ok(message)
    }

    /// Set its state in `tx`. Given to the agent, it is not read yet.
    async fn set_in(
        id: DbUuid,
        state: ThreadState,
        unread: bool,
        tx: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), sqlx::Error> {
        let delivered = state == ThreadState::Delivered;
        sqlx::query(
            "UPDATE threads SET state = ?, unread = ?, updated_at = ?, \
             agent_read_at = CASE WHEN ? THEN NULL ELSE agent_read_at END WHERE id = ?",
        )
        .bind(state.as_str())
        .bind(unread)
        .bind(Utc::now())
        .bind(delivered)
        .bind(id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// Its history: every change of its state, oldest first.
    pub async fn history(&self, db: &Database) -> Result<Vec<Event>, sqlx::Error> {
        Event::ls(self.id(), db).await
    }
}

/// The threads a worker can be given now: waiting, and not held in a
/// review still being written. Binds: the worktree, `pending`, `open`.
const DELIVERABLE: &str = "LEFT JOIN reviews v ON v.id = t.review_id \
     WHERE t.worktree_id = ? AND t.state = ? AND (v.id IS NULL OR v.state != ?)";
