//! [`Made`] — a schedule made while nit runs, kept in the database.

use chrono::{DateTime, Utc};
use sqlx::FromRow;

use nit_core::config::Cron;
use nit_core::names::{ProfileName, ScheduleName};

use crate::database::{Database, DbText};

/// When a made schedule is said.
#[derive(Debug, Clone)]
pub enum When {
    /// Again and again, on the host's clock.
    Cron(Cron),
    /// Once: it is gone after.
    Once(DateTime<Utc>),
}

/// A schedule made while nit runs, of one profile.
#[derive(Debug, Clone, FromRow)]
pub struct Made {
    profile: DbText<ProfileName>,
    name: DbText<ScheduleName>,
    cron: Option<String>,
    at: Option<DateTime<Utc>>,
    prompt: String,
}

const COLUMNS: &str = "profile, name, cron, at, prompt";

impl Made {
    pub fn profile(&self) -> &ProfileName {
        &self.profile
    }

    pub fn name(&self) -> &ScheduleName {
        &self.name
    }

    /// Its cron, as it was written.
    pub fn cron(&self) -> Option<&str> {
        self.cron.as_deref()
    }

    pub fn at(&self) -> Option<DateTime<Utc>> {
        self.at
    }

    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    /// Keep a schedule `name` of `profile`. None, if it has one by that
    /// name already.
    pub async fn make(
        profile: &ProfileName,
        name: &ScheduleName,
        when: &When,
        prompt: &str,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        let (cron, at) = match when {
            When::Cron(cron) => (Some(cron.to_string()), None),
            When::Once(at) => (None, Some(*at)),
        };
        let query = format!(
            "INSERT INTO schedules (profile, name, cron, at, prompt, created_at) \
             VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING RETURNING {COLUMNS}"
        );
        sqlx::query_as(&query)
            .bind(profile.as_str())
            .bind(name.as_str())
            .bind(cron)
            .bind(at)
            .bind(prompt)
            .bind(Utc::now())
            .fetch_optional(&**db)
            .await
    }

    /// The made schedules of `profile`, or of every profile, by name.
    pub async fn ls(
        profile: Option<&ProfileName>,
        db: &Database,
    ) -> Result<Vec<Self>, sqlx::Error> {
        let query = format!(
            "SELECT {COLUMNS} FROM schedules WHERE ?1 IS NULL OR profile = ?1 \
             ORDER BY profile, name"
        );
        sqlx::query_as(&query)
            .bind(profile.map(ProfileName::as_str))
            .fetch_all(&**db)
            .await
    }

    /// The ones said again and again, of every profile.
    pub async fn ls_recurring(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        let query = format!("SELECT {COLUMNS} FROM schedules WHERE cron IS NOT NULL");
        sqlx::query_as(&query).fetch_all(&**db).await
    }

    /// The ones to say once whose time has come by `now`. One whose
    /// time passed while the daemon was not running is among them: it
    /// is said late, not never.
    pub async fn ls_due(now: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        let query =
            format!("SELECT {COLUMNS} FROM schedules WHERE at IS NOT NULL AND at <= ? ORDER BY at");
        sqlx::query_as(&query).bind(now).fetch_all(&**db).await
    }

    /// It was said, at the time it was for: it is gone. One made since
    /// by its name, for another time, is not this one and stays.
    pub async fn said(&self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM schedules WHERE profile = ? AND name = ? AND at = ?")
            .bind(self.profile.as_str())
            .bind(self.name.as_str())
            .bind(self.at)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Remove `profile`'s `name`. Whether there was one.
    pub async fn rm(
        profile: &ProfileName,
        name: &ScheduleName,
        db: &Database,
    ) -> Result<bool, sqlx::Error> {
        let gone = sqlx::query("DELETE FROM schedules WHERE profile = ? AND name = ?")
            .bind(profile.as_str())
            .bind(name.as_str())
            .execute(&**db)
            .await?;
        Ok(gone.rows_affected() == 1)
    }
}
