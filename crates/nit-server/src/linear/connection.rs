//! [`Connection`] — a Linear API key the account gave nit, and its
//! queries.

use chrono::{DateTime, Utc};

use nit_core::names::ConnectionName;

use super::workspace::Linear;
use crate::database::{Database, DbText};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Connection {
    name: DbText<ConnectionName>,
    api_key: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    #[error("there is no Linear connection `{0}`: see `nit config linear ls`")]
    NotFound(ConnectionName),
    #[error("there is no Linear connection: add one with `nit config linear connect <name>`")]
    None,
    #[error("there is more than one Linear connection ({0}): say which")]
    Ambiguous(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Connection {
    pub fn name(&self) -> &ConnectionName {
        &self.name
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    /// Linear, called with this connection's key, at `endpoint`.
    pub fn open(&self, endpoint: &str) -> Linear {
        Linear::new(endpoint, &self.api_key)
    }

    /// Keep `api_key` as the connection `name`, replacing one of that
    /// name. The caller has already seen Linear accept the key.
    pub async fn save(
        name: &ConnectionName,
        api_key: &str,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO linear_connections (name, api_key, created_at)
            VALUES (?, ?, ?)
            ON CONFLICT (name) DO UPDATE SET api_key = excluded.api_key
            RETURNING *
            "#,
        )
        .bind(name.as_str())
        .bind(api_key)
        .bind(Utc::now())
        .fetch_one(&**db)
        .await
    }

    pub async fn find_by_name(
        name: &ConnectionName,
        db: &Database,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM linear_connections WHERE name = ?")
            .bind(name.as_str())
            .fetch_optional(&**db)
            .await
    }

    /// Every connection, by name.
    pub async fn ls(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM linear_connections ORDER BY name")
            .fetch_all(&**db)
            .await
    }

    /// The connection to use: the one named, else the only one there is.
    pub async fn pick(
        name: Option<&ConnectionName>,
        db: &Database,
    ) -> Result<Self, ConnectionError> {
        if let Some(name) = name {
            return Self::find_by_name(name, db)
                .await?
                .ok_or_else(|| ConnectionError::NotFound(name.clone()));
        }
        let mut all = Self::ls(db).await?;
        match all.len() {
            0 => Err(ConnectionError::None),
            1 => Ok(all.remove(0)),
            _ => {
                let names: Vec<_> = all.iter().map(|c| c.name().as_str()).collect();
                Err(ConnectionError::Ambiguous(names.join(", ")))
            }
        }
    }

    /// Forget the connection and its key.
    pub async fn delete(self, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM linear_connections WHERE name = ?")
            .bind(self.name.as_str())
            .execute(&**db)
            .await?;
        Ok(())
    }
}
