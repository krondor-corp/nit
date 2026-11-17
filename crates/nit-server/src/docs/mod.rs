//! Shared context: the documents a workspace gives its agents — skills,
//! and later docs and roadmaps — with every version each has had.
//!
//! A document is text at a path in a workspace, with tags. Every change
//! is a new version, kept forever: so the server can later say exactly
//! what an agent was given, and a correction can be traced to the text
//! that caused it. Deleting a document keeps its history too.
//!
//! Everything here is scoped by workspace. There is no way to reach a
//! document without naming the workspace it is in.
//!
//! NOTE(canonical): documents are changed only through [`write`],
//! [`edit`] and [`remove`], which record the version. Don't UPDATE the
//! `documents` table anywhere else.

mod path;

pub use path::{DocPath, PathError, Tag, TagError};

use chrono::{DateTime, Utc};
use sqlx::{Sqlite, SqliteConnection, Transaction};
use uuid::Uuid;

use crate::db::Database;

/// The largest a document may be: 1 MiB.
pub const CONTENT_MAX: usize = 1024 * 1024;

const COLUMNS: &str =
    "id, workspace_id, path, content, tags, version, created_at, updated_at, deleted_at";

/// A document as it is now.
#[derive(Debug, Clone)]
pub struct Document {
    pub path: String,
    pub content: String,
    pub tags: Vec<String>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A document without its content, for listings.
#[derive(Debug, Clone)]
pub struct Summary {
    pub path: String,
    pub tags: Vec<String>,
    pub version: i64,
    /// Its content's length in bytes.
    pub size: i64,
    pub updated_at: DateTime<Utc>,
}

/// One change to a document.
#[derive(Debug, Clone)]
pub struct Version {
    pub version: i64,
    /// The author's email, if the account still exists.
    pub author: Option<String>,
    /// What the change came through: an API key's name, or `session`.
    pub via: String,
    /// This change deleted the document.
    pub deleted: bool,
    pub size: i64,
    pub created_at: DateTime<Utc>,
}

/// Who is making a change, for the record.
#[derive(Debug, Clone, Copy)]
pub struct Author<'a> {
    pub user_id: Uuid,
    /// An API key's name, or `session`.
    pub via: &'a str,
}

/// What a write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub version: i64,
    /// `false` when the content and tags were already exactly that, and
    /// no version was made.
    pub changed: bool,
    /// `true` when there was no live document at the path before.
    pub created: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum DocError {
    #[error("no document at {0}")]
    NotFound(String),
    #[error("{path} has no version {version}")]
    NoSuchVersion { path: String, version: i64 },
    /// The caller said which version it was changing, and it isn't the
    /// latest any more (or the document isn't there, or already is).
    #[error("{path} is at version {actual}, not {expected}: read it again and retry")]
    Conflict {
        path: String,
        expected: i64,
        actual: i64,
    },
    #[error("a document can be at most {CONTENT_MAX} bytes; this is {0}")]
    TooLarge(usize),
    #[error("the text to replace was not found in {0}")]
    EditNotFound(String),
    #[error(
        "the text to replace appears {count} times in {path}: give more of it, so it is unique"
    )]
    EditAmbiguous { path: String, count: usize },
    #[error("the text to replace can't be empty")]
    EditEmpty,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    path: String,
    content: String,
    tags: String,
    version: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Row {
    fn tags(&self) -> Vec<String> {
        decode_tags(&self.tags)
    }

    fn into_document(self) -> Document {
        Document {
            tags: self.tags(),
            path: self.path,
            content: self.content,
            version: self.version,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

fn decode_tags(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

fn encode_tags(tags: &[Tag]) -> String {
    let names: Vec<&str> = tags.iter().map(Tag::as_str).collect();
    serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_string())
}

/// The live documents in a workspace, by path: those under `prefix` (a
/// path, or a path with a trailing `/`), carrying every one of `tags`.
pub async fn list(
    db: &Database,
    workspace_id: Uuid,
    prefix: Option<&str>,
    tags: &[Tag],
) -> Result<Vec<Summary>, DocError> {
    let rows: Vec<(String, String, i64, i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT path, tags, version, length(CAST(content AS BLOB)), updated_at \
         FROM documents WHERE workspace_id = ? AND deleted_at IS NULL ORDER BY path",
    )
    .bind(workspace_id)
    .fetch_all(&**db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(path, tags, version, size, updated_at)| Summary {
            path,
            tags: decode_tags(&tags),
            version,
            size,
            updated_at,
        })
        .filter(|doc| prefix.is_none_or(|p| under(&doc.path, p)))
        .filter(|doc| {
            tags.iter()
                .all(|t| doc.tags.iter().any(|d| d == t.as_str()))
        })
        .collect())
}

/// Whether `path` is `prefix` itself or inside it as a folder. `skills`
/// covers `skills/a.md` but not `skills-old/a.md`.
fn under(path: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    prefix.is_empty()
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// A document: its latest version, or `version` if given.
pub async fn read(
    db: &Database,
    workspace_id: Uuid,
    path: &DocPath,
    version: Option<i64>,
) -> Result<Document, DocError> {
    let row = live(db, workspace_id, path).await?;
    let Some(wanted) = version.filter(|v| *v != row.version) else {
        return Ok(row.into_document());
    };
    let old: Option<(String, String, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT content, tags, deleted, created_at FROM document_versions \
         WHERE document_id = ? AND version = ?",
    )
    .bind(row.id)
    .bind(wanted)
    .fetch_optional(&**db)
    .await?;
    match old {
        Some((content, tags, false, at)) => Ok(Document {
            path: row.path,
            content,
            tags: decode_tags(&tags),
            version: wanted,
            created_at: row.created_at,
            updated_at: at,
        }),
        _ => Err(DocError::NoSuchVersion {
            path: path.to_string(),
            version: wanted,
        }),
    }
}

async fn live(db: &Database, workspace_id: Uuid, path: &DocPath) -> Result<Row, DocError> {
    find(&mut *db.acquire().await?, workspace_id, path)
        .await?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| DocError::NotFound(path.to_string()))
}

async fn find(
    conn: &mut SqliteConnection,
    workspace_id: Uuid,
    path: &DocPath,
) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM documents WHERE workspace_id = ? AND path = ?"
    ))
    .bind(workspace_id)
    .bind(path.as_str())
    .fetch_optional(conn)
    .await
}

/// Create the document at `path`, or replace its content.
///
/// `tags`: `None` keeps the tags it has (none, for a new document).
/// `expect_version`: if given, the write only happens when the document
/// is at exactly that version — `0` meaning "there must be no document
/// there". That is how two editors avoid silently overwriting each other.
pub async fn write(
    db: &Database,
    workspace_id: Uuid,
    path: &DocPath,
    content: &str,
    tags: Option<&[Tag]>,
    expect_version: Option<i64>,
    author: Author<'_>,
) -> Result<Written, DocError> {
    if content.len() > CONTENT_MAX {
        return Err(DocError::TooLarge(content.len()));
    }
    let mut tx = db.begin().await?;
    let existing = find(&mut tx, workspace_id, path).await?;
    let live_version = existing
        .as_ref()
        .filter(|row| row.deleted_at.is_none())
        .map(|row| row.version)
        .unwrap_or(0);
    check_expected(path, expect_version, live_version)?;

    let now = Utc::now();
    let written = match existing {
        None => {
            let tags = encode_tags(tags.unwrap_or(&[]));
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO documents \
                 (id, workspace_id, path, content, tags, version, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
            )
            .bind(id)
            .bind(workspace_id)
            .bind(path.as_str())
            .bind(content)
            .bind(&tags)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            record(&mut tx, id, 1, content, &tags, false, author, now).await?;
            Written {
                version: 1,
                changed: true,
                created: true,
            }
        }
        Some(row) => {
            let was_deleted = row.deleted_at.is_some();
            // A deleted document comes back with no tags unless given some.
            let new_tags = match tags {
                Some(tags) => encode_tags(tags),
                None if was_deleted => "[]".to_string(),
                None => row.tags.clone(),
            };
            if !was_deleted && row.content == content && row.tags == new_tags {
                return Ok(Written {
                    version: row.version,
                    changed: false,
                    created: false,
                });
            }
            let version = row.version + 1;
            sqlx::query(
                "UPDATE documents SET content = ?, tags = ?, version = ?, updated_at = ?, \
                 deleted_at = NULL WHERE id = ?",
            )
            .bind(content)
            .bind(&new_tags)
            .bind(version)
            .bind(now)
            .bind(row.id)
            .execute(&mut *tx)
            .await?;
            record(
                &mut tx, row.id, version, content, &new_tags, false, author, now,
            )
            .await?;
            Written {
                version,
                changed: true,
                created: was_deleted,
            }
        }
    };
    tx.commit().await?;
    Ok(written)
}

/// Replace `old` with `new` in the document at `path`. `old` must appear
/// exactly once: an edit that could land in two places is refused.
pub async fn edit(
    db: &Database,
    workspace_id: Uuid,
    path: &DocPath,
    old: &str,
    new: &str,
    expect_version: Option<i64>,
    author: Author<'_>,
) -> Result<Written, DocError> {
    if old.is_empty() {
        return Err(DocError::EditEmpty);
    }
    let current = live(db, workspace_id, path).await?;
    match current.content.matches(old).count() {
        0 => return Err(DocError::EditNotFound(path.to_string())),
        1 => {}
        count => {
            return Err(DocError::EditAmbiguous {
                path: path.to_string(),
                count,
            })
        }
    }
    let content = current.content.replacen(old, new, 1);
    // Pin the write to the version the edit was worked out against, so a
    // change landing in between is a conflict, not a lost update.
    let pinned = expect_version.unwrap_or(current.version);
    if pinned != current.version {
        return Err(DocError::Conflict {
            path: path.to_string(),
            expected: pinned,
            actual: current.version,
        });
    }
    write(db, workspace_id, path, &content, None, Some(pinned), author).await
}

/// Delete the document at `path`. Its history is kept; writing to the
/// path again brings it back as the next version.
pub async fn remove(
    db: &Database,
    workspace_id: Uuid,
    path: &DocPath,
    expect_version: Option<i64>,
    author: Author<'_>,
) -> Result<i64, DocError> {
    let mut tx = db.begin().await?;
    let row = find(&mut tx, workspace_id, path)
        .await?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| DocError::NotFound(path.to_string()))?;
    check_expected(path, expect_version, row.version)?;
    let now = Utc::now();
    let version = row.version + 1;
    sqlx::query("UPDATE documents SET version = ?, updated_at = ?, deleted_at = ? WHERE id = ?")
        .bind(version)
        .bind(now)
        .bind(now)
        .bind(row.id)
        .execute(&mut *tx)
        .await?;
    record(&mut tx, row.id, version, "", &row.tags, true, author, now).await?;
    tx.commit().await?;
    Ok(version)
}

/// Every change to the document at `path`, newest first. Works for a
/// deleted document too: that is what the history is for.
pub async fn history(
    db: &Database,
    workspace_id: Uuid,
    path: &DocPath,
) -> Result<Vec<Version>, DocError> {
    let row = find(&mut *db.acquire().await?, workspace_id, path)
        .await?
        .ok_or_else(|| DocError::NotFound(path.to_string()))?;
    let rows: Vec<(i64, Option<String>, String, bool, i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT v.version, u.email, v.via, v.deleted, length(CAST(v.content AS BLOB)), v.created_at \
         FROM document_versions v LEFT JOIN users u ON u.id = v.author_id \
         WHERE v.document_id = ? ORDER BY v.version DESC",
    )
    .bind(row.id)
    .fetch_all(&**db)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(version, author, via, deleted, size, created_at)| Version {
                version,
                author,
                via,
                deleted,
                size,
                created_at,
            },
        )
        .collect())
}

fn check_expected(path: &DocPath, expected: Option<i64>, actual: i64) -> Result<(), DocError> {
    match expected {
        Some(expected) if expected != actual => Err(DocError::Conflict {
            path: path.to_string(),
            expected,
            actual,
        }),
        _ => Ok(()),
    }
}

/// Append to the history. The `(document, version)` key makes two writers
/// racing for the same version a failure for one of them, not a merge.
#[allow(clippy::too_many_arguments)]
async fn record(
    tx: &mut Transaction<'_, Sqlite>,
    document_id: Uuid,
    version: i64,
    content: &str,
    tags: &str,
    deleted: bool,
    author: Author<'_>,
    at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO document_versions \
         (document_id, version, content, tags, author_id, via, deleted, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(document_id)
    .bind(version)
    .bind(content)
    .bind(tags)
    .bind(author.user_id)
    .bind(author.via)
    .bind(deleted)
    .bind(at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
