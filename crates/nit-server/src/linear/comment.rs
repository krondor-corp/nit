//! [`Comment`] — something said on a Linear issue.

use chrono::{DateTime, Utc};

use super::client::types::RawComment;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Linear's own id for it.
    pub id: String,
    /// The person who wrote it; `None` for one by a bot, an app or an
    /// integration (GitHub's link comments).
    pub by: Option<String>,
    /// Markdown.
    pub body: String,
    /// What of the issue's description it is on, if it is on a part.
    pub quoted: Option<String>,
    /// When it was written, by Linear's clock.
    pub at: DateTime<Utc>,
}

impl Comment {
    /// What it says, under what it is on.
    pub fn text(&self) -> String {
        match &self.quoted {
            Some(quoted) => {
                let quoted: Vec<String> = quoted.lines().map(|line| format!("> {line}")).collect();
                format!("{}\n\n{}", quoted.join("\n"), self.body.trim())
            }
            None => self.body.trim().to_string(),
        }
    }
}

impl From<RawComment> for Comment {
    fn from(raw: RawComment) -> Self {
        let bot = raw.bot_actor.is_some();
        Self {
            id: raw.id,
            by: raw
                .user
                .filter(|user| !bot && !user.app)
                .map(|user| user.name),
            body: raw.body,
            quoted: raw.quoted_text.filter(|text| !text.trim().is_empty()),
            at: raw.created_at,
        }
    }
}
