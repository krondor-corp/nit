//! Device login for the `nit` CLI, after OAuth 2.0 device authorization
//! (RFC 8628).
//!
//! 1. The CLI `POST /auth/device/code` → `{device_code, user_code,
//!    verification_uri_complete, …}`.
//! 2. The user opens that link in a browser, signs in if needed (through
//!    the chooser, coming back here), picks a workspace and approves. The
//!    server mints an API key for that user in that workspace and attaches
//!    it to the grant.
//! 3. The CLI polls `POST /auth/device/token` with the device code and
//!    collects the key, once.
//!
//! The approve form is a same-origin POST; the `SameSite=Lax` session
//! cookie keeps another site from submitting it for you.

mod store;

pub use store::DeviceStore;

use askama::Template;
use axum::extract::{Form, Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::RequireUser;
use crate::auth::ApiKey;
use crate::state::AppState;
use crate::workspaces::Membership;
use store::{PollResult, POLL_INTERVAL_SECS, TTL_SECS};

/// The longest a device's own name may be in a key's name.
const CLIENT_NAME_MAX: usize = 64;

#[derive(Deserialize, Default)]
pub struct CodeRequest {
    /// What the device calls itself (its hostname): names the key.
    #[serde(default)]
    client: Option<String>,
}

/// `POST /auth/device/code` — start a device grant. Unauthenticated.
pub async fn request_code(
    State(state): State<AppState>,
    body: Option<Json<CodeRequest>>,
) -> Json<Value> {
    let client = body
        .and_then(|Json(req)| req.client)
        .map(|c| clean_client_name(&c))
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "unknown device".to_string());
    let (device_code, user_code) = state.device.create(&client);
    let base = state.auth.base_url();
    Json(json!({
        "device_code": device_code,
        "user_code": user_code,
        "verification_uri": format!("{base}/auth/device"),
        "verification_uri_complete": format!("{base}/auth/device?code={user_code}"),
        "expires_in": TTL_SECS,
        "interval": POLL_INTERVAL_SECS,
    }))
}

#[derive(Deserialize)]
pub struct CodeQuery {
    code: Option<String>,
}

/// `templates/auth/device.html`: confirm the code, pick a workspace.
#[derive(Template)]
#[template(path = "auth/device.html")]
struct DevicePage {
    heading: &'static str,
    code: String,
    email: String,
    /// The device waiting on `code`, when the code is a live one.
    client: Option<String>,
    workspaces: Vec<WorkspaceOption>,
}

struct WorkspaceOption {
    slug: String,
    name: String,
}

/// `templates/auth/result.html`: how an approval went.
#[derive(Template)]
#[template(path = "auth/result.html")]
struct ResultPage {
    heading: &'static str,
    message: String,
}

fn result(heading: &'static str, message: impl Into<String>) -> Response {
    ResultPage {
        heading,
        message: message.into(),
    }
    .into_response()
}

/// `GET /auth/device?code=…` — the browser approval page. Needs a session;
/// a signed-out visitor goes through the chooser and comes back.
pub async fn page(
    RequireUser(user): RequireUser,
    State(state): State<AppState>,
    Query(query): Query<CodeQuery>,
) -> Response {
    let code = query.code.unwrap_or_default();
    let workspaces = match Membership::for_user(user.id(), &state.db).await {
        Ok(memberships) => memberships
            .into_iter()
            .map(|m| WorkspaceOption {
                slug: m.workspace.slug().to_string(),
                name: m.workspace.name().to_string(),
            })
            .collect(),
        Err(e) => {
            tracing::error!("workspace lookup failed: {e}");
            return result("Error", "Could not read your workspaces. Try again.");
        }
    };
    DevicePage {
        heading: "Authorize a device",
        client: state.device.client(&code),
        code,
        email: user.email().to_string(),
        workspaces,
    }
    .into_response()
}

#[derive(Deserialize)]
pub struct ApproveForm {
    user_code: String,
    /// The slug of the workspace the device's key acts in.
    workspace: String,
}

/// `POST /auth/device/approve` — mint an API key for the signed-in user in
/// the chosen workspace, and attach it to the grant.
pub async fn approve(
    RequireUser(user): RequireUser,
    State(state): State<AppState>,
    Form(form): Form<ApproveForm>,
) -> Response {
    let Some(client) = state.device.client(&form.user_code) else {
        return result(
            "Code not found",
            "That code is unknown, already used, or expired. Run `nit login` again for a fresh one.",
        );
    };
    let membership = match Membership::for_user(user.id(), &state.db).await {
        Ok(memberships) => memberships
            .into_iter()
            .find(|m| m.workspace.slug() == form.workspace),
        Err(e) => {
            tracing::error!("workspace lookup failed: {e}");
            return result("Error", "Could not read your workspaces. Try again.");
        }
    };
    let Some(membership) = membership else {
        return result("Not your workspace", "You don't belong to that workspace.");
    };

    let name = format!("nit cli on {client}");
    let token = match ApiKey::mint(&state.db, user.id(), membership.workspace.id(), &name).await {
        Ok((_, token)) => token,
        Err(e) => {
            tracing::error!("could not mint an api key: {e}");
            return result("Error", "Could not create a key for the device. Try again.");
        }
    };
    if !state.device.approve(&form.user_code, token) {
        return result(
            "Code not found",
            "That code expired just now. Run `nit login` again for a fresh one.",
        );
    }
    tracing::info!(
        email = user.email(),
        workspace = membership.workspace.slug(),
        device = %client,
        "device login approved"
    );
    result(
        "Device authorized",
        format!(
            "{client} is signed in to {}. Go back to your terminal.",
            membership.workspace.name()
        ),
    )
}

#[derive(Deserialize)]
pub struct TokenRequest {
    device_code: String,
}

/// `POST /auth/device/token` — the CLI polls here. Unauthenticated: the
/// device code is the secret.
pub async fn poll_token(
    State(state): State<AppState>,
    Json(req): Json<TokenRequest>,
) -> Json<Value> {
    match state.device.poll(&req.device_code) {
        PollResult::Pending => Json(json!({ "status": "authorization_pending" })),
        PollResult::Approved(token) => Json(json!({ "status": "approved", "api_key": token })),
        PollResult::Expired => Json(json!({ "status": "expired" })),
    }
}

/// A device's own name, made safe to keep: no control characters, bounded.
fn clean_client_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(CLIENT_NAME_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_name_is_bounded_and_printable() {
        assert_eq!(clean_client_name("  ada's laptop\n"), "ada's laptop");
        assert_eq!(clean_client_name(&"x".repeat(500)).len(), CLIENT_NAME_MAX);
        assert_eq!(clean_client_name("\u{7}\u{1b}"), "");
    }

    #[test]
    fn the_approval_page_escapes_what_the_device_called_itself() {
        let html = DevicePage {
            heading: "Authorize a device",
            code: "ABCD-EFGH".into(),
            email: "ada@example.com".into(),
            client: Some("<script>alert(1)</script>".into()),
            workspaces: vec![WorkspaceOption {
                slug: "ada".into(),
                name: "Ada".into(),
            }],
        }
        .render()
        .unwrap();
        assert!(!html.contains("<script>alert"), "{html}");
        assert!(html.contains(r#"value="ABCD-EFGH""#), "{html}");
        assert!(html.contains(r#"<option value="ada""#), "{html}");
    }
}
