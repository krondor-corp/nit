//! API keys: bearer tokens for the CLI and agents.
//!
//! A key acts as its user, in one workspace. The token is shown once, when
//! it is minted; only its SHA-256 is stored.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::User;
use crate::db::Database;

const TOKEN_PREFIX: &str = "nit_";
const TOKEN_RANDOM_BYTES: usize = 32;
/// How much of a token is kept to tell keys apart: `nit_` and seven more.
const DISPLAY_PREFIX_LEN: usize = 11;

const COLUMNS: &str =
    "id, user_id, workspace_id, name, prefix, created_at, last_used_at, revoked_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ApiKey {
    id: Uuid,
    user_id: Uuid,
    workspace_id: Uuid,
    name: String,
    prefix: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
}

impl ApiKey {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    /// The workspace this key acts in.
    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub fn last_used_at(&self) -> Option<&DateTime<Utc>> {
        self.last_used_at.as_ref()
    }

    pub fn revoked_at(&self) -> Option<&DateTime<Utc>> {
        self.revoked_at.as_ref()
    }

    /// Mint a key for `user_id` in `workspace_id`. Returns the row and the
    /// raw token, which is never recoverable afterwards.
    pub async fn mint(
        db: &Database,
        user_id: Uuid,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<(Self, String), sqlx::Error> {
        let mut bytes = [0u8; TOKEN_RANDOM_BYTES];
        rand::rng().fill_bytes(&mut bytes);
        let token = format!("{TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes));
        let prefix: String = token.chars().take(DISPLAY_PREFIX_LEN).collect();

        let key = sqlx::query_as(&format!(
            "INSERT INTO api_keys (id, user_id, workspace_id, name, token_hash, prefix, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(workspace_id)
        .bind(name)
        .bind(hash(&token))
        .bind(&prefix)
        .bind(Utc::now())
        .fetch_one(&**db)
        .await?;
        Ok((key, token))
    }

    /// The user and key a raw bearer token belongs to, if it is a live
    /// key. Notes the use, best effort.
    pub async fn verify(db: &Database, token: &str) -> Result<Option<(User, Self)>, sqlx::Error> {
        if !token.starts_with(TOKEN_PREFIX) {
            return Ok(None);
        }
        let key: Option<Self> = sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM api_keys WHERE token_hash = ? AND revoked_at IS NULL"
        ))
        .bind(hash(token))
        .fetch_optional(&**db)
        .await?;
        let Some(key) = key else {
            return Ok(None);
        };
        let Some(user) = User::find_by_id(key.user_id, db).await? else {
            return Ok(None);
        };
        if let Err(e) = sqlx::query("UPDATE api_keys SET last_used_at = ? WHERE id = ?")
            .bind(Utc::now())
            .bind(key.id)
            .execute(&**db)
            .await
        {
            tracing::debug!("could not note api key use: {e}");
        }
        Ok(Some((user, key)))
    }

    /// Stop this key working. Returns whether it was live.
    pub async fn revoke(db: &Database, id: Uuid) -> Result<bool, sqlx::Error> {
        let done =
            sqlx::query("UPDATE api_keys SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
                .bind(Utc::now())
                .bind(id)
                .execute(&**db)
                .await?;
        Ok(done.rows_affected() > 0)
    }
}

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
