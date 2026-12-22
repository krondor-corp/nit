//! [`Step`] — one thing a worker's agent did, as the daemon keeps it.

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use nit_api::events::Change;
use nit_api::workers::{Step as Reported, StepInfo, StepKind, StepStatus};
use nit_core::names::{Branch, RepoName};

use super::secrets::Secrets;
use crate::database::{Database, DbText, DbUuid};
use crate::worktrees::Worktree;

/// The most of a step's input, and of its output, that is kept: bytes of
/// its JSON. A `Read` of a big file, a long test log, is what it is for.
pub const CAP: usize = 1024 * 1024;

const COLUMNS: &str = "seq, session, at, ended_at, kind, tool, subject, status, text, input, \
                       input_size, output, output_size, tool_use_id";

/// The columns with input and output left out: for showing what was done.
const SUMMARY: &str = "seq, session, at, ended_at, kind, tool, subject, status, text, \
                       NULL AS input, NULL AS input_size, NULL AS output, NULL AS output_size, \
                       tool_use_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Step {
    seq: i64,
    session: Option<String>,
    at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
    kind: DbText<StepKind>,
    tool: Option<String>,
    subject: Option<String>,
    status: Option<DbText<StepStatus>>,
    text: Option<String>,
    input: Option<String>,
    input_size: Option<i64>,
    output: Option<String>,
    output_size: Option<i64>,
    tool_use_id: Option<String>,
}

/// Which of a worker's steps to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Newest,
    /// The first ones after this `seq`.
    After(i64),
    /// The last ones before this `seq`.
    Before(i64),
}

/// A tool call's input or output as it is kept: its JSON, secrets taken
/// out, and cut at [`CAP`], when it is, with its whole size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub json: String,
    /// Its whole size in bytes, when it was cut.
    pub cut_from: Option<usize>,
}

impl Kept {
    /// `value` as it is kept, with `secrets` taken out.
    pub fn of(value: &Value, secrets: &Secrets) -> Self {
        let json = value.to_string();
        let json = secrets.scrub_json(&json);
        if json.len() <= CAP {
            return Self {
                json: json.into_owned(),
                cut_from: None,
            };
        }
        let mut end = CAP;
        while !json.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            json: json[..end].to_string(),
            cut_from: Some(json.len()),
        }
    }

    /// What was kept, read back: the value, or, when cut, the start of its
    /// JSON as a string.
    fn read(json: &str, cut: bool) -> Value {
        match cut {
            true => Value::String(json.to_string()),
            false => serde_json::from_str(json).unwrap_or_else(|_| Value::String(json.into())),
        }
    }
}

/// A tool call's input or output as it is kept.
fn keep(value: &Option<Value>, secrets: &Secrets) -> Option<Kept> {
    value.as_ref().map(|v| Kept::of(v, secrets))
}

/// What is kept of it: its JSON.
fn json(kept: &Option<Kept>) -> Option<String> {
    kept.as_ref().map(|k| k.json.clone())
}

/// Its whole size, when what is kept of it was cut.
fn size(kept: &Option<Kept>) -> Option<i64> {
    kept.as_ref()
        .and_then(|k| k.cut_from)
        .and_then(|n| i64::try_from(n).ok())
}

impl Step {
    pub fn seq(&self) -> i64 {
        self.seq
    }

    pub fn at(&self) -> DateTime<Utc> {
        self.at
    }

    /// When a tool call ended.
    pub fn ended_at(&self) -> Option<DateTime<Utc>> {
        self.ended_at
    }

    /// Its input's whole size, when what is kept of it was cut.
    pub fn input_size(&self) -> Option<u64> {
        self.input_size.and_then(|n| u64::try_from(n).ok())
    }

    /// Its output's whole size, when what is kept of it was cut.
    pub fn output_size(&self) -> Option<u64> {
        self.output_size.and_then(|n| u64::try_from(n).ok())
    }

    /// The step, in the words it was reported in.
    pub fn step(&self) -> Reported {
        Reported {
            kind: *self.kind,
            tool: self.tool.clone(),
            subject: self.subject.clone(),
            status: self.status.as_deref().copied(),
            text: self.text.clone(),
            input: self
                .input
                .as_deref()
                .map(|json| Kept::read(json, self.input_size.is_some())),
            output: self
                .output
                .as_deref()
                .map(|json| Kept::read(json, self.output_size.is_some())),
            session: self.session.clone(),
            tool_use_id: self.tool_use_id.clone(),
        }
    }

    /// Keep what `worker`'s agent did, as a hook reported it, with
    /// `secrets` taken out. The end of a tool call finishes the step its
    /// start began (the same `tool_use_id`), and a start already heard of
    /// (from the transcript) is not kept again; an end whose start was
    /// never heard of is a step of its own.
    pub async fn record(
        worker: &Worktree,
        step: &Reported,
        secrets: &Secrets,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        let now = Utc::now();
        if let Some(call) = Self::call_of(step) {
            if let Some(found) = Self::find_call(worker, call, db).await? {
                if !Self::ends(step) {
                    return Ok(found);
                }
                // What the hook was given is the fuller record: it is
                // kept over what the transcript said of the call.
                let finished =
                    Self::finish(worker, found.seq, step, now, false, secrets, db).await?;
                return Ok(finished.unwrap_or(found));
            }
        }
        Self::insert(worker, step, now, None, secrets, db).await
    }

    /// Keep what `worker`'s agent did, as line `line` of its transcript
    /// says, written `at`: what it said, or a tool call whose hook was
    /// lost. A call's start already heard of, or a line already read, is
    /// not kept again; a call's end finishes only a call still running.
    /// What was kept, if anything.
    pub async fn transcribed(
        worker: &Worktree,
        step: &Reported,
        line: Option<&str>,
        at: DateTime<Utc>,
        secrets: &Secrets,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        if step.kind == StepKind::Tool {
            let Some(call) = Self::call_of(step) else {
                return Ok(None);
            };
            let found = Self::find_call(worker, call, db).await?;
            return match (found, Self::ends(step)) {
                (Some(found), true) => {
                    Self::finish(worker, found.seq, step, at, true, secrets, db).await
                }
                (Some(_), false) | (None, true) => Ok(None),
                (None, false) => Self::insert(worker, step, at, line, secrets, db)
                    .await
                    .map(Some),
            };
        }
        if let Some(line) = line {
            let read: Option<(i64,)> = sqlx::query_as(
                "SELECT seq FROM steps WHERE worktree_id = ? AND line = ? AND kind = ?",
            )
            .bind(DbUuid::from(worker.id()))
            .bind(line)
            .bind(step.kind.as_str())
            .fetch_optional(&**db)
            .await?;
            if read.is_some() {
                return Ok(None);
            }
        }
        Self::insert(worker, step, at, line, secrets, db)
            .await
            .map(Some)
    }

    /// The tool call a step is part of.
    fn call_of(step: &Reported) -> Option<&str> {
        (step.kind == StepKind::Tool)
            .then_some(step.tool_use_id.as_deref())
            .flatten()
    }

    /// Whether a step is a tool call's end.
    fn ends(step: &Reported) -> bool {
        step.kind == StepKind::Tool && step.status.is_some_and(|s| s != StepStatus::Running)
    }

    /// The step of tool call `call` in `worker`.
    async fn find_call(
        worker: &Worktree,
        call: &str,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM steps WHERE worktree_id = ? AND tool_use_id = ? \
             ORDER BY seq LIMIT 1"
        ))
        .bind(DbUuid::from(worker.id()))
        .bind(call)
        .fetch_optional(&**db)
        .await
    }

    /// End step `seq` as `step` says, `at`: only if it is still running,
    /// when `if_running`.
    async fn finish(
        worker: &Worktree,
        seq: i64,
        step: &Reported,
        at: DateTime<Utc>,
        if_running: bool,
        secrets: &Secrets,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        let (input, output) = (keep(&step.input, secrets), keep(&step.output, secrets));
        let running = if if_running {
            " AND status = 'running'"
        } else {
            ""
        };
        let finished: Option<Self> = sqlx::query_as(&format!(
            "UPDATE steps SET status = ?, ended_at = COALESCE(ended_at, ?), \
             output = COALESCE(?, output), output_size = CASE WHEN ? IS NULL THEN output_size \
             ELSE ? END, input = COALESCE(input, ?), input_size = COALESCE(input_size, ?) \
             WHERE seq = ?{running} RETURNING {COLUMNS}"
        ))
        .bind(step.status.map(|s| s.as_str()))
        .bind(at)
        .bind(json(&output))
        .bind(json(&output))
        .bind(size(&output))
        .bind(json(&input))
        .bind(size(&input))
        .bind(seq)
        .fetch_optional(&**db)
        .await?;
        if let Some(finished) = &finished {
            finished.say(worker, db);
        }
        Ok(finished)
    }

    /// Keep `step` as a new one, `at`, read from transcript line `line`
    /// if it was.
    async fn insert(
        worker: &Worktree,
        step: &Reported,
        at: DateTime<Utc>,
        line: Option<&str>,
        secrets: &Secrets,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        let scrub = |text: &Option<String>| text.as_deref().map(|t| secrets.scrub(t).into_owned());
        let (input, output) = (keep(&step.input, secrets), keep(&step.output, secrets));
        let began: Self = sqlx::query_as(&format!(
            "INSERT INTO steps (worktree_id, repo, branch, session, at, ended_at, kind, tool, \
             subject, status, text, input, input_size, output, output_size, tool_use_id, line) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING {COLUMNS}"
        ))
        .bind(DbUuid::from(worker.id()))
        .bind(worker.repo().to_string())
        .bind(worker.branch().to_string())
        .bind(&step.session)
        .bind(at)
        .bind(Self::ends(step).then_some(at))
        .bind(step.kind.as_str())
        .bind(&step.tool)
        .bind(scrub(&step.subject))
        .bind(step.status.map(|s| s.as_str()))
        .bind(scrub(&step.text))
        .bind(json(&input))
        .bind(size(&input))
        .bind(json(&output))
        .bind(size(&output))
        .bind(&step.tool_use_id)
        .bind(line)
        .fetch_one(&**db)
        .await?;
        began.say(worker, db);
        Ok(began)
    }

    /// Say it, as it is now, to whoever listens on `GET /events`: without
    /// its input and output, which may be large.
    fn say(&self, worker: &Worktree, db: &Database) {
        let mut step = StepInfo::from(self);
        step.step.input = None;
        step.step.output = None;
        step.input_size = None;
        step.output_size = None;
        db.changes().say(Change::Step {
            worker: worker.id().to_string(),
            repo: worker.repo().to_string(),
            branch: worker.branch().to_string(),
            step: Box::new(step),
        });
    }

    /// What was done on `branch` of `repo`, oldest first: at most `limit`
    /// of `range`, whole, or without inputs and outputs (`brief`). A step
    /// keeps its place when it ends, so one read while running is read
    /// again to see it end.
    pub async fn ls(
        repo: &RepoName,
        branch: &Branch,
        range: Range,
        brief: bool,
        limit: u32,
        db: &Database,
    ) -> Result<Vec<Self>, sqlx::Error> {
        let columns = match brief {
            true => SUMMARY,
            false => COLUMNS,
        };
        let (bound, order, seq) = match range {
            Range::Newest => ("", "DESC", None),
            Range::After(seq) => ("AND seq > ?", "ASC", Some(seq)),
            Range::Before(seq) => ("AND seq < ?", "DESC", Some(seq)),
        };
        let query = format!(
            "SELECT * FROM (SELECT {columns} FROM steps WHERE repo = ? AND branch = ? {bound} \
             ORDER BY seq {order} LIMIT ?) ORDER BY seq"
        );
        let mut query = sqlx::query_as(&query)
            .bind(repo.to_string())
            .bind(branch.to_string());
        if let Some(seq) = seq {
            query = query.bind(seq);
        }
        query.bind(limit).fetch_all(&**db).await
    }

    /// The last thing done in `worktree`, without its input and output.
    pub async fn latest(worktree: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {SUMMARY} FROM steps WHERE worktree_id = ? ORDER BY seq DESC LIMIT 1"
        ))
        .bind(DbUuid::from(worktree))
        .fetch_optional(&**db)
        .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_output_past_the_cap_is_cut_and_its_whole_size_kept() {
        let big = json!({ "stdout": "é".repeat(CAP) });
        let kept = Kept::of(&big, &Secrets::default());
        assert!(kept.json.len() <= CAP);
        assert_eq!(kept.cut_from, Some(big.to_string().len()));
        assert_eq!(
            Kept::read(&kept.json, true),
            Value::String(kept.json.clone())
        );

        let small = json!({ "stdout": "ok" });
        let kept = Kept::of(&small, &Secrets::default());
        assert_eq!(kept.cut_from, None);
        assert_eq!(Kept::read(&kept.json, false), small);
    }
}
