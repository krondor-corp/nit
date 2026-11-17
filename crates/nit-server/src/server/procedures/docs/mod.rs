//! Document procedures: a workspace's shared context, read and written by
//! people (the CLI, the web client) and by agents (MCP).
//!
//! Every one acts in `ctx.workspace`; there is no parameter that reaches
//! into another.

pub mod cat;
pub mod edit;
pub mod history;
pub mod ls;
pub mod rm;
pub mod write;

use chrono::{DateTime, SecondsFormat, Utc};

use nit_api::docs::DocWritten;

use super::{Ctx, ProcedureError};
use crate::docs::{Author, DocError, DocPath, Tag, Written};

/// A path param, or `InvalidParams`: a malformed path is the caller's
/// mistake, not a domain failure.
fn path(raw: &str) -> Result<DocPath, ProcedureError> {
    DocPath::new(raw).map_err(|e| ProcedureError::InvalidParams(format!("path: {e}")))
}

/// A tags param, checked, sorted and deduplicated.
fn tags(raw: &[String]) -> Result<Vec<Tag>, ProcedureError> {
    Tag::set(raw).map_err(|e| ProcedureError::InvalidParams(format!("tags: {e}")))
}

/// Who is making this change: the caller, through their key or session.
fn author<'a>(ctx: &'a Ctx<'_>) -> Author<'a> {
    Author {
        user_id: ctx.user.id(),
        via: ctx.api_key.map(|k| k.name()).unwrap_or("session"),
    }
}

fn timestamp(at: &DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn written(path: &DocPath, written: Written) -> DocWritten {
    DocWritten {
        path: path.to_string(),
        version: written.version,
        changed: written.changed,
        created: written.created,
    }
}

/// Everything a document operation can refuse is something the caller can
/// act on — a missing path, a stale version — so it is a soft `Failed`
/// (an `isError` result over MCP). Only the database failing is internal.
impl From<DocError> for ProcedureError {
    fn from(e: DocError) -> Self {
        match e {
            DocError::Database(e) => ProcedureError::Internal(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}
