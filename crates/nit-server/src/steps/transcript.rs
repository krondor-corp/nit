//! [`Transcript`] — a worker's session as its harness records it: one
//! JSON line a message, appended as it happens. What the agent says is
//! there and in no hook, so the daemon reads it, from where it last
//! stopped, each time a hook reports; and when the session ends it keeps
//! a copy of the file, for good, beside the steps.
//!
//! Reading it is the provider's ([`Provider::transcript_line`]): a line
//! it cannot read is skipped and logged, and nothing about a transcript
//! fails a report.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex as Held};

use chrono::{DateTime, Utc};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::task::spawn_blocking;
use uuid::Uuid;

use nit_core::config::{Provider, Transcribed, TranscriptError};

use super::secrets::Secrets;
use super::step::Step;
use super::usage::TokenUsage;
use crate::database::Database;
use crate::state::AppState;
use crate::worktrees::Worktree;

pub struct Transcript;

/// Who is reading each worker's transcript: one at a time, so a line is
/// read once and a tool call's hook and its line in the transcript do
/// not both start it.
#[derive(Clone, Default)]
pub struct Reading(Arc<Held<HashMap<Uuid, Arc<Mutex<()>>>>>);

impl Reading {
    /// Wait until nothing else is reading `worker`'s transcript, and hold
    /// it until the guard goes.
    pub async fn hold(&self, worker: Uuid) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.0.lock().unwrap_or_else(|e| e.into_inner());
            locks.entry(worker).or_default().clone()
        };
        lock.lock_owned().await
    }

    /// `worker` is gone: nothing will read its transcript again.
    fn forget(&self, worker: Uuid) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&worker);
    }
}

/// A line read from a transcript: where the next one starts, and what it
/// says.
struct Line {
    end: u64,
    read: Result<Transcribed, TranscriptError>,
}

impl Transcript {
    /// A hook of `worker`'s said its session's transcript is `at` (if it
    /// said): what is new in it is read and kept. One the worker had
    /// before is kept as a session's that ended. The caller holds
    /// `worker`'s [`Reading`].
    pub async fn follow(
        worker: &mut Worktree,
        at: Option<&str>,
        secrets: &Secrets,
        state: &AppState,
    ) {
        if let Some(at) = at {
            if worker.transcript().is_some_and(|was| was != Path::new(at)) {
                Self::read(worker, secrets, &state.db).await;
                Self::copy(worker, state).await;
            }
            if let Err(e) = worker.set_transcript(at, &state.db).await {
                tracing::warn!("{}: could not record its transcript: {e}", worker.label());
            }
        }
        Self::read(worker, secrets, &state.db).await;
    }

    /// `worker`'s session has ended (it exited, or is being removed):
    /// what is left of its transcript is read, and the file is kept in
    /// nit's data directory for good.
    pub async fn keep(worker: &mut Worktree, state: &AppState) {
        if worker.transcript().is_none() {
            return;
        }
        let _reading = state.reading.hold(worker.id()).await;
        let secrets = Secrets::known(worker, state).await;
        Self::read(worker, &secrets, &state.db).await;
        Self::copy(worker, state).await;
    }

    /// `worker` is gone: its transcript was kept, and nothing reads it
    /// again.
    pub fn forget(worker: &Worktree, state: &AppState) {
        state.reading.forget(worker.id());
    }

    /// Read what is new in `worker`'s transcript, and keep what it says.
    async fn read(worker: &mut Worktree, secrets: &Secrets, db: &Database) {
        let (Some(path), Some(run)) = (worker.transcript(), worker.run()) else {
            return;
        };
        let path = path.to_path_buf();
        let from = worker.transcript_read();
        let provider = run.provider;
        let read = {
            let path = path.clone();
            spawn_blocking(move || lines_from(&path, from, provider)).await
        };
        let (from, lines) = match read {
            Ok(Ok(read)) => read,
            // Not written yet: its harness writes it as the session goes.
            Ok(Err(e)) if e.kind() == io::ErrorKind::NotFound => return,
            Ok(Err(e)) => {
                tracing::warn!("{}: could not read {}: {e}", worker.label(), path.display());
                return;
            }
            Err(e) => {
                tracing::warn!("{}: reading its transcript failed: {e}", worker.label());
                return;
            }
        };
        let mut read_to = from;
        for line in lines {
            match line.read {
                Ok(said) => {
                    if let Err(e) = Self::record(worker, &said, secrets, db).await {
                        tracing::warn!(
                            "{}: could not keep what its transcript says at byte {read_to}: {e}",
                            worker.label()
                        );
                        break;
                    }
                }
                Err(e) => tracing::warn!(
                    "{}: {} at byte {read_to}: skipped: {e}",
                    worker.label(),
                    path.display()
                ),
            }
            read_to = line.end;
        }
        if let Err(e) = worker.read_transcript_to(read_to, db).await {
            tracing::warn!(
                "{}: could not record how far its transcript was read: {e}",
                worker.label()
            );
        }
    }

    /// Keep what one line says: its steps, and its tokens.
    async fn record(
        worker: &Worktree,
        said: &Transcribed,
        secrets: &Secrets,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        let at = said
            .at
            .as_deref()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
            .map_or_else(Utc::now, |at| at.with_timezone(&Utc));
        for step in &said.steps {
            Step::transcribed(worker, step, said.id.as_deref(), at, secrets, db).await?;
        }
        if let Some(usage) = &said.usage {
            let session = said.steps.iter().find_map(|s| s.session.as_deref());
            TokenUsage::record(worker, usage, session, at, db).await?;
        }
        Ok(())
    }

    /// Copy `worker`'s transcript into nit's data directory, as
    /// `transcripts/<worker>/<its file's name>` (Claude Code names it by
    /// its session): a copy made before is replaced by the longer one.
    async fn copy(worker: &Worktree, state: &AppState) {
        let Some(from) = worker.transcript().map(Path::to_path_buf) else {
            return;
        };
        let Some(name) = from.file_name() else {
            return;
        };
        let dir = state.paths.transcripts_dir().join(worker.id().to_string());
        let to = dir.join(name);
        let copied = {
            let (from, to) = (from.clone(), to.clone());
            spawn_blocking(move || copy_private(&from, &dir, &to)).await
        };
        match copied {
            Ok(Ok(())) => tracing::info!(
                worker = %worker.branch(),
                "kept its transcript, {}",
                to.display()
            ),
            Ok(Err(e)) => tracing::warn!(
                "{}: could not keep its transcript {}: {e}",
                worker.label(),
                from.display()
            ),
            Err(e) => tracing::warn!("{}: keeping its transcript failed: {e}", worker.label()),
        }
    }
}

/// The whole lines of `path` from byte `from`, read by `provider`, and
/// where they start: a line still being written is left for next time.
/// A file shorter than `from` was written again, and is read from its
/// start (a line already kept is not kept twice).
fn lines_from(path: &Path, from: u64, provider: Provider) -> io::Result<(u64, Vec<Line>)> {
    let mut file = File::open(path)?;
    let from = match file.metadata()?.len() < from {
        true => 0,
        false => from,
    };
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let mut lines = Vec::new();
    let mut start = 0;
    while let Some(newline) = bytes[start..].iter().position(|b| *b == b'\n') {
        let end = start + newline;
        let text = String::from_utf8_lossy(&bytes[start..end]);
        lines.push(Line {
            end: from + end as u64 + 1,
            read: provider.transcript_line(&text),
        });
        start = end + 1;
    }
    Ok((from, lines))
}

/// Copy `from` to `to`, in `dir`, readable by this user alone.
fn copy_private(from: &Path, dir: &Path, to: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::copy(from, to)?;
    fs::set_permissions(to, fs::Permissions::from_mode(0o600))
}
