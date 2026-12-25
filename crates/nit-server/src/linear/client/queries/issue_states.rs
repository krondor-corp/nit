//! `issues`, by id, for where each is: its state and nothing else.

use std::collections::BTreeMap;

use nit_core::names::IssueId;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::{NodeList, RawIssueRef};

const QUERY: &str = r#"
query IssueStates($filter: IssueFilter, $first: Int) {
  issues(filter: $filter, first: $first) {
    nodes {
      identifier
      state { type }
    }
  }
}
"#;

/// The most issues Linear answers with at once.
pub const MOST: usize = 250;

/// The states of `ids`, at most [`MOST`] of them.
///
/// Apart from [`ListIssues`](super::list_issues::ListIssues) on purpose:
/// this is asked every minute about every issue being worked on, and
/// needs none of what makes an issue costly to read (its description,
/// labels, relations and documents).
pub struct IssueStates<'a> {
    pub ids: &'a [IssueId],
}

#[derive(Debug, Deserialize)]
pub struct IssueStatesResponse {
    issues: NodeList<RawIssueRef>,
}

impl LinearRequest for IssueStates<'_> {
    type Response = IssueStatesResponse;
    type Output = Vec<RawIssueRef>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> Value {
        let mut teams: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
        for id in self.ids {
            teams
                .entry(id.team().as_str())
                .or_default()
                .push(id.number());
        }
        let each: Vec<Value> = teams
            .into_iter()
            .map(|(team, numbers)| {
                json!({ "team": { "key": { "eq": team } }, "number": { "in": numbers } })
            })
            .collect();
        json!({ "filter": { "or": each }, "first": self.ids.len() })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.issues.nodes)
    }
}
