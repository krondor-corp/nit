//! A profile's schedules, run: at each minute one is due, nit says its
//! prompt to the profile's standing worker, once.
//!
//! The scheduler has [`RunSchedules`](crate::tasks::RunSchedules) look
//! twice a minute, reading the config as it is then. A due schedule is
//! claimed by a row in `schedule_runs` (profile, schedule, minute), so
//! it is said once however many look. Each run is a thread of its own
//! on the standing worker: from Telegram when the profile has a bot, so
//! the answer is sent there (and a reply to it goes on in the run's
//! thread), else in nit. Delivery does the rest: a worker at work gets it when it
//! stops, one with no session is started.
//!
//! A minute the daemon was not running in is not made up for. Times are
//! the host's.

use std::fs;

use chrono::{DateTime, Datelike, Duration, Local, Timelike, Utc};

use nit_api::threads::{Author, Source};
use nit_core::config::{Home, Minute, Profile, Prompt, Schedule};
use nit_core::names::{ProfileName, ScheduleName};

use crate::database::Database;
use crate::repos::Declarations;
use crate::state::AppState;
use crate::tasks::DeliverThreads;
use crate::threads::{Anchor, NewThread, Thread};

/// How long the record of a run is kept.
const KEEP_DAYS: i64 = 7;

/// A schedule's run at one due minute.
pub struct Run;

impl Run {
    /// Say every schedule due at `now` that has not been said for that
    /// minute. One that can't be said is logged, and the rest go on.
    pub async fn due(now: DateTime<Local>, state: &AppState) {
        let Ok(config) = state.config().await else {
            return; // Said when the daemon started.
        };
        let minute = Minute {
            minute: now.minute(),
            hour: now.hour(),
            day: now.day(),
            month: now.month(),
            weekday: now.weekday().num_days_from_sunday(),
        };
        // The host's minute, with no offset: the hour a clock repeats
        // when summer time ends is one due time, as cron has it.
        let due = now.format("%Y-%m-%dT%H:%M").to_string();
        for (profile, home) in config.homes() {
            for schedule in home.schedules() {
                if !schedule.cron().is_due(minute) {
                    continue;
                }
                if let Err(why) = Self::say(profile, home, schedule, &due, state).await {
                    tracing::warn!(
                        "schedules: the profile `{}`'s `{}`, due {due}: {why}",
                        profile.name(),
                        schedule.name()
                    );
                }
            }
        }
    }

    /// Claim `schedule`'s run at `due`, and say its prompt to the
    /// profile's standing worker. Nothing, if it was claimed already.
    async fn say(
        profile: &Profile,
        home: &Home,
        schedule: &Schedule,
        due: &str,
        state: &AppState,
    ) -> Result<(), String> {
        let db = &state.db;
        let said = |e: sqlx::Error| e.to_string();
        if !Self::claim(profile.name(), schedule.name(), due, db)
            .await
            .map_err(said)?
        {
            return Ok(());
        }
        // Claimed first: a prompt that can't be read is not tried again
        // each look of this minute.
        let prompt = match schedule.prompt() {
            Prompt::Text(text) => text.clone(),
            Prompt::File(file) => fs::read_to_string(file)
                .map_err(|e| format!("its prompt_file {}: {e}", file.display()))?,
        };
        if prompt.trim().is_empty() {
            return Err("its prompt is empty: nothing was said".to_string());
        }
        let body = scheduled(schedule, &prompt);
        let standing = Declarations::house(profile.name(), home, db).await?;
        // With a bot, a thread from Telegram of the run's own: its
        // answer is sent there, and a reply to that goes on in it.
        let run = format!("{}:{}:{due}", standing.id(), schedule.name());
        let new = match home.telegram() {
            Some(_) => NewThread {
                source: Source::Telegram,
                external_id: Some(&run),
                ..NewThread::in_nit(&standing, Anchor::Worker, Author::Nit, &body)
            },
            None => NewThread::in_nit(&standing, Anchor::Worker, Author::Nit, &body),
        };
        Thread::create(&new, db).await.map_err(said)?;
        state
            .tasks
            .push(DeliverThreads {
                worktree: standing.id(),
            })
            .await
            .map_err(|e| e.to_string())
    }

    /// Forget runs older than [`KEEP_DAYS`]: a run's row matters only
    /// while its minute could be looked at again.
    pub async fn prune(db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM schedule_runs WHERE ran_at < ?")
            .bind(Utc::now() - Duration::days(KEEP_DAYS))
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Whether this call is the one that runs `schedule` at `due`.
    async fn claim(
        profile: &ProfileName,
        schedule: &ScheduleName,
        due: &str,
        db: &Database,
    ) -> Result<bool, sqlx::Error> {
        let claimed = sqlx::query(
            "INSERT INTO schedule_runs (profile, schedule, due, ran_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT DO NOTHING",
        )
        .bind(profile.as_str())
        .bind(schedule.as_str())
        .bind(due)
        .bind(Utc::now())
        .execute(&**db)
        .await?;
        Ok(claimed.rows_affected() == 1)
    }
}

/// What the standing worker is told: which schedule this is, so it can
/// tell a run from something its person wrote, and the prompt.
fn scheduled(schedule: &Schedule, prompt: &str) -> String {
    format!(
        "Scheduled: `{}` ({}). Nobody wrote this just now: it is what you were asked to do at \
         this time.\n\n{}",
        schedule.name(),
        schedule.cron(),
        prompt.trim()
    )
}
