//! The Linear GraphQL client. Ported from jig
//! (`jig-core/src/issues/providers/linear/client`), made async.
//!
//! One file per operation under [`queries`], each a [`LinearRequest`]:
//! its query text, its variables, the shape of the answer and what is
//! taken from it. [`Client::execute`] runs any of them.

pub mod error;
pub mod mutations;
pub mod queries;
pub mod request;
pub mod types;

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use error::{LinearError, Result};
pub use request::LinearRequest;

pub const LINEAR_API_URL: &str = "https://api.linear.app/graphql";

/// Upper bound on a whole request, connect through body. The daemon
/// calls Linear on every poll, and a connection that dies without a
/// reset (across laptop sleep, say) must fail, not hang: failing just
/// skips a poll.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    endpoint: String,
    api_key: String,
}

#[derive(Serialize)]
struct GqlBody {
    query: &'static str,
    variables: Value,
}

#[derive(Debug, Deserialize)]
struct GqlResponse<T> {
    data: Option<T>,
    errors: Option<Vec<GqlError>>,
}

#[derive(Debug, Deserialize)]
struct GqlError {
    message: String,
}

impl Client {
    /// A client for the Linear API at `endpoint`, calling as `api_key`.
    pub fn new(endpoint: &str, api_key: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .expect("http client builds");
        Self {
            http,
            endpoint: endpoint.to_string(),
            api_key: api_key.to_string(),
        }
    }

    pub async fn execute<R: LinearRequest>(&self, request: R) -> Result<R::Output> {
        let wrapper: R::Response = self.raw_execute(R::QUERY, request.variables()).await?;
        R::extract(wrapper)
    }

    async fn raw_execute<T: DeserializeOwned>(
        &self,
        query: &'static str,
        variables: Value,
    ) -> Result<T> {
        let response = self
            .http
            .post(&self.endpoint)
            .header("Authorization", &self.api_key)
            .json(&GqlBody { query, variables })
            .send()
            .await
            .map_err(|e| LinearError::Http(e.to_string()))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| LinearError::ReadBody(e.to_string()))?;
        if status.as_u16() >= 400 {
            return Err(LinearError::Status {
                status: status.as_u16(),
                body: text,
            });
        }
        let gql: GqlResponse<T> = serde_json::from_str(&text).map_err(|e| LinearError::Parse {
            msg: e.to_string(),
            body: text.clone(),
        })?;
        if let Some(errors) = gql.errors {
            let messages: Vec<String> = errors.into_iter().map(|e| e.message).collect();
            return Err(LinearError::GraphQL(messages.join("; ")));
        }
        gql.data.ok_or(LinearError::NoData)
    }
}
