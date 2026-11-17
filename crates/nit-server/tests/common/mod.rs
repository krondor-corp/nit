//! A server in a test: the real router over a private in-memory database.

#![allow(dead_code)]

use axum::body::Body;
use axum::http::header::{
    ACCEPT, AUTHORIZATION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE,
    WWW_AUTHENTICATE,
};
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use nit_server::config::{AuthConfig, AuthProvider};
use nit_server::db::Database;
use nit_server::server::http;
use nit_server::state::AppState;

pub const HOST: &str = "http://127.0.0.1:7410";
/// The session cookie's name on that host (see `session_cookie_name`).
pub const SESSION: &str = "session-7410";

pub struct Server {
    pub state: AppState,
    router: Router,
}

/// What came back: the status, the headers that matter, the body.
pub struct Reply {
    pub status: StatusCode,
    pub location: Option<String>,
    pub set_cookies: Vec<String>,
    pub www_authenticate: Option<String>,
    pub content_type: Option<String>,
    pub content_security_policy: Option<String>,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not json ({e}): {}", self.body))
    }

    /// The `name=value` of the cookie `name` this reply set.
    pub fn cookie(&self, name: &str) -> Option<String> {
        self.set_cookies
            .iter()
            .filter_map(|c| c.split(';').next())
            .find(|c| c.starts_with(&format!("{name}=")))
            .map(str::to_string)
    }
}

impl Server {
    pub async fn with(providers: Vec<AuthProvider>, admin_emails: &[&str]) -> Self {
        let auth = AuthConfig {
            host_name: HOST.to_string(),
            providers,
            admin_emails: admin_emails.iter().map(|e| e.to_string()).collect(),
            service_secret: "test-secret".to_string(),
        };
        let db = Database::in_memory().await.unwrap();
        let state = AppState::with_auth(auth, "127.0.0.1:7410".parse().unwrap(), db);
        Self {
            router: http::router(state.clone()),
            state,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response: Response<_> = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let location = header(LOCATION);
        let www_authenticate = header(WWW_AUTHENTICATE);
        let content_type = header(CONTENT_TYPE);
        let content_security_policy = header(CONTENT_SECURITY_POLICY);
        let set_cookies = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(str::to_string)
            .collect();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            location,
            set_cookies,
            www_authenticate,
            content_type,
            content_security_policy,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    /// A browser asking for a page.
    pub async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut request = Request::get(path).header(ACCEPT, "text/html");
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    /// A browser submitting a form.
    pub async fn form(&self, path: &str, fields: &[(&str, &str)], cookie: Option<&str>) -> Reply {
        let body = fields
            .iter()
            .map(|(k, v)| format!("{k}={}", urlencoding::encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let mut request = Request::post(path)
            .header(ACCEPT, "text/html")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        self.send(request.body(Body::from(body)).unwrap()).await
    }

    /// A program posting JSON, with whatever headers it sends.
    pub async fn post(&self, path: &str, body: Value, headers: &[(&str, &str)]) -> Reply {
        let mut request = Request::post(path).header(CONTENT_TYPE, "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request.body(Body::from(body.to_string())).unwrap())
            .await
    }

    /// One JSON-RPC call to `path` with a bearer key.
    pub async fn rpc(&self, path: &str, key: &str, method: &str, params: Value) -> Reply {
        self.post(
            path,
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
            &[(AUTHORIZATION.as_str(), &format!("Bearer {key}"))],
        )
        .await
    }
}
