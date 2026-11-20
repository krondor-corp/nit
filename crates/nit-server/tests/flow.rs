//! What a caller with a key sees, through the real router: `/rpc`,
//! `/mcp`, and the documents behind them.

mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::Server;
use nit_server::admin;

async fn server() -> Server {
    Server::new().await
}

/// Ada's laptop: a key in the workspace `ada`.
async fn logged_in_key(server: &Server) -> String {
    server.key("ada", "laptop").await
}

#[tokio::test]
async fn a_key_made_on_the_server_says_what_it_is_and_where_it_acts() {
    let server = server().await;
    let key = server.key("ada", "laptop").await;
    assert!(key.starts_with("nit_"));

    let me = server.rpc("/rpc", &key, "whoami", json!({})).await.json();
    assert_eq!(
        me["result"],
        json!({
            "workspace": "ada",
            "workspace_name": "ada",
            "api_key": "laptop",
            "key_prefix": &key[..11],
        })
    );
}

#[tokio::test]
async fn a_revoked_key_stops_working_at_once() {
    let server = server().await;
    let key = server.key("ada", "laptop").await;
    let other = server.key("ada", "agent").await;

    admin::revoke_key(&server.state.db, &key[..11])
        .await
        .unwrap();
    let refused = server.rpc("/rpc", &key, "whoami", json!({})).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    // The workspace's other key is untouched.
    let fine = server.rpc("/mcp", &other, "ping", json!({})).await;
    assert_eq!(fine.status, StatusCode::OK);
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
        // A cookie is not a way in: there are no sessions.
        let cookie = server
            .post(
                path,
                json!({ "id": 1, "method": "whoami" }),
                &[("cookie", "session=anything")],
            )
            .await;
        assert_eq!(cookie.status, StatusCode::UNAUTHORIZED, "{path}");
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
            "repo_add",
            "repo_ls",
            "repo_rm",
            "server_info",
            "whoami",
            "worker_ls",
            "worker_report",
            "worker_rm",
            "worker_send",
            "worker_spawn"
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
    assert_eq!(bare["result"]["api_key"], "laptop");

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
            "repo_ls",
            "server_info",
            "whoami",
            "worker_ls"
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
    assert_eq!(result["structuredContent"]["api_key"], "laptop");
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
async fn the_server_reports_its_health() {
    let server = server().await;
    let health = server.get("/_status/healthz").await;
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
    // Each change says which key it came through.
    assert_eq!(versions[2]["via"], "laptop");
    assert!(versions[2].get("author").is_none());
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
    let grace = server.key("grace", "desktop").await;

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

// ── Everything else ─────────────────────────────────────────────────

#[tokio::test]
async fn there_are_no_pages_only_a_line_saying_what_this_is() {
    let server = server().await;
    let root = server.get("/").await;
    assert_eq!(root.status, StatusCode::OK);
    assert!(root.body.contains("nit login"), "{}", root.body);

    // A GET on an API path is refused: those routes are POST-only.
    for path in ["/rpc", "/mcp"] {
        assert_eq!(
            server.get(path).await.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{path}"
        );
    }
    // Sign-in is gone with everything else that was a page.
    for path in ["/auth/login", "/auth/device", "/docs", "/index.html"] {
        assert_eq!(
            server.get(path).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}

#[tokio::test]
async fn every_response_forbids_a_browser_from_loading_anything() {
    let server = server().await;
    for path in ["/", "/_status/healthz", "/nope"] {
        let policy = server
            .get(path)
            .await
            .content_security_policy
            .unwrap_or_else(|| panic!("{path} has no policy"));
        assert_eq!(
            policy, "default-src 'none'; frame-ancestors 'none'",
            "{path}"
        );
    }
}
