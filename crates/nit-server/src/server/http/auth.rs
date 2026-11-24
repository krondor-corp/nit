//! Who is asking. The daemon is reached only over a socket its account
//! can open, so a request with no token is the account's. A worker's
//! session sends the token it was started with, and is that worker.
//!
//! [`Authenticated`] is the only way in to `/rpc` and `/mcp`.

use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::auth::{ApiKey, Caller};
use crate::server::procedures::Ctx;
use crate::state::AppState;

/// The caller behind an `/rpc` or `/mcp` call, once the request has
/// shown who it is.
pub struct Authenticated(pub Caller);

impl Authenticated {
    /// The per-call context procedures run with.
    pub fn ctx<'a>(&'a self, state: &'a AppState) -> Ctx<'a> {
        Ctx {
            caller: &self.0,
            state,
        }
    }
}

impl FromRequestParts<AppState> for Authenticated {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // A token that is sent must be a live one: a removed worker's
        // session does not become the account.
        let Some(token) = bearer_token(&parts.headers) else {
            return Ok(Authenticated(Caller::Owner));
        };
        let api_key = ApiKey::verify(&state.db, &token)
            .await
            .map_err(internal)?
            .ok_or_else(unauthorized)?;
        Ok(Authenticated(Caller::Key(api_key)))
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
