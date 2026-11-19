//! Who is asking: the API key in the `Authorization` header.
//!
//! [`Caller`] is the only way in to `/rpc` and `/mcp`. There are no
//! sessions, cookies or sign-in pages: a key is minted on the server
//! (`nit-server key create`) and sent as a bearer token.

use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::auth::ApiKey;
use crate::server::procedures::Ctx;
use crate::state::AppState;
use crate::workspaces::Workspace;

/// The authenticated principal behind an `/rpc` or `/mcp` call: a live
/// key, and the workspace it acts in.
pub struct Caller {
    pub workspace: Workspace,
    pub api_key: ApiKey,
}

impl Caller {
    /// The per-call context procedures run with.
    pub fn ctx<'a>(&'a self, state: &'a AppState) -> Ctx<'a> {
        Ctx {
            workspace: &self.workspace,
            api_key: &self.api_key,
            state,
        }
    }
}

#[async_trait]
impl FromRequestParts<AppState> for Caller {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).ok_or_else(unauthorized)?;
        let api_key = ApiKey::verify(&state.db, &token)
            .await
            .map_err(internal)?
            .ok_or_else(unauthorized)?;
        let workspace = Workspace::find_by_id(api_key.workspace_id(), &state.db)
            .await
            .map_err(internal)?
            .ok_or_else(unauthorized)?;
        Ok(Caller { workspace, api_key })
    }
}

/// 401 with a challenge, so a client knows what to send.
fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(WWW_AUTHENTICATE, r#"Bearer realm="nit""#)],
    )
        .into_response()
}

fn internal(e: sqlx::Error) -> Response {
    tracing::error!("auth lookup failed: {e}");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let token = headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?
        .trim();
    (!token.is_empty()).then(|| token.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bearer_token_needs_the_scheme_and_a_value() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, "Bearer nit_abc".parse().unwrap());
        assert_eq!(bearer_token(&headers).as_deref(), Some("nit_abc"));
        headers.insert(AUTHORIZATION, "Bearer ".parse().unwrap());
        assert_eq!(bearer_token(&headers), None);
        headers.insert(AUTHORIZATION, "Basic abc".parse().unwrap());
        assert_eq!(bearer_token(&headers), None);
    }
}
