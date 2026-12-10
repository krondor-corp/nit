//! Requests from a browser are taken only from the daemon's own pages.
//!
//! The socket is the boundary: what reaches it is the account. A browser
//! reaches it only through a forward to a port on loopback (`nit web`, or
//! `rex forward`), and there any page it has open could post to that
//! port, or have its own name resolve to it. So a request that says it is
//! from a browser (`Origin`, `Sec-Fetch-Site`) is answered only when it
//! is addressed to a loopback name and comes from the page it is sent
//! to. The CLI, the hooks and the MCP bridge send neither header.

use axum::extract::Request;
use axum::http::header::{HOST, ORIGIN};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

const SEC_FETCH_SITE: &str = "sec-fetch-site";

pub async fn same_origin(request: Request, next: Next) -> Response {
    match refusal(request.headers()) {
        Some(why) => (StatusCode::FORBIDDEN, why).into_response(),
        None => next.run(request).await,
    }
}

/// Why a request is refused, if it is.
fn refusal(headers: &HeaderMap) -> Option<&'static str> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let origin = text(ORIGIN.as_str());
    let site = text(SEC_FETCH_SITE);
    if origin.is_none() && site.is_none() {
        return None;
    }
    let host = text(HOST.as_str()).unwrap_or_default();
    if !loopback(host) {
        return Some("a browser reaches nit only at a loopback address\n");
    }
    // A page of this origin, or a link opened by hand.
    if site.is_some_and(|site| site != "same-origin" && site != "none") {
        return Some("only nit's own pages may call nit\n");
    }
    if origin.is_some_and(|origin| origin != format!("http://{host}")) {
        return Some("only nit's own pages may call nit\n");
    }
    None
}

/// `localhost`, `127.0.0.1` or `[::1]`, with any port.
fn loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn a_program_on_the_socket_is_not_asked_where_it_is_from() {
        assert_eq!(refusal(&headers(&[("host", "nit")])), None);
    }

    #[test]
    fn nit_s_own_page_on_a_loopback_port_is_answered() {
        for host in ["localhost:4180", "127.0.0.1:4180", "[::1]:4180"] {
            let origin = format!("http://{host}");
            let page = headers(&[
                ("host", host),
                ("origin", &origin),
                ("sec-fetch-site", "same-origin"),
            ]);
            assert_eq!(refusal(&page), None, "{host}");
        }
        let typed = headers(&[("host", "localhost:4180"), ("sec-fetch-site", "none")]);
        assert_eq!(refusal(&typed), None);
    }

    #[test]
    fn another_site_s_page_posting_to_the_port_is_refused() {
        let forged = headers(&[
            ("host", "localhost:4180"),
            ("origin", "https://evil.example"),
            ("sec-fetch-site", "cross-site"),
        ]);
        assert!(refusal(&forged).is_some());
        // Without fetch metadata, its origin gives it away.
        let older = headers(&[
            ("host", "localhost:4180"),
            ("origin", "https://evil.example"),
        ]);
        assert!(refusal(&older).is_some());
    }

    #[test]
    fn a_name_rebound_to_the_port_is_refused() {
        let rebound = headers(&[
            ("host", "evil.example:4180"),
            ("origin", "http://evil.example:4180"),
            ("sec-fetch-site", "same-origin"),
        ]);
        assert!(refusal(&rebound).is_some());
    }
}
