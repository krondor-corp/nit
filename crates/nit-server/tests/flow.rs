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
        json!([
            "doc_cat",
            "doc_edit",
            "doc_history",
            "doc_ls",
            "doc_rm",
            "doc_write",
            "server_info",
            "whoami"
        ])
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
    assert_eq!(
        names,
        [
            "doc_cat",
            "doc_edit",
            "doc_history",
            "doc_ls",
            "doc_rm",
            "doc_write",
            "server_info",
            "whoami"
        ]
    );
    // An agent picks a tool from its schema: the params and what each is
    // for come from the input struct and its doc comments.
    let write = &list["result"]["tools"][5];
    assert_eq!(write["inputSchema"]["required"], json!(["content", "path"]));
    let expect = &write["inputSchema"]["properties"]["expect_version"];
    assert!(
        expect["description"].as_str().unwrap().contains("0 means"),
        "{expect}"
    );
    assert!(write["outputSchema"].is_object());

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

// ── Shared context ──────────────────────────────────────────────────

/// One procedure call over `/rpc` with `key`.
async fn call(server: &Server, key: &str, method: &str, params: Value) -> Value {
    server.rpc("/rpc", key, method, params).await.json()
}

/// One tool call over `/mcp` with `key`.
async fn tool(server: &Server, key: &str, name: &str, arguments: Value) -> Value {
    server
        .rpc(
            "/mcp",
            key,
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await
        .json()
}

#[tokio::test]
async fn a_document_is_written_read_edited_and_its_history_kept() {
    let server = server().await;
    let key = logged_in_key(&server).await;

    let created = call(
        &server,
        &key,
        "doc_write",
        json!({ "path": "skills/errors.md", "content": "Use anyhow.", "tags": ["skill", "lang/rust"] }),
    )
    .await;
    assert_eq!(
        created["result"],
        json!({ "path": "skills/errors.md", "version": 1, "changed": true, "created": true })
    );

    let listed = call(&server, &key, "doc_ls", json!({ "tags": ["skill"] })).await;
    let doc = &listed["result"]["documents"][0];
    assert_eq!(doc["path"], "skills/errors.md");
    assert_eq!(doc["tags"], json!(["lang/rust", "skill"]));
    assert_eq!(doc["size"], 11);

    let edited = call(
        &server,
        &key,
        "doc_edit",
        json!({ "path": "skills/errors.md", "old": "anyhow", "new": "thiserror", "expect_version": 1 }),
    )
    .await;
    assert_eq!(edited["result"]["version"], 2);

    let read = call(
        &server,
        &key,
        "doc_cat",
        json!({ "path": "skills/errors.md" }),
    )
    .await;
    assert_eq!(read["result"]["content"], "Use thiserror.");
    assert_eq!(read["result"]["version"], 2);
    let old = call(
        &server,
        &key,
        "doc_cat",
        json!({ "path": "skills/errors.md", "version": 1 }),
    )
    .await;
    assert_eq!(old["result"]["content"], "Use anyhow.");

    call(
        &server,
        &key,
        "doc_rm",
        json!({ "path": "skills/errors.md" }),
    )
    .await;
    let gone = call(
        &server,
        &key,
        "doc_cat",
        json!({ "path": "skills/errors.md" }),
    )
    .await;
    assert_eq!(gone["error"]["code"], -32000);

    let history = call(
        &server,
        &key,
        "doc_history",
        json!({ "path": "skills/errors.md" }),
    )
    .await;
    let versions = history["result"]["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 3);
    assert_eq!(versions[0]["deleted"], true);
    // Each change says who made it and through what.
    assert_eq!(versions[2]["author"], "ada@example.com");
    assert_eq!(versions[2]["via"], "nit cli on laptop");
}

#[tokio::test]
async fn a_stale_write_is_refused_and_a_bad_path_is_the_callers_mistake() {
    let server = server().await;
    let key = logged_in_key(&server).await;
    call(
        &server,
        &key,
        "doc_write",
        json!({ "path": "a.md", "content": "one" }),
    )
    .await;
    call(
        &server,
        &key,
        "doc_write",
        json!({ "path": "a.md", "content": "two" }),
    )
    .await;

    let stale = call(
        &server,
        &key,
        "doc_write",
        json!({ "path": "a.md", "content": "mine", "expect_version": 1 }),
    )
    .await;
    assert_eq!(stale["error"]["code"], -32000);
    assert!(
        stale["error"]["message"]
            .as_str()
            .unwrap()
            .contains("version 2, not 1"),
        "{stale}"
    );

    for bad in ["../etc/passwd", "/abs", "has space"] {
        let reply = call(&server, &key, "doc_cat", json!({ "path": bad })).await;
        assert_eq!(reply["error"]["code"], -32602, "{bad}");
    }
    let bad_tag = call(&server, &key, "doc_ls", json!({ "tags": ["Not A Tag"] })).await;
    assert_eq!(bad_tag["error"]["code"], -32602);
    let missing_field = call(&server, &key, "doc_write", json!({ "path": "a.md" })).await;
    assert_eq!(missing_field["error"]["code"], -32602);
}

#[tokio::test]
async fn an_agent_reads_a_refusal_as_a_tool_result_it_can_act_on() {
    let server = server().await;
    let key = logged_in_key(&server).await;

    let wrote = tool(
        &server,
        &key,
        "doc_write",
        json!({ "path": "skills/a.md", "content": "one" }),
    )
    .await;
    assert_eq!(wrote["result"]["isError"], false);
    assert_eq!(wrote["result"]["structuredContent"]["version"], 1);

    // A document that isn't there is not a protocol error: the agent gets
    // a result saying so.
    let missing = tool(
        &server,
        &key,
        "doc_cat",
        json!({ "path": "skills/nope.md" }),
    )
    .await;
    assert_eq!(missing["result"]["isError"], true);
    assert_eq!(
        missing["result"]["content"][0]["text"],
        "no document at skills/nope.md"
    );
    assert!(missing.get("error").is_none());

    // An ambiguous edit tells it how to fix the call.
    tool(
        &server,
        &key,
        "doc_write",
        json!({ "path": "skills/a.md", "content": "x and x" }),
    )
    .await;
    let twice = tool(
        &server,
        &key,
        "doc_edit",
        json!({ "path": "skills/a.md", "old": "x", "new": "y" }),
    )
    .await;
    assert_eq!(twice["result"]["isError"], true);
    assert!(
        twice["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("appears 2 times"),
        "{twice}"
    );
}

#[tokio::test]
async fn documents_belong_to_the_workspace_the_key_acts_in() {
    let server = server().await;
    let ada = logged_in_key(&server).await;

    // Grace, with a key in her own workspace.
    let (cookie, _) = sign_in(&server, "grace@example.com", "/").await;
    let (device, code) = device_code(&server, "desktop").await;
    server
        .form(
            "/auth/device/approve",
            &[("user_code", &code), ("workspace", "grace")],
            Some(&cookie),
        )
        .await;
    let grace = poll(&server, &device).await["api_key"]
        .as_str()
        .unwrap()
        .to_string();

    call(
        &server,
        &ada,
        "doc_write",
        json!({ "path": "plan.md", "content": "ada's" }),
    )
    .await;

    let listed = call(&server, &grace, "doc_ls", json!({})).await;
    assert_eq!(listed["result"]["documents"], json!([]));
    let read = call(&server, &grace, "doc_cat", json!({ "path": "plan.md" })).await;
    assert_eq!(read["error"]["code"], -32000);
}

#[tokio::test]
async fn a_change_from_the_browser_is_recorded_as_a_session() {
    let server = server().await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    server
        .post(
            "/rpc",
            json!({ "id": 1, "method": "doc_write", "params": { "path": "a.md", "content": "x" } }),
            &[("cookie", &cookie)],
        )
        .await;
    let history = server
        .post(
            "/rpc",
            json!({ "id": 1, "method": "doc_history", "params": { "path": "a.md" } }),
            &[("cookie", &cookie)],
        )
        .await
        .json();
    assert_eq!(history["result"]["versions"][0]["via"], "session");
}

// ── The web client ──────────────────────────────────────────────────

/// Whether `reply` is the app (or, where it was never built, the message
/// saying so) rather than a trip to sign in. The tests don't depend on a
/// Trunk build having been run.
fn is_the_app(reply: &Reply) -> bool {
    match reply.status {
        StatusCode::OK => reply
            .content_type
            .as_deref()
            .is_some_and(|t| t.starts_with("text/html")),
        StatusCode::NOT_FOUND => reply.body.contains("isn't built"),
        _ => false,
    }
}

#[tokio::test]
async fn the_app_is_only_served_to_someone_signed_in() {
    let server = server().await;

    // A stranger following a deep link signs in first, and comes back to it.
    let stranger = server.get("/docs/skills/errors.md", None).await;
    assert_eq!(stranger.status, StatusCode::SEE_OTHER);
    assert_eq!(
        stranger.location.as_deref(),
        Some("/auth/login?next=%2Fdocs%2Fskills%2Ferrors.md")
    );
    assert_eq!(
        server.get("/", None).await.location.as_deref(),
        Some("/auth/login")
    );
    // `index.html` is the app itself, not a public asset.
    assert_eq!(
        server.get("/index.html", None).await.status,
        StatusCode::SEE_OTHER
    );

    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    for path in [
        "/",
        "/docs",
        "/docs/skills/errors.md",
        "/settings",
        "/anything/else",
    ] {
        let reply = server.get(path, Some(&cookie)).await;
        assert!(
            is_the_app(&reply),
            "{path}: {} {}",
            reply.status,
            reply.body
        );
    }
}

#[tokio::test]
async fn the_app_s_routes_never_shadow_the_api() {
    let server = server().await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    // A GET on an API path is not the app: those routes are POST-only.
    for path in ["/rpc", "/mcp"] {
        let reply = server.get(path, Some(&cookie)).await;
        assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED, "{path}");
    }
    assert_eq!(
        server.get("/_status/healthz", None).await.status,
        StatusCode::OK
    );
    // Nothing unmatched under the server's own prefixes is the app.
    for path in ["/auth/nope", "/rpc/extra", "/mcp/extra", "/_status/nope"] {
        let reply = server.get(path, Some(&cookie)).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn every_response_carries_the_content_security_policy() {
    let server = server().await;
    let (cookie, _) = sign_in(&server, "ada@example.com", "/").await;
    for (path, cookie) in [
        ("/", Some(cookie.as_str())),
        ("/auth/login", None),
        ("/_status/healthz", None),
    ] {
        let policy = server
            .get(path, cookie)
            .await
            .content_security_policy
            .unwrap_or_else(|| panic!("{path} has no policy"));
        assert!(policy.contains("default-src 'self'"), "{path}: {policy}");
        assert!(
            policy.contains("frame-ancestors 'none'"),
            "{path}: {policy}"
        );
        // Scripts come from this origin only; nothing is evaluated from
        // strings (wasm instantiation aside).
        assert!(!policy.contains("'unsafe-eval'"), "{path}: {policy}");
    }
}
