//! [`Document`] — a Linear document with its text, and [`DocumentSlug`],
//! what one is fetched by.

use std::fmt;

use serde::Serialize;

use super::client::types::RawDocument;

/// What marks a link to a Linear document in an issue's text.
const DOCUMENT_PATH: &str = "/document/";

/// The id at the end of a document's link:
/// `/document/<title-in-words>-<slug>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct DocumentSlug(String);

impl DocumentSlug {
    /// A slug Linear itself gave.
    pub fn from_linear(slug: String) -> Self {
        Self(slug)
    }

    /// The slugs of the documents `text` links to, in the order they
    /// appear, each once.
    pub fn linked_in(text: &str) -> Vec<Self> {
        let mut slugs: Vec<Self> = Vec::new();
        for (at, _) in text.match_indices(DOCUMENT_PATH) {
            let rest = &text[at + DOCUMENT_PATH.len()..];
            let last = rest
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .next()
                .unwrap_or_default();
            let slug = last.rsplit('-').next().unwrap_or_default();
            if !slug.is_empty() && !slugs.iter().any(|known| known.0 == slug) {
                slugs.push(Self(slug.to_string()));
            }
        }
        slugs
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocumentSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A Linear document, with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub title: String,
    pub url: String,
    /// Markdown.
    pub content: String,
}

impl From<RawDocument> for Document {
    fn from(raw: RawDocument) -> Self {
        Self {
            title: raw.title,
            url: raw.url,
            content: raw.content.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_links_in_an_issue_s_text_are_found_by_their_slug() {
        let text = "See [the plan](https://linear.app/krondor/document/sync-plan-v2-1a2b3c4d5e6f) \
                    and https://linear.app/krondor/document/notes-0f9e8d7c6b5a.\n\
                    Not one: https://linear.app/krondor/issue/KRO-1/document-the-api";
        let found: Vec<String> = DocumentSlug::linked_in(text)
            .iter()
            .map(DocumentSlug::to_string)
            .collect();
        assert_eq!(found, ["1a2b3c4d5e6f", "0f9e8d7c6b5a"]);
        assert!(DocumentSlug::linked_in("nothing here").is_empty());
    }
}
