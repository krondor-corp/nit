//! The auth HTTP boundary: who is asking, and how they sign in.
//!
//! Login providers (Google OAuth; with the `dev-login` feature, the
//! [`dev`] trust-mode form) are enabled by `NIT_AUTH`, can run side by
//! side, and all mint sessions through [`session`]. [`login`] is the
//! sign-in chooser. [`device`] lets the CLI log in by having a browser
//! approve it.
//!
//! Extractors, by what they demand:
//!
//! - [`OptionalUser`] — never rejects.
//! - [`RequireUser`] — a signed-in browser. Anonymous HTML requests are
//!   sent to the chooser and come back; anything else gets a 401.
//! - [`Caller`] — the principal for `/rpc` and `/mcp`: a user, the
//!   workspace the call acts in, and the API key if one was used. Always
//!   answers with a status code, never a redirect.
//!
//! A session cookie is an HS256 JWT. The email is the claim that matters:
//! the user row is looked up on every request, so a change to an account
//! takes effect at once.

#[cfg(feature = "dev-login")]
pub mod dev;
pub mod device;
pub mod google;
pub mod login;
pub mod logout;
pub mod return_to;
pub mod session;

use std::convert::Infallible;

use axum::async_trait;
use axum::extract::{FromRequestParts, OriginalUri};
use axum::http::header::{ACCEPT, AUTHORIZATION, COOKIE, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};

use crate::auth::{ApiKey, User};
use crate::config::{AuthConfig, AuthProvider};
use crate::server::procedures::Ctx;
use crate::state::AppState;
use crate::workspaces::{Membership, Workspace};

/// The sign-in chooser ([`login`]). Use [`return_to::login_url`] to come
/// back to the current page afterwards.
pub const LOGIN_PATH: &str = "/auth/login";

/// A browser session names the workspace a call acts in with this header
/// (a slug). Without it, the caller's first workspace. API keys ignore it:
/// a key is bound to its workspace.
pub const WORKSPACE_HEADER: &str = "x-nit-workspace";

pub fn router(state: &AppState) -> Router<AppState> {
    let mut router = Router::new()
        .route("/login", get(login::handler))
        .route("/logout", post(logout::handler))
        .route("/device", get(device::page))
        .route("/device/code", post(device::request_code))
        .route("/device/approve", post(device::approve))
        .route("/device/token", post(device::poll_token));
    // Each enabled provider mounts its own routes; a disabled one 404s.
    for provider in &state.auth.providers {
        router = match provider {
            AuthProvider::Google(_) => router.nest("/google", google::router()),
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => router.nest("/dev", dev::router()),
        };
    }
    router
}

/// The claims in a session cookie.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub name: String,
    pub iat: usize,
    pub exp: usize,
}

/// The signed-in user, if there is one.
pub struct OptionalUser(pub Option<User>);

#[async_trait]
impl FromRequestParts<AppState> for OptionalUser {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(OptionalUser(session_user(parts, state).await))
    }
}

/// A signed-in browser. Used by the pages a person visits.
pub struct RequireUser(pub User);

#[async_trait]
impl FromRequestParts<AppState> for RequireUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match session_user(parts, state).await {
            Some(user) => Ok(RequireUser(user)),
            None if wants_html(parts) => {
                // Nested routers see a prefix-stripped `uri`; `OriginalUri`
                // has the path the browser actually asked for.
                let here = parts
                    .extensions
                    .get::<OriginalUri>()
                    .map(|OriginalUri(u)| u)
                    .unwrap_or(&parts.uri);
                let path = here.path_and_query().map(|p| p.as_str()).unwrap_or("/");
                Err(Redirect::to(&return_to::login_url(path)).into_response())
            }
            None => Err(StatusCode::UNAUTHORIZED.into_response()),
        }
    }
}

/// The authenticated principal behind an `/rpc` or `/mcp` call.
///
/// A bearer API key wins over a cookie when both are present: an agent
/// calling the API should never pick up a stale browser session.
pub struct Caller {
    pub user: User,
    pub workspace: Workspace,
    /// `Some` only on the bearer-token path.
    pub api_key: Option<ApiKey>,
}

impl Caller {
    /// The per-call context procedures run with.
    pub fn ctx<'a>(&'a self, state: &'a AppState) -> Ctx<'a> {
        Ctx {
            user: &self.user,
            workspace: &self.workspace,
            api_key: self.api_key.as_ref(),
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
        if let Some(token) = bearer_token(&parts.headers) {
            let Some((user, key)) = ApiKey::verify(&state.db, &token).await.map_err(internal)?
            else {
                return Err(unauthorized());
            };
            let workspace = Workspace::find_by_id(key.workspace_id(), &state.db)
                .await
                .map_err(internal)?
                .ok_or_else(unauthorized)?;
            return Ok(Caller {
                user,
                workspace,
                api_key: Some(key),
            });
        }

        let Some(user) = session_user(parts, state).await else {
            return Err(unauthorized());
        };
        let memberships = Membership::for_user(user.id(), &state.db)
            .await
            .map_err(internal)?;
        let wanted = parts
            .headers
            .get(WORKSPACE_HEADER)
            .and_then(|v| v.to_str().ok());
        let membership = match wanted {
            Some(slug) => memberships.into_iter().find(|m| m.workspace.slug() == slug),
            None => memberships.into_iter().next(),
        };
        match membership {
            Some(m) => Ok(Caller {
                user,
                workspace: m.workspace,
                api_key: None,
            }),
            None => {
                Err((StatusCode::FORBIDDEN, "you don't belong to that workspace").into_response())
            }
        }
    }
}

/// 401 with a challenge, so an API client knows what to send.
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

/// The user a valid session cookie names, looked up fresh.
async fn session_user(parts: &Parts, state: &AppState) -> Option<User> {
    let claims = session_claims(&parts.headers, &state.auth)?;
    match User::find_by_email(&claims.email, &state.db).await {
        Ok(Some(user)) => Some(user),
        Ok(None) => {
            tracing::warn!(email = %claims.email, "session valid but the user row is gone");
            None
        }
        Err(e) => {
            tracing::error!(email = %claims.email, "user lookup failed: {e}");
            None
        }
    }
}

fn session_claims(headers: &HeaderMap, auth: &AuthConfig) -> Option<Claims> {
    let token = cookie(headers, &auth.session_cookie())?;
    decode::<Claims>(
        &token,
        &DecodingKey::from_secret(auth.service_secret.as_bytes()),
        &Validation::new(Algorithm::HS256),
    )
    .ok()
    .map(|decoded| decoded.claims)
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

fn wants_html(parts: &Parts) -> bool {
    parts
        .headers
        .get(ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.contains("text/html"))
}

/// The value of cookie `name` in the request's `Cookie` header.
pub(crate) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| k.trim() == name)
        .map(|(_, v)| v.trim().to_string())
}

/// A `Set-Cookie` value. `max_age_secs` of 0 deletes the cookie.
pub(crate) fn set_cookie(
    name: &str,
    value: &str,
    path: &str,
    max_age_secs: i64,
    secure: bool,
) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{name}={value}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_is_found_among_several() {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, "a=1; session-7410=tok; b=2".parse().unwrap());
        assert_eq!(cookie(&headers, "session-7410").as_deref(), Some("tok"));
        assert_eq!(cookie(&headers, "session"), None);
    }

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

    #[test]
    fn cookies_are_secure_only_over_https() {
        assert!(set_cookie("s", "t", "/", 60, true).ends_with("; Secure"));
        assert!(!set_cookie("s", "t", "/", 60, false).contains("Secure"));
    }
}
