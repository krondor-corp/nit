//! The whole path a person and their CLI take, through the real router:
//! sign in, approve a device, and use the key it gets over `/rpc` and
//! `/mcp`. Needs the dev-trust provider, so `--features dev-login`.

#![cfg(feature = "dev-login")]

mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::{Reply, Server, SESSION};
use nit_server::config::AuthProvider;

async fn server() -> Server {
    Server::with(vec![AuthProvider::DevTrust], &[]).await
}

/// Sign `email` in through the dev form; the session cookie to send back.
async fn sign_in(server: &Server, email: &str, next: &str) -> (String, Reply) {
    let reply = server
        .form("/auth/dev/login", &[("email", email), ("next", next)], None)
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.body);
    let cookie = reply.cookie(SESSION).expect("a session cookie");
    (cookie, reply)
}

/// Start a device login from a machine calling itself `client`.
async fn device_code(server: &Server, client: &str) -> (String, String) {
    let grant = server
        .post("/auth/device/code", json!({ "client": client }), &[])
        .await
        .json();
    (
        grant["device_code"].as_str().unwrap().to_string(),
        grant["user_code"].as_str().unwrap().to_string(),
    )
}

async fn poll(server: &Server, device_code: &str) -> Value {
    server
        .post(
            "/auth/device/token",
            json!({ "device_code": device_code }),
            &[],
        )
        .await
        .json()
}

/// Ada's laptop, logged in: its API key.
async fn logged_in_key(server: &Server) -> String {
    let (cookie, _) = sign_in(server, "ada@example.com", "/").await;
    let (device, code) = device_code(server, "laptop").await;
    let approved = server
        .form(
            "/auth/device/approve",
            &[("user_code", &code), ("workspace", "ada")],
            Some(&cookie),
        )
        .await;
    assert!(
        approved.body.contains("Device authorized"),
        "{}",
        approved.body
    );
    poll(server, &device).await["api_key"]
        .as_str()
        .expect("an api key")
        .to_string()
}

#[tokio::test]
async fn nit_login_end_to_end() {
    let server = server().await;

    // The CLI asks for a code.
    let grant = server
        .post("/auth/device/code", json!({ "client": "laptop" }), &[])
        .await
        .json();
    let device = grant["device_code"].as_str().unwrap();
    let code = grant["user_code"].as_str().unwrap();
    let link = grant["verification_uri_complete"].as_str().unwrap();
    assert_eq!(
        link,
        format!("http://127.0.0.1:7410/auth/device?code={code}")
    );
    assert_eq!(
        poll(&server, device).await["status"],
        "authorization_pending"
    );

    // The browser opens the link signed out: off to the chooser, and back.
    let page = format!("/auth/device?code={code}");
    let bounced = server.get(&page, None).await;
    assert_eq!(bounced.status, StatusCode::SEE_OTHER);
    let chooser = bounced.location.clone().unwrap();
    assert_eq!(
        chooser,
        format!("/auth/login?next={}", urlencoding::encode(&page))
    );
    let chooser_page = server.get(&chooser, None).await;
    assert!(
        chooser_page.body.contains("Dev login"),
        "{}",
        chooser_page.body
    );

    // Signing in returns to the approval page.
    let (cookie, signed_in) = sign_in(&server, "ada@example.com", &page).await;
    assert_eq!(signed_in.location.as_deref(), Some(page.as_str()));

    // It names the device and offers Ada's personal workspace.
    let approval = server.get(&page, Some(&cookie)).await;
    assert_eq!(approval.status, StatusCode::OK);
    assert!(approval.body.contains("laptop"), "{}", approval.body);
    assert!(
        approval.body.contains(r#"<option value="ada""#),
        "{}",
        approval.body
    );

    // Approving mints the key; the CLI collects it once.
    let approved = server
        .form(
            "/auth/device/approve",
            &[("user_code", code), ("workspace", "ada")],
            Some(&cookie),
        )
        .await;
    assert!(
        approved.body.contains("Device authorized"),
        "{}",
        approved.body
    );
    let collected = poll(&server, device).await;
    assert_eq!(collected["status"], "approved");
    let key = collected["api_key"].as_str().unwrap();
    assert!(key.starts_with("nit_"));
    assert_eq!(poll(&server, device).await["status"], "expired");

    // And the key is Ada, in her workspace.
    let me = server.rpc("/rpc", key, "whoami", json!({})).await.json();
    let me = &me["result"];
    assert_eq!(me["email"], "ada@example.com");
    assert_eq!(me["via"], "api_key");
    assert_eq!(me["api_key"], "nit cli on laptop");
    assert_eq!(me["workspace"], "ada");
    assert_eq!(me["workspaces"][0]["role"], "owner");
}

#[tokio::test]
async fn the_api_answers_strangers_with_a_401_not_a_login_page() {
    let server = server().await;
    for path in ["/rpc", "/mcp"] {
        let reply = server
            .post(path, json!({ "id": 1, "method": "whoami" }), &[])
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(
            reply.www_authenticate.as_deref(),
            Some(r#"Bearer realm="nit""#)
        );
        assert_eq!(reply.location, None);
    }
    let forged = server
        .rpc("/rpc", "nit_not-a-real-key", "whoami", json!({}))
        .await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rpc_serves_every_procedure_and_names_what_it_lacks() {
    let server = server().await;
    let key = logged_in_key(&server).await;

    let info = server
        .rpc("/rpc", &key, "server_info", json!({}))
        .await
        .json();
    assert_eq!(info["result"]["name"], "nit");
    assert_eq!(
        info["result"]["procedures"],
        json!(["server_info", "whoami"])
    );

    // Absent params are fine for a procedure that takes none.
    let bare = server
        .post(
            "/rpc",
            json!({ "id": 7, "method": "whoami" }),
            &[("authorization", &format!("Bearer {key}"))],
        )
        .await
        .json();
    assert_eq!(bare["id"], 7);
    assert_eq!(bare["result"]["email"], "ada@example.com");

    let missing = server.rpc("/rpc", &key, "nope", json!({})).await.json();
    assert_eq!(missing["error"]["code"], -32601);
}

#[tokio::test]
async fn mcp_offers_the_catalogue_as_tools() {
    let server = server().await;
    let key = logged_in_key(&server).await;

    let init = server
        .rpc("/mcp", &key, "initialize", json!({}))
        .await
        .json();
    assert_eq!(init["result"]["serverInfo"]["name"], "nit");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // A notification is acknowledged, not answered.
    let note = server
        .post(
            "/mcp",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            &[("authorization", &format!("Bearer {key}"))],
        )
        .await;
    assert_eq!(note.status, StatusCode::ACCEPTED);
    assert_eq!(note.body, "");

    let list = server
        .rpc("/mcp", &key, "tools/list", json!({}))
        .await
        .json();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["server_info", "whoami"]);
    assert!(list["result"]["tools"][1]["inputSchema"].is_object());
    assert!(list["result"]["tools"][1]["outputSchema"].is_object());

    let call = server
        .rpc(
            "/mcp",
            &key,
            "tools/call",
            json!({ "name": "whoami", "arguments": {} }),
        )
        .await
        .json();
    let result = &call["result"];
    assert_eq!(result["isError"], false);
    assert_eq!(result["structuredContent"]["email"], "ada@example.com");
    // The text block is the same result, for agents that only read text.
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["workspace"], "ada");

    let unknown = server
        .rpc("/mcp", &key, "tools/call", json!({ "name": "nope" }))
        .await
        .json();
    assert_eq!(unknown["error"]["code"], -32602);
}

#[tokio::test]
async fn a_browser_session_can_call_rpc_and_name_its_workspace() {
    let server = server().await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    let whoami = json!({ "id": 1, "method": "whoami" });

    let me = server
        .post("/rpc", whoami.clone(), &[("cookie", &cookie)])
        .await
        .json();
    assert_eq!(me["result"]["via"], "session");
    assert_eq!(me["result"]["api_key"], Value::Null);

    let named = server
        .post(
            "/rpc",
            whoami.clone(),
            &[("cookie", &cookie), ("x-nit-workspace", "ada")],
        )
        .await;
    assert_eq!(named.status, StatusCode::OK);

    let not_mine = server
        .post(
            "/rpc",
            whoami,
            &[("cookie", &cookie), ("x-nit-workspace", "grace")],
        )
        .await;
    assert_eq!(not_mine.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_device_can_only_be_approved_into_your_own_workspace() {
    let server = server().await;
    // Grace exists, with her own workspace.
    sign_in(&server, "grace@example.com", "/").await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    let (device, code) = device_code(&server, "laptop").await;

    let refused = server
        .form(
            "/auth/device/approve",
            &[("user_code", &code), ("workspace", "grace")],
            Some(&cookie),
        )
        .await;
    assert!(
        refused.body.contains("Not your workspace"),
        "{}",
        refused.body
    );
    // Nothing was minted: the device is still waiting.
    assert_eq!(
        poll(&server, &device).await["status"],
        "authorization_pending"
    );
}

#[tokio::test]
async fn approving_needs_a_session_and_a_live_code() {
    let server = server().await;
    let (_, code) = device_code(&server, "laptop").await;

    // No session: a form post from nowhere is sent to sign in.
    let anonymous = server
        .form(
            "/auth/device/approve",
            &[("user_code", &code), ("workspace", "ada")],
            None,
        )
        .await;
    assert_eq!(anonymous.status, StatusCode::SEE_OTHER);

    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    let unknown = server
        .form(
            "/auth/device/approve",
            &[("user_code", "ZZZZ-ZZZZ"), ("workspace", "ada")],
            Some(&cookie),
        )
        .await;
    assert!(unknown.body.contains("Code not found"), "{}", unknown.body);
}

#[tokio::test]
async fn signing_in_twice_is_one_account_and_one_workspace() {
    let server = server().await;
    sign_in(&server, "ada@example.com", "/").await;
    let (cookie, _) = sign_in(&server, "Ada@Example.com ", "/").await;
    let me = server
        .post(
            "/rpc",
            json!({ "id": 1, "method": "whoami" }),
            &[("cookie", &cookie)],
        )
        .await
        .json();
    assert_eq!(me["result"]["email"], "ada@example.com");
    assert_eq!(me["result"]["workspaces"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn signing_out_drops_the_session() {
    let server = server().await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    assert_eq!(server.get("/", Some(&cookie)).await.status, StatusCode::OK);

    let out = server.form("/auth/logout", &[], Some(&cookie)).await;
    assert_eq!(out.location.as_deref(), Some("/auth/login"));
    let cleared = out.cookie(SESSION).unwrap();
    assert_eq!(cleared, format!("{SESSION}="));
    assert!(out.set_cookies[0].contains("Max-Age=0"));
}

#[tokio::test]
async fn a_next_that_leaves_the_server_lands_home_instead() {
    let server = server().await;
    let (_, reply) = sign_in(&server, "ada@example.com", "https://evil.example.com").await;
    assert_eq!(reply.location.as_deref(), Some("/"));
}

#[tokio::test]
async fn the_server_reports_its_health() {
    let server = server().await;
    let health = server.get("/_status/healthz", None).await;
    assert_eq!(
        (health.status, health.body.as_str()),
        (StatusCode::OK, "ok")
    );
}
