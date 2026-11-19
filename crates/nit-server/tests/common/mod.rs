//! A server in a test: the real router over a private in-memory database.

#![allow(dead_code)]

use axum::body::Body;
use axum::http::header::{
    AUTHORIZATION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE,
};
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use nit_server::admin;
use nit_server::db::Database;
use nit_server::server::http;
use nit_server::state::AppState;
use nit_server::workspaces::Workspace;

pub struct Server {
    pub state: AppState,
    router: Router,
}

/// What came back: the status, the headers that matter, the body.
pub struct Reply {
    pub status: StatusCode,
    pub location: Option<String>,
    pub www_authenticate: Option<String>,
    pub content_type: Option<String>,
    pub content_security_policy: Option<String>,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not json ({e}): {}", self.body))
    }
}

impl Server {
    pub async fn new() -> Self {
        let db = Database::in_memory().await.unwrap();
        let state = AppState::new("127.0.0.1:7410".parse().unwrap(), db);
        Self {
            router: http::router(state.clone()),
            state,
        }
    }

    /// What the operator does: a key called `name` in `workspace`, which
    /// is made if it isn't there yet. The token.
    pub async fn key(&self, workspace: &str, name: &str) -> String {
        let db = &self.state.db;
        if Workspace::find_by_slug(workspace, db)
            .await
            .unwrap()
            .is_none()
        {
            Workspace::create(workspace, None, db).await.unwrap();
        }
        let (_, token) = admin::create_key(db, workspace, name).await.unwrap();
        token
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
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            location,
            www_authenticate,
            content_type,
            content_security_policy,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    /// A plain GET.
    pub async fn get(&self, path: &str) -> Reply {
        self.send(Request::get(path).body(Body::empty()).unwrap())
            .await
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
