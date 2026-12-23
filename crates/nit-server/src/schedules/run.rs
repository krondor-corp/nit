//! [`Run`] — a profile's schedules, run: at each minute one is due,
//! nit says its prompt to the profile's standing worker, once.
//!
//! The scheduler has [`RunSchedules`](crate::tasks::RunSchedules) look
//! twice a minute, reading the config and the made schedules as they
//! are then. A due schedule is claimed by a row in `schedule_runs`
//! (profile, schedule, minute), so it is said once however many look;
//! one made to be said once is removed when it has been said. Each run
//! is a thread of its own on the standing worker, named for the run: from Telegram when the
//! profile has a bot, so the answer is sent there (and a reply to it
//! goes on in the run's thread), else in nit. Delivery does the rest: a
//! worker at work gets it when it stops, one with no session is
//! started.
//!
//! A minute the daemon was not running in is not made up for, but
//! something to be said once is said late. Times are the host's.

use std::fs;

use chrono::{DateTime, Datelike, Duration, Local, SecondsFormat, Timelike, Utc};

use nit_api::threads::{Author, Source};
use nit_core::config::{Config, Cron, Home, Minute, Profile, Prompt, Schedule};
use nit_core::names::{ProfileName, ScheduleName};

use crate::database::Database;
use crate::repos::Declarations;
use crate::schedules::Made;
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
        let warn = |profile: &ProfileName, name: &ScheduleName, why: String| {
            tracing::warn!("schedules: the profile `{profile}`'s `{name}`, due {due}: {why}");
        };
        for (profile, home) in config.homes() {
            for schedule in home.schedules() {
                if !schedule.cron().is_due(minute) {
                    continue;
                }
                let said = Self::declared(profile, home, schedule, &due, state).await;
                if let Err(why) = said {
                    warn(profile.name(), schedule.name(), why);
                }
            }
        }
        if let Err(why) = Self::made(now, minute, &due, &config, state).await {
            tracing::warn!("schedules: the made ones, due {due}: {why}");
        }
    }

    /// Say the config's `schedule` for `due`, if nobody has.
    async fn declared(
        profile: &Profile,
        home: &Home,
        schedule: &Schedule,
        due: &str,
        state: &AppState,
    ) -> Result<(), String> {
        let claimed = Self::claim(profile.name(), schedule.name(), due, &state.db).await;
        if !claimed.map_err(|e| e.to_string())? {
            return Ok(());
        }
        // Claimed first: a prompt that can't be read is not tried again
        // each look of this minute.
        let prompt = match schedule.prompt() {
            Prompt::Text(text) => text.clone(),
            Prompt::File(file) => fs::read_to_string(file)
                .map_err(|e| format!("its prompt_file {}: {e}", file.display()))?,
        };
        let when = schedule.cron().to_string();
        Self::say(profile, home, schedule.name(), &when, &prompt, due, state).await
    }

    /// Say the made schedules due at `now`: the ones whose cron has this
    /// minute, and the ones to say once whose time has come. One of a
    /// profile that has no home now is left.
    async fn made(
        now: DateTime<Local>,
        minute: Minute,
        due: &str,
        config: &Config,
        state: &AppState,
    ) -> Result<(), String> {
        let db = &state.db;
        let said = |e: sqlx::Error| e.to_string();
        let home_of = |made: &Made| config.homes().find(|(p, _)| p.name() == made.profile());
        for made in Made::ls_recurring(db).await.map_err(said)? {
            let Some((profile, home)) = home_of(&made) else {
                continue;
            };
            let cron = made.cron().unwrap_or_default();
            if !Cron::parse(cron).is_ok_and(|cron| cron.is_due(minute)) {
                continue;
            }
            // The same row as a config schedule of its name would claim:
            // were one declared since, the two are said as one.
            if !Self::claim(made.profile(), made.name(), due, db)
                .await
                .map_err(said)?
            {
                continue;
            }
            let run = Self::say(profile, home, made.name(), cron, made.prompt(), due, state);
            if let Err(why) = run.await {
                tracing::warn!("schedules: `{}`'s `{}`: {why}", made.profile(), made.name());
            }
        }
        // Said first and removed after: one that could not be said is
        // still there at the next look. Its run is named by its exact
        // time, so being looked at twice says it once.
        for made in Made::ls_due(now.with_timezone(&Utc), db)
            .await
            .map_err(said)?
        {
            let (Some((profile, home)), Some(at)) = (home_of(&made), made.at()) else {
                tracing::debug!(
                    "schedules: `{}`'s `{}` is due, and the profile has no home",
                    made.profile(),
                    made.name()
                );
                continue;
            };
            let at = at.to_rfc3339_opts(SecondsFormat::Nanos, true);
            let run = Self::say(
                profile,
                home,
                made.name(),
                "once",
                made.prompt(),
                &at,
                state,
            );
            match run.await {
                Ok(()) => made.said(db).await.map_err(said)?,
                Err(why) => {
                    tracing::warn!("schedules: `{}`'s `{}`: {why}", made.profile(), made.name());
                }
            }
        }
        Ok(())
    }

    /// Say `prompt` to the profile's standing worker, as its schedule
    /// `name`'s run at `due`.
    async fn say(
        profile: &Profile,
        home: &Home,
        name: &ScheduleName,
        when: &str,
        prompt: &str,
        due: &str,
        state: &AppState,
    ) -> Result<(), String> {
        let db = &state.db;
        if prompt.trim().is_empty() {
            return Err("its prompt is empty: nothing was said".to_string());
        }
        let body = scheduled(name, when, prompt);
        let standing = Declarations::house(profile.name(), home, db).await?;
        // A thread of the run's own, named for it: a run is one thread
        // however often it is said. With a bot it is from Telegram: its
        // answer is sent there, and a reply to that goes on in it.
        let run = format!("{}:{name}:{due}", standing.id());
        let new = NewThread {
            source: match home.telegram() {
                Some(_) => Source::Telegram,
                None => Source::Nit,
            },
            external_id: Some(&run),
            ..NewThread::in_nit(&standing, Anchor::Worker, Author::Nit, &body)
        };
        match Thread::create(&new, db).await {
            Ok(_) => {}
            // Said before, by a look that stopped before the worker was
            // told: telling it is all that is left.
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {}
            Err(e) => return Err(e.to_string()),
        }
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
fn scheduled(name: &ScheduleName, when: &str, prompt: &str) -> String {
    format!(
        "Scheduled: `{name}` ({when}). Nobody wrote this just now: it is what you were asked to \
         do at this time.\n\n{}",
        prompt.trim()
    )
}
