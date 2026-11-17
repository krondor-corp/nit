//! `POST /auth/logout` — drop the session cookie and go to the chooser.
//! A POST, so a link or an image on another site can't sign you out.

use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Redirect, Response};

use super::{set_cookie, LOGIN_PATH};
use crate::state::AppState;

pub async fn handler(State(state): State<AppState>) -> Response {
    let cleared = set_cookie(
        &state.auth.session_cookie(),
        "",
        "/",
        0,
        state.auth.is_https(),
    );
    ([(SET_COOKIE, cleared)], Redirect::to(LOGIN_PATH)).into_response()
}
