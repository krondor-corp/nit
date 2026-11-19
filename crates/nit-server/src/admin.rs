//! What the operator does on the server's own machine: make workspaces,
//! and mint, list and revoke the keys that act in them.
//!
//! These run against the database directly (`nit-server workspace …`,
//! `nit-server key …`), not over HTTP: being able to run them is being
//! able to read the database, which is the authority. A running server
//! sees the changes at once.

use crate::auth::ApiKey;
use crate::db::Database;
use crate::workspaces::{Workspace, WorkspaceError};

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error("no workspace `{0}`: create it with `nit-server workspace create {0}`")]
    NoWorkspace(String),
    #[error("no live key starts with `{0}`: see `nit-server key ls`")]
    NoKey(String),
    #[error("{count} live keys start with `{prefix}`: give more of it")]
    AmbiguousKey { prefix: String, count: usize },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A key and the workspace it acts in.
#[derive(Debug, Clone)]
pub struct KeyEntry {
    pub key: ApiKey,
    pub workspace: Workspace,
}

async fn workspace(db: &Database, slug: &str) -> Result<Workspace, AdminError> {
    Workspace::find_by_slug(slug, db)
        .await?
        .ok_or_else(|| AdminError::NoWorkspace(slug.to_string()))
}

/// Mint a key called `name` in the workspace `slug`. The token is
/// returned once and cannot be read back.
pub async fn create_key(
    db: &Database,
    slug: &str,
    name: &str,
) -> Result<(KeyEntry, String), AdminError> {
    let workspace = workspace(db, slug).await?;
    let (key, token) = ApiKey::mint(db, workspace.id(), name).await?;
    Ok((KeyEntry { key, workspace }, token))
}

/// Every key, revoked ones included; in the workspace `slug` when given.
pub async fn keys(db: &Database, slug: Option<&str>) -> Result<Vec<KeyEntry>, AdminError> {
    let workspaces = match slug {
        Some(slug) => vec![workspace(db, slug).await?],
        None => Workspace::list(db).await?,
    };
    let only = slug.and(workspaces.first()).map(Workspace::id);
    let entries = ApiKey::list(db, only)
        .await?
        .into_iter()
        .filter_map(|key| {
            let workspace = workspaces
                .iter()
                .find(|w| w.id() == key.workspace_id())?
                .clone();
            Some(KeyEntry { key, workspace })
        })
        .collect();
    Ok(entries)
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
        let db = Database::in_memory().await.unwrap();
        Workspace::create("krondor", None, &db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn a_minted_key_works_until_it_is_revoked() {
        let db = db().await;
        let (entry, token) = create_key(&db, "krondor", "laptop").await.unwrap();
        assert!(token.starts_with(entry.key.prefix()));
        let live = ApiKey::verify(&db, &token).await.unwrap().unwrap();
        assert_eq!(live.workspace_id(), entry.workspace.id());

        let revoked = revoke_key(&db, entry.key.prefix()).await.unwrap();
        assert_eq!(revoked.id(), entry.key.id());
        assert!(ApiKey::verify(&db, &token).await.unwrap().is_none());
        // It stays in the list, marked, and can't be revoked twice.
        let listed = keys(&db, None).await.unwrap();
        assert!(listed[0].key.revoked_at().is_some());
        assert!(matches!(
            revoke_key(&db, entry.key.prefix()).await,
            Err(AdminError::NoKey(_))
        ));
    }

    #[tokio::test]
    async fn a_key_needs_a_workspace_that_exists() {
        let db = db().await;
        let err = create_key(&db, "nowhere", "laptop").await.unwrap_err();
        assert!(err
            .to_string()
            .contains("nit-server workspace create nowhere"));
        assert!(matches!(
            keys(&db, Some("nowhere")).await,
            Err(AdminError::NoWorkspace(_))
        ));
    }

    #[tokio::test]
    async fn keys_list_by_workspace() {
        let db = db().await;
        Workspace::create("side", None, &db).await.unwrap();
        create_key(&db, "krondor", "laptop").await.unwrap();
        create_key(&db, "side", "agent").await.unwrap();

        assert_eq!(keys(&db, None).await.unwrap().len(), 2);
        let side = keys(&db, Some("side")).await.unwrap();
        assert_eq!(side.len(), 1);
        assert_eq!(
            (side[0].key.name(), side[0].workspace.slug()),
            ("agent", "side")
        );
    }

    #[tokio::test]
    async fn a_prefix_that_fits_several_keys_revokes_none() {
        let db = db().await;
        let (_, first) = create_key(&db, "krondor", "one").await.unwrap();
        let (_, second) = create_key(&db, "krondor", "two").await.unwrap();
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
