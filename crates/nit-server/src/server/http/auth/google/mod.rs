//! Google OAuth: `/auth/google/login` sends the browser to Google,
//! `/auth/google/callback` takes it back, checks what Google said, and
//! mints the session.
//!
//! `next` and a random nonce ride through Google in the OAuth `state`
//! parameter. The nonce is also set as a short-lived cookie when the flow
//! starts, and the callback requires the two to match — so a callback URL
//! someone else crafted (a login CSRF) is refused.

mod callback;
mod login;

use axum::routing::get;
use axum::Router;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

use crate::state::AppState;

/// The cookie holding the nonce for the flow in progress.
const STATE_COOKIE: &str = "oauth_state";
/// It only needs to outlive one trip to Google.
const STATE_MAX_AGE_SECS: i64 = 600;
/// It is only ever read by the callback.
const STATE_COOKIE_PATH: &str = "/auth/google";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", get(login::handler))
        .route("/callback", get(callback::handler))
}

/// `<nonce>.<base64url(next)>` — the OAuth `state` value.
fn encode_state(nonce: &str, next: &str) -> String {
    format!("{nonce}.{}", URL_SAFE_NO_PAD.encode(next))
}

/// The nonce and `next` out of a `state` value.
fn decode_state(state: &str) -> Option<(&str, String)> {
    let (nonce, next) = state.split_once('.')?;
    let next = String::from_utf8(URL_SAFE_NO_PAD.decode(next).ok()?).ok()?;
    Some((nonce, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_survives_the_trip_through_state() {
        let state = encode_state("abc123", "/auth/device?code=XYZ-1");
        assert_eq!(
            decode_state(&state),
            Some(("abc123", "/auth/device?code=XYZ-1".to_string()))
        );
    }

    #[test]
    fn a_state_that_is_not_ours_decodes_to_nothing() {
        assert_eq!(decode_state("no-dot"), None);
        assert_eq!(decode_state("nonce.!!!"), None);
    }
}
