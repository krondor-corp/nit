//! What the account does on nit's own machine: mint, list and revoke
//! the keys other callers use.
//!
//! These run against the database directly (`nit key …`), not through
//! the server: being able to run them is being able to read the
//! database, which is the authority. A running server sees the changes
//! at once.

use crate::auth::ApiKey;
use crate::db::Database;

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("no live key starts with `{0}`: see `nit key ls`")]
    NoKey(String),
    #[error("{count} live keys start with `{prefix}`: give more of it")]
    AmbiguousKey { prefix: String, count: usize },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Mint a key called `name`. The token is returned once and cannot be
/// read back.
pub async fn create_key(db: &Database, name: &str) -> Result<(ApiKey, String), AdminError> {
    Ok(ApiKey::mint(db, name).await?)
}

/// Every key, revoked ones included.
pub async fn keys(db: &Database) -> Result<Vec<ApiKey>, AdminError> {
    Ok(ApiKey::list(db).await?)
}

/// Revoke the one live key whose token starts with `prefix`.
pub async fn revoke_key(db: &Database, prefix: &str) -> Result<ApiKey, AdminError> {
    let mut found = ApiKey::live_with_prefix(db, prefix).await?;
    let key = match found.len() {
        0 => return Err(AdminError::NoKey(prefix.to_string())),
        1 => found.remove(0),
        count => {
            return Err(AdminError::AmbiguousKey {
                prefix: prefix.to_string(),
                count,
            })
        }
    };
    ApiKey::revoke(db, key.id()).await?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db() -> Database {
        Database::in_memory().await.unwrap()
    }

    #[tokio::test]
    async fn a_minted_key_works_until_it_is_revoked() {
        let db = db().await;
        let (key, token) = create_key(&db, "laptop").await.unwrap();
        assert!(token.starts_with(key.prefix()));
        let live = ApiKey::verify(&db, &token).await.unwrap().unwrap();
        assert_eq!(live.id(), key.id());

        let revoked = revoke_key(&db, key.prefix()).await.unwrap();
        assert_eq!(revoked.id(), key.id());
        assert!(ApiKey::verify(&db, &token).await.unwrap().is_none());
        // It stays in the list, marked, and can't be revoked twice.
        let listed = keys(&db).await.unwrap();
        assert!(listed[0].revoked_at().is_some());
        assert!(matches!(
            revoke_key(&db, key.prefix()).await,
            Err(AdminError::NoKey(_))
        ));
    }

    #[tokio::test]
    async fn a_prefix_that_fits_several_keys_revokes_none() {
        let db = db().await;
        let (_, first) = create_key(&db, "one").await.unwrap();
        let (_, second) = create_key(&db, "two").await.unwrap();
        // Every token starts `nit_`.
        assert!(matches!(
            revoke_key(&db, "nit_").await,
            Err(AdminError::AmbiguousKey { count: 2, .. })
        ));
        for token in [first, second] {
            assert!(ApiKey::verify(&db, &token).await.unwrap().is_some());
        }
    }
}
