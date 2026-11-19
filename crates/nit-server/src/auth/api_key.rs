//! API keys: bearer tokens for the CLI and agents.
//!
//! A key acts in one workspace, and is all the identity a caller has.
//! Keys are minted and revoked on the server (`nit-server key …`, see
//! [`crate::admin`]). The token is shown once, when it is minted; only its
//! SHA-256 is stored.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::Database;

const TOKEN_PREFIX: &str = "nit_";
const TOKEN_RANDOM_BYTES: usize = 32;
/// How much of a token is kept to tell keys apart: `nit_` and seven more.
const DISPLAY_PREFIX_LEN: usize = 11;

const COLUMNS: &str = "id, workspace_id, name, prefix, created_at, last_used_at, revoked_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ApiKey {
    id: Uuid,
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

    /// The workspace this key acts in.
    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    /// What the key is for: a machine, an agent.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The start of the token: enough to tell keys apart, and what
    /// `nit-server key revoke` takes.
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

    /// Mint a key in `workspace_id`. Returns the row and the raw token,
    /// which is never recoverable afterwards.
    pub async fn mint(
        db: &Database,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<(Self, String), sqlx::Error> {
        let mut bytes = [0u8; TOKEN_RANDOM_BYTES];
        rand::rng().fill_bytes(&mut bytes);
        let token = format!("{TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes));
        let prefix: String = token.chars().take(DISPLAY_PREFIX_LEN).collect();

        let key = sqlx::query_as(&format!(
            "INSERT INTO api_keys (id, workspace_id, name, token_hash, prefix, created_at) \
             VALUES (?, ?, ?, ?, ?, ?) RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(workspace_id)
        .bind(name)
        .bind(hash(&token))
        .bind(&prefix)
        .bind(Utc::now())
        .fetch_one(&**db)
        .await?;
        Ok((key, token))
    }

    /// The key a raw bearer token is, if it is a live one. Notes the
    /// use, best effort.
    pub async fn verify(db: &Database, token: &str) -> Result<Option<Self>, sqlx::Error> {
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
        if let Err(e) = sqlx::query("UPDATE api_keys SET last_used_at = ? WHERE id = ?")
            .bind(Utc::now())
            .bind(key.id)
            .execute(&**db)
            .await
        {
            tracing::debug!("could not note api key use: {e}");
        }
        Ok(Some(key))
    }

    /// Every key, revoked ones included, oldest first; in one workspace
    /// when `workspace_id` is given.
    pub async fn list(db: &Database, workspace_id: Option<Uuid>) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM api_keys WHERE (?1 IS NULL OR workspace_id = ?1) \
             ORDER BY created_at, prefix"
        ))
        .bind(workspace_id)
        .fetch_all(&**db)
        .await
    }

    /// The live keys whose token starts with `prefix`.
    pub async fn live_with_prefix(db: &Database, prefix: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM api_keys \
             WHERE revoked_at IS NULL AND substr(prefix, 1, length(?1)) = ?1 \
             ORDER BY created_at"
        ))
        .bind(prefix)
        .fetch_all(&**db)
        .await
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
