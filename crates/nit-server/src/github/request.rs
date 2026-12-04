//! One GitHub GraphQL operation, as a type.

use serde::de::DeserializeOwned;

use super::error::Result;

/// A self-contained GitHub GraphQL operation: its query, its variables,
/// the shape of the answer, and what is taken from it.
pub trait GitHubRequest {
    /// The raw GraphQL `data` shape.
    type Response: DeserializeOwned;
    /// What is taken from it.
    type Output;

    const QUERY: &'static str;

    fn variables(&self) -> serde_json::Value;

    fn extract(response: Self::Response) -> Result<Self::Output>;
}
