//! `documents` — documents with their text, by filter.

use serde::Deserialize;
use serde_json::{json, Value};

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::{NodeList, RawDocument};

const QUERY: &str = r#"
query Documents($filter: DocumentFilter, $first: Int) {
  documents(filter: $filter, first: $first) {
    nodes {
      title
      slugId
      url
      content
    }
  }
}
"#;

/// Fetch documents, with their markdown. Any document the key can read
/// can be asked for; `slugId` is the last part of a document's link.
pub struct Documents {
    pub filter: Value,
    pub first: i32,
}

impl Documents {
    /// The documents with these slug ids.
    pub fn by_slug_ids(slug_ids: &[String]) -> Self {
        Self {
            filter: json!({ "slugId": { "in": slug_ids } }),
            first: slug_ids.len().max(1) as i32,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct DocumentsResponse {
    pub documents: NodeList<RawDocument>,
}

impl LinearRequest for Documents {
    type Response = DocumentsResponse;
    type Output = Vec<RawDocument>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> Value {
        json!({ "filter": self.filter, "first": self.first })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.documents.nodes)
    }
}
