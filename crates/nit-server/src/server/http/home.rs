//! `GET /` — who you're signed in as, and how to connect. A placeholder
//! until the web client exists (see ROADMAP.md).

use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Response};

use super::auth::RequireUser;
use crate::state::AppState;
use crate::workspaces::Membership;

/// `templates/auth/home.html`.
#[derive(Template)]
#[template(path = "auth/home.html")]
struct HomePage {
    heading: &'static str,
    email: String,
    host: String,
    workspaces: Vec<String>,
}

pub async fn handler(RequireUser(user): RequireUser, State(state): State<AppState>) -> Response {
    let workspaces = Membership::for_user(user.id(), &state.db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|m| format!("{} ({})", m.workspace.name(), m.workspace.slug()))
        .collect();
    HomePage {
        heading: "nit",
        email: user.email().to_string(),
        host: state.auth.base_url().to_string(),
        workspaces,
    }
    .into_response()
}
