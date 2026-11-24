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

/// A laptop's key.
async fn logged_in_key(server: &Server) -> String {
    server.key("laptop").await
}

#[tokio::test]
async fn a_minted_key_says_what_it_is() {
    let server = server().await;
    let key = server.key("laptop").await;
    assert!(key.starts_with("nit_"));

    let me = server.rpc("/rpc", &key, "whoami", json!({})).await.json();
    assert_eq!(
        me["result"],
        json!({
            "caller": "key",
            "api_key": "laptop",
            "key_prefix": &key[..11],
        })
    );
}

#[tokio::test]
async fn the_account_needs_no_key_on_its_own_socket_and_a_key_still_says_who() {
    let server = server().await;
    let me = server.local("whoami", json!({})).await;
    assert_eq!(me["result"], json!({ "caller": "owner" }));

    // The same call with no key anywhere else is a stranger's.
    let stranger = server
        .post(
            "/rpc",
            json!({ "jsonrpc": "2.0", "id": 1, "method": "whoami" }),
            &[],
        )
        .await;
    assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn only_the_account_can_manage_keys_or_stop_the_daemon() {
    let server = server().await;
    let key = server.key("laptop").await;
    let refused = server.refused(&key, "server_stop", json!({})).await;
    assert!(refused.contains("only the account"), "{refused}");

    let listed = server.refused(&key, "key_ls", json!({})).await;
    assert!(listed.contains("only the account"), "{listed}");
    let minted = server.local("key_create", json!({ "name": "phone" })).await;
    assert!(minted["result"]["token"]
        .as_str()
        .unwrap()
        .starts_with("nit_"));

    let stopped = server.local("server_stop", json!({})).await;
    assert!(stopped["result"]["pid"].is_number(), "{stopped}");
}

#[tokio::test]
async fn a_revoked_key_stops_working_at_once() {
    let server = server().await;
    let key = server.key("laptop").await;
    let other = server.key("agent").await;

    admin::revoke_key(&server.state.db, &key[..11])
        .await
        .unwrap();
    let refused = server.rpc("/rpc", &key, "whoami", json!({})).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    // The other key is untouched.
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
            "agent_hooks",
            "agent_ls",
            "briefing_get",
            "briefing_reset",
            "briefing_set",
            "config_get",
            "config_set",
            "issue_get",
            "issue_ls",
            "key_create",
            "key_ls",
            "key_revoke",
            "linear_connect",
            "linear_disconnect",
            "linear_ls",
            "pickup_ls",
            "pickup_run",
            "repo_add",
            "repo_ls",
            "repo_rm",
            "server_info",
            "server_stop",
            "whoami",
            "worker_report",
            "worker_send",
            "worker_spawn",
            "worktree_create",
            "worktree_ls",
            "worktree_rm",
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
            "agent_ls",
            "issue_get",
            "issue_ls",
            "repo_ls",
            "server_info",
            "whoami",
            "worktree_ls"
        ]
    );
    // An agent picks a tool from its schema: the params and what each is
    // for come from the input struct and its doc comments.
    let workers = &list["result"]["tools"][6];
    let repo = &workers["inputSchema"]["properties"]["repo"];
    assert!(repo["description"].is_string(), "{workers}");
    assert!(workers["outputSchema"].is_object());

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
    assert_eq!(text["caller"], "key");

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
async fn an_agent_reads_a_refusal_as_a_tool_result_it_can_act_on() {
    let server = server().await;
    let key = logged_in_key(&server).await;

    let listed = tool(&server, &key, "worktree_ls", json!({})).await;
    assert_eq!(listed["result"]["isError"], false);
    assert_eq!(
        listed["result"]["structuredContent"]["worktrees"],
        json!([])
    );

    // A repo that isn't there is not a protocol error: the agent gets a
    // result saying so, and what to do about it.
    let missing = tool(&server, &key, "worktree_ls", json!({ "repo": "nope" })).await;
    assert_eq!(missing["result"]["isError"], true);
    assert_eq!(
        missing["result"]["content"][0]["text"],
        "no repo `nope`: see `nit repo ls`"
    );
    assert!(missing.get("error").is_none());
}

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
