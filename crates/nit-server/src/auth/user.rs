//! A person with an account.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::ProviderKind;
use crate::db::Database;

const COLUMNS: &str = "id, email, name, auth_provider, auth_subject, is_admin, created_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct User {
    id: Uuid,
    email: String,
    name: String,
    auth_provider: String,
    auth_subject: Option<String>,
    is_admin: bool,
    created_at: DateTime<Utc>,
}

impl User {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn email(&self) -> &str {
        &self.email
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The provider that created the account. A row with a name this build
    /// doesn't know reads as Google: the safe side, since Google sign-in
    /// then also checks the subject.
    pub fn auth_provider(&self) -> ProviderKind {
        self.auth_provider.parse().unwrap_or(ProviderKind::Google)
    }

    pub fn auth_subject(&self) -> Option<&str> {
        self.auth_subject.as_deref()
    }

    pub fn is_admin(&self) -> bool {
        self.is_admin
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub async fn find_by_email(email: &str, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM users WHERE email = ?"))
            .bind(email)
            .fetch_optional(&**db)
            .await
    }

    pub async fn find_by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM users WHERE id = ?"))
            .bind(id)
            .fetch_optional(&**db)
            .await
    }

    pub async fn create(
        email: &str,
        name: &str,
        is_admin: bool,
        provider: ProviderKind,
        subject: Option<&str>,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!(
            "INSERT INTO users (id, email, name, auth_provider, auth_subject, is_admin, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(email)
        .bind(name)
        .bind(provider.as_str())
        .bind(subject)
        .bind(is_admin)
        .bind(Utc::now())
        .fetch_one(&**db)
        .await
    }

    /// Record the provider's stable account id on a row that predates it.
    pub async fn record_auth_subject(
        self,
        subject: &str,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!(
            "UPDATE users SET auth_subject = ? WHERE id = ? RETURNING {COLUMNS}"
        ))
        .bind(subject)
        .bind(self.id)
        .fetch_one(&**db)
        .await
    }
}
