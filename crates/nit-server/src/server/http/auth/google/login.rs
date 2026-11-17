//! `GET /auth/google/login` — send the browser to Google's consent screen.

use axum::extract::{Query, State};
use axum::http::header::SET_COOKIE;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use rand::RngCore;
use serde::Deserialize;

use super::{encode_state, STATE_COOKIE, STATE_COOKIE_PATH, STATE_MAX_AGE_SECS};
use crate::server::http::auth::{return_to, set_cookie};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct LoginQuery {
    next: Option<String>,
}

pub async fn handler(State(state): State<AppState>, Query(query): Query<LoginQuery>) -> Response {
    let Some(google) = state.auth.google() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let next = return_to::sanitize(query.next.as_deref());

    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    let nonce: String = bytes.iter().map(|b| format!("{b:02x}")).collect();

    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?\
         client_id={}&redirect_uri={}&response_type=code&\
         scope=openid%20email%20profile&state={}",
        urlencoding::encode(&google.client_id),
        urlencoding::encode(&state.auth.callback_url()),
        urlencoding::encode(&encode_state(&nonce, next)),
    );
    let cookie = set_cookie(
        STATE_COOKIE,
        &nonce,
        STATE_COOKIE_PATH,
        STATE_MAX_AGE_SECS,
        state.auth.is_https(),
    );
    ([(SET_COOKIE, cookie)], Redirect::to(&url)).into_response()
}
