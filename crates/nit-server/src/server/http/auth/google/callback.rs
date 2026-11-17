//! `GET /auth/google/callback` — Google sends the browser back with an
//! authorization code. Exchange it for an ID token, read who it is for,
//! and mint the session.

use axum::extract::{Query, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Redirect, Response};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;

use super::{decode_state, STATE_COOKIE, STATE_COOKIE_PATH};
use crate::config::GoogleOAuth;
use crate::server::http::auth::login::LoginError;
use crate::server::http::auth::session::{mint_session, Authority};
use crate::server::http::auth::{cookie, return_to, set_cookie};
use crate::state::AppState;

const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: String,
}

/// The claims of Google's ID token that matter here.
#[derive(Deserialize)]
struct GoogleIdentity {
    sub: String,
    email: String,
    #[serde(default)]
    email_verified: bool,
    name: Option<String>,
}

pub async fn handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Response {
    // Whatever happens, the nonce is spent.
    let clear = set_cookie(
        STATE_COOKIE,
        "",
        STATE_COOKIE_PATH,
        0,
        state.auth.is_https(),
    );

    let decoded = query.state.as_deref().and_then(decode_state);
    let next = decoded
        .as_ref()
        .map(|(_, next)| return_to::sanitize(Some(next)).to_string())
        .unwrap_or_else(|| "/".to_string());
    let failed = |why: &str| {
        tracing::warn!("google sign-in failed: {why}");
        with_cookie(
            Redirect::to(&LoginError::Failed.url(&next)).into_response(),
            &clear,
        )
    };

    let Some(google) = state.auth.google() else {
        return failed("google sign-in is not enabled");
    };
    let nonce = decoded.as_ref().map(|(nonce, _)| *nonce);
    if nonce.is_none() || cookie(&headers, STATE_COOKIE).as_deref() != nonce {
        return failed("the state did not match this browser's sign-in");
    }
    let Some(code) = query.code.as_deref() else {
        return failed("google sent no authorization code");
    };

    let identity = match identify(&state, google, code).await {
        Ok(identity) => identity,
        Err(why) => return failed(&why),
    };
    if !identity.email_verified {
        return failed("google has not verified that email address");
    }

    let email = identity.email.trim().to_lowercase();
    let name = identity.name.unwrap_or_default();
    let authority = Authority::Google { sub: identity.sub };
    match mint_session(&state, &email, &name, authority, &next).await {
        Ok(response) => with_cookie(response, &clear),
        Err(e) => {
            tracing::warn!("google sign-in refused: {e}");
            with_cookie(
                Redirect::to(&LoginError::from(&e).url(&next)).into_response(),
                &clear,
            )
        }
    }
}

/// Exchange `code` for an ID token and read the identity in it.
async fn identify(
    state: &AppState,
    google: &GoogleOAuth,
    code: &str,
) -> Result<GoogleIdentity, String> {
    let response = state
        .http
        .post(TOKEN_ENDPOINT)
        .form(&[
            ("code", code),
            ("client_id", &google.client_id),
            ("client_secret", &google.client_secret),
            ("redirect_uri", &state.auth.callback_url()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("token exchange: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "token exchange: google answered {}",
            response.status()
        ));
    }
    let tokens: TokenResponse = response
        .json()
        .await
        .map_err(|e| format!("token response: {e}"))?;

    // The token came straight from Google's token endpoint over TLS, in
    // answer to our client secret, so its signature adds nothing (OpenID
    // Connect Core §3.1.3.7). The audience and issuer are still checked.
    let mut validation = Validation::new(Algorithm::RS256);
    validation.insecure_disable_signature_validation();
    validation.set_audience(&[&google.client_id]);
    validation.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
    decode::<GoogleIdentity>(
        &tokens.id_token,
        &DecodingKey::from_secret(&[]),
        &validation,
    )
    .map(|data| data.claims)
    .map_err(|e| format!("id token: {e}"))
}

/// `response`, also setting `cookie`.
fn with_cookie(mut response: Response, cookie: &str) -> Response {
    if let Ok(value) = HeaderValue::from_str(cookie) {
        response.headers_mut().append(SET_COOKIE, value);
    }
    response
}
