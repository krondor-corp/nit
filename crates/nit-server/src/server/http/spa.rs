//! Serves the web client (the Yew app in `web/`, built into `web/dist`
//! and embedded) at the site root.
//!
//! Asset paths — the hashed `.js`, `.wasm` and `.css` Trunk emits —
//! resolve to embedded files and are public. Any other path falls through
//! to `index.html`, so the client's router handles it, but only for a
//! signed-in user: an anonymous visitor is sent to the sign-in chooser and
//! comes back to the page they asked for. Sign-in itself stays out of the
//! wasm app.
//!
//! Mounted as the router's fallback, after `/rpc`, `/mcp`, `/auth` and
//! `/_status`, so only unmatched paths reach it.
//!
//! In a debug build `rust_embed` reads `web/dist` from disk on each
//! request, so rebuilding the client needs no server rebuild.

use axum::extract::OriginalUri;
use axum::http::header::CONTENT_TYPE;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use rust_embed::RustEmbed;

use super::auth::{return_to, OptionalUser};
use crate::auth::User;

#[derive(RustEmbed)]
#[folder = "web/dist/"]
struct Spa;

/// Path prefixes that belong to the server. Something unmatched under one
/// of these is a 404, never the app: a login provider that is switched
/// off must not look like a page, and an API client must not get HTML.
const RESERVED: &[&str] = &["auth", "rpc", "mcp", "_status"];

fn is_reserved(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("");
    RESERVED.contains(&first)
}

/// What a server whose client was never built says, in place of the app.
const NOT_BUILT: &str = "The web client isn't built. Run `make web`, then reload.";

fn index() -> Response {
    match Spa::get("index.html") {
        Some(file) => (
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            file.data.into_owned(),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, NOT_BUILT).into_response(),
    }
}

/// `index.html` for a signed-in user; the chooser for anyone else.
fn gated_index(user: Option<User>, uri: &Uri) -> Response {
    match user {
        Some(_) => index(),
        None => {
            let here = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
            Redirect::to(&return_to::login_url(here)).into_response()
        }
    }
}

fn asset(path: &str) -> Option<Response> {
    Spa::get(path).map(|file| {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        ([(CONTENT_TYPE, mime.as_ref())], file.data.into_owned()).into_response()
    })
}

/// `GET /` → the app (gated).
pub async fn root(OptionalUser(user): OptionalUser, OriginalUri(uri): OriginalUri) -> Response {
    gated_index(user, &uri)
}

/// Everything unmatched: an embedded asset if the path names one, else
/// the (gated) app, so deep links and client routes work.
pub async fn fallback(OptionalUser(user): OptionalUser, OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if is_reserved(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // `index.html` is the app itself, not a public asset.
    if !path.is_empty() && path != "index.html" {
        if let Some(file) = asset(path) {
            return file;
        }
    }
    gated_index(user, &uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_s_own_prefixes_are_never_the_app() {
        for path in [
            "auth/dev/login",
            "auth",
            "rpc/extra",
            "mcp/x",
            "_status/nope",
        ] {
            assert!(is_reserved(path), "{path}");
        }
        // A client route that merely starts with the same letters is fine.
        for path in ["docs/auth.md", "authors", "settings", "rpcs", ""] {
            assert!(!is_reserved(path), "{path}");
        }
    }
}
