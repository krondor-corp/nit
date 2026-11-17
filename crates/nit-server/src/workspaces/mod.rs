//! Workspaces: what owns everything that isn't an account.
//!
//! Every user gets a personal workspace when their account is created, and
//! can belong to others. A key acts in exactly one. Repos, shared context
//! and conversations will hang off a workspace as they arrive; putting the
//! column on every table from the start is far cheaper than adding it later.
//!
//! A workspace separates *data*. It does not isolate *execution*: workers
//! from every workspace will run as the same user on the server's machine.
//! Invite people you trust; see ROADMAP.md.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::auth::User;
use crate::db::Database;

const COLUMNS: &str = "id, slug, name, created_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Workspace {
    id: Uuid,
    slug: String,
    name: String,
    created_at: DateTime<Utc>,
}

/// What a member may do in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Member,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Member => "member",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Role {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "owner" => Ok(Role::Owner),
            "member" => Ok(Role::Member),
            _ => Err(()),
        }
    }
}

/// A workspace a user belongs to, and as what.
#[derive(Debug, Clone)]
pub struct Membership {
    pub workspace: Workspace,
    pub role: Role,
}

#[derive(sqlx::FromRow)]
struct MembershipRow {
    #[sqlx(flatten)]
    workspace: Workspace,
    role: String,
}

impl Workspace {
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// The workspace's short, unique, URL-safe name.
    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub async fn find_by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM workspaces WHERE id = ?"))
            .bind(id)
            .fetch_optional(&**db)
            .await
    }

    /// Create a workspace owned by `owner`. The slug is made unique by
    /// counting up (`ada`, `ada-2`, …).
    pub async fn create(
        name: &str,
        wanted_slug: &str,
        owner: &User,
        db: &Database,
    ) -> Result<Self, sqlx::Error> {
        let base = slugify(wanted_slug);
        let mut tx = db.begin().await?;
        let mut slug = base.clone();
        let mut n = 1;
        loop {
            let taken: Option<i64> = sqlx::query_scalar("SELECT 1 FROM workspaces WHERE slug = ?")
                .bind(&slug)
                .fetch_optional(&mut *tx)
                .await?;
            if taken.is_none() {
                break;
            }
            n += 1;
            slug = format!("{base}-{n}");
        }
        let now = Utc::now();
        let workspace: Self = sqlx::query_as(&format!(
            "INSERT INTO workspaces (id, slug, name, created_at) VALUES (?, ?, ?, ?) \
             RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(&slug)
        .bind(name)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO memberships (workspace_id, user_id, role, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(workspace.id)
        .bind(owner.id())
        .bind(Role::Owner.as_str())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(workspace)
    }

    /// The personal workspace a new account starts with, named after the
    /// part of the email before the `@`.
    pub async fn create_personal(owner: &User, db: &Database) -> Result<Self, sqlx::Error> {
        let local = owner.email().split('@').next().unwrap_or("workspace");
        let name = if owner.name().is_empty() {
            local.to_string()
        } else {
            owner.name().to_string()
        };
        Self::create(&name, local, owner, db).await
    }
}

impl Membership {
    /// The workspaces `user_id` belongs to, oldest membership first — so
    /// the first is the personal one.
    pub async fn for_user(user_id: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        let rows: Vec<MembershipRow> = sqlx::query_as(
            "SELECT w.id, w.slug, w.name, w.created_at, m.role \
             FROM memberships m JOIN workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = ? ORDER BY m.created_at, w.slug",
        )
        .bind(user_id)
        .fetch_all(&**db)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| Membership {
                workspace: row.workspace,
                role: row.role.parse().unwrap_or(Role::Member),
            })
            .collect())
    }
}

/// Lowercase letters, digits and single dashes; `workspace` when nothing
/// usable is left.
fn slugify(raw: &str) -> String {
    let mut slug = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "workspace".to_string()
    } else {
        slug.chars().take(40).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::ProviderKind;

    #[test]
    fn slugs_are_url_safe() {
        assert_eq!(slugify("Ada.Lovelace"), "ada-lovelace");
        assert_eq!(slugify("a__b  c"), "a-b-c");
        assert_eq!(slugify("--x--"), "x");
        assert_eq!(slugify("???"), "workspace");
    }

    async fn user(email: &str, db: &Database) -> User {
        User::create(email, "", false, ProviderKind::Google, None, db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_personal_workspace_is_named_for_the_email_and_owned() {
        let db = Database::in_memory().await.unwrap();
        let ada = user("ada.lovelace@example.com", &db).await;
        let workspace = Workspace::create_personal(&ada, &db).await.unwrap();
        assert_eq!(workspace.slug(), "ada-lovelace");

        let memberships = Membership::for_user(ada.id(), &db).await.unwrap();
        assert_eq!(memberships.len(), 1);
        assert_eq!(memberships[0].workspace.id(), workspace.id());
        assert_eq!(memberships[0].role, Role::Owner);
    }

    #[tokio::test]
    async fn two_people_with_the_same_local_part_get_different_slugs() {
        let db = Database::in_memory().await.unwrap();
        let first = user("ada@example.com", &db).await;
        let second = user("ada@other.org", &db).await;
        let a = Workspace::create_personal(&first, &db).await.unwrap();
        let b = Workspace::create_personal(&second, &db).await.unwrap();
        assert_eq!(a.slug(), "ada");
        assert_eq!(b.slug(), "ada-2");
        // Each sees only their own.
        assert_eq!(
            Membership::for_user(first.id(), &db).await.unwrap().len(),
            1
        );
    }
}
