//! [`IssueTold`] — what a worker's agent was last told of its issue.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use crate::linear::Comment;

/// What a worker's agent was last told of its Linear issue: enough to
/// tell whether there is anything new to say, not the text itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueTold {
    /// Hashes: see [`IssueTold::hash`].
    pub title: String,
    pub description: String,
    /// When the newest comment accounted for was written, by Linear's
    /// clock. `None` when there has been none.
    pub comments_to: Option<DateTime<Utc>>,
}

impl IssueTold {
    /// An agent told all of this.
    pub fn of(title: &str, description: Option<&str>, comments: &[Comment]) -> Self {
        Self {
            title: Self::hash(title),
            description: Self::hash(description.unwrap_or_default()),
            comments_to: comments.iter().map(|comment| comment.at).max(),
        }
    }

    /// What names `text`, whatever blank space is around it.
    fn hash(text: &str) -> String {
        let digest = Sha256::digest(text.trim().as_bytes());
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}
