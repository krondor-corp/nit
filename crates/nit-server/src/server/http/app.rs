//! The web app (`crates/nit-web`), built into the daemon.
//!
//! Trunk builds it into `crates/nit-web/dist`, embedded here. A file the
//! build made is served as itself; any other path is the app's
//! `index.html`, so the app owns its page URLs. A debug build reads the
//! folder from disk on each request (rust-embed's way), so `make web`
//! shows without rebuilding the daemon.
//!
//! It is reached only as the socket is: through `nit web`, which checks
//! its token, or a forward of the socket. [`super::origin`] keeps other
//! sites' pages from calling it.

use axum::extract::OriginalUri;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rust_embed::RustEmbed;
use sha2::{Digest, Sha256};

#[derive(RustEmbed)]
#[folder = "../nit-web/dist/"]
struct Dist;

const NOT_BUILT: &str =
    "The web app is not built into this nit: `make web`, then build nit again.\n";

/// Any GET that is not the API: a file of the app, else the app.
pub async fn serve(OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file = match path {
        "" | "index.html" => None,
        path => Dist::get(path).map(|file| (path, file)),
    };
    let mut response = match file {
        Some((path, file)) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            ([(CONTENT_TYPE, mime.as_ref())], file.data.into_owned()).into_response()
        }
        None => match Dist::get("index.html") {
            Some(index) => (
                [(CONTENT_TYPE, "text/html; charset=utf-8")],
                index.data.into_owned(),
            )
                .into_response(),
            None => (StatusCode::SERVICE_UNAVAILABLE, NOT_BUILT).into_response(),
        },
    };
    if let Ok(value) = HeaderValue::from_str(&csp()) {
        response
            .headers_mut()
            .insert(CONTENT_SECURITY_POLICY, value);
    }
    response
}

/// The Content Security Policy for the app's responses.
///
/// Its scripts come only from the daemon: `'wasm-unsafe-eval'` lets the
/// bundle compile its wasm, and Trunk's inline loader is allowed by its
/// hash, never `'unsafe-inline'`. Worked out per response from the
/// `index.html` served now, which a debug build reads from disk.
fn csp() -> String {
    let index = Dist::get("index.html")
        .map(|file| String::from_utf8_lossy(&file.data).into_owned())
        .unwrap_or_default();
    policy(&index)
}

/// The policy for an app whose `index.html` is `index`.
fn policy(index: &str) -> String {
    let hashes: String = inline_scripts(index)
        .map(|script| format!(" 'sha256-{}'", STANDARD.encode(Sha256::digest(script))))
        .collect();
    format!(
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'{hashes}; style-src 'self'; \
         connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; \
         form-action 'none'"
    )
}

/// The bodies of `<script>` elements without a `src`, exactly as
/// written: what a CSP hash covers.
fn inline_scripts(html: &str) -> impl Iterator<Item = &str> {
    html.split("<script").skip(1).filter_map(|rest| {
        let (open, after) = rest.split_once('>')?;
        if open.contains("src=") {
            return None;
        }
        after.split_once("</script>").map(|(body, _)| body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_runs_by_its_hash_and_nothing_inline_runs_otherwise() {
        let html =
            r#"<head><script src="/app.js"></script><script type="module">init()</script></head>"#;
        let scripts: Vec<&str> = inline_scripts(html).collect();
        assert_eq!(scripts, ["init()"]);

        let csp = policy(html);
        let hash = STANDARD.encode(Sha256::digest("init()"));
        assert!(csp.contains(&format!("'sha256-{hash}'")), "{csp}");
        assert!(!csp.contains("unsafe-inline"));
        assert!(csp.contains("'wasm-unsafe-eval'"));
    }

    #[test]
    fn a_page_without_inline_scripts_allows_no_hashes() {
        assert!(!policy("<html></html>").contains("sha256"));
    }
}
