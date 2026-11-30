//! The two transports through the real router: `/rpc` and `/mcp`.

mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::Server;

async fn server() -> Server {
    Server::new().await
}

#[tokio::test]
async fn rpc_serves_every_procedure_and_names_what_it_lacks() {
    let server = server().await;

    let info = server.rpc("/rpc", "server_info", json!({})).await.json();
    assert_eq!(info["result"]["name"], "nit");
    assert_eq!(
        info["result"]["procedures"],
        json!([
            "agent_hooks",
            "agent_ls",
            "config_get",
            "config_set",
            "inbox",
            "issue_get",
            "issue_ls",
            "linear_connect",
            "linear_disconnect",
            "linear_ls",
            "pickup_ls",
            "prompt_get",
            "prompt_reset",
            "prompt_set",
            "repo_add",
            "repo_issues",
            "repo_ls",
            "repo_rm",
            "review_find",
            "review_send",
            "review_start",
            "server_info",
            "server_stop",
            "thread_close",
            "thread_comment",
            "thread_escalate",
            "thread_follow_up",
            "thread_get",
            "thread_ignore",
            "thread_ls",
            "thread_read",
            "thread_reply",
            "thread_resolve",
            "worker_open",
            "worker_report",
            "worker_send",
            "worker_spawn",
            "worktree_create",
            "worktree_diff",
            "worktree_ls",
            "worktree_rm",
            "worktree_snapshot",
        ])
    );

    // Absent params are fine for a procedure that takes none.
    let bare = server
        .post("/rpc", json!({ "id": 7, "method": "server_info" }), &[])
        .await
        .json();
    assert_eq!(bare["id"], 7);
    assert_eq!(bare["result"]["name"], "nit");

    let missing = server.rpc("/rpc", "nope", json!({})).await.json();
    assert_eq!(missing["error"]["code"], -32601);
}

#[tokio::test]
async fn mcp_offers_the_catalogue_as_tools() {
    let server = server().await;

    let init = server.rpc("/mcp", "initialize", json!({})).await.json();
    assert_eq!(init["result"]["serverInfo"]["name"], "nit");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // A notification is acknowledged, not answered.
    let note = server
        .post(
            "/mcp",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            &[],
        )
        .await;
    assert_eq!(note.status, StatusCode::ACCEPTED);
    assert_eq!(note.body, "");

    let list = server.rpc("/mcp", "tools/list", json!({})).await.json();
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
            "thread_escalate",
            "thread_get",
            "thread_ignore",
            "thread_reply",
            "thread_resolve",
            "worktree_ls"
        ]
    );
    // An agent picks a tool from its schema: the params and what each is
    // for come from the input struct and its doc comments.
    let workers = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "worktree_ls")
        .unwrap();
    let repo = &workers["inputSchema"]["properties"]["repo"];
    assert!(repo["description"].is_string(), "{workers}");
    assert!(workers["outputSchema"].is_object());

    let call = server
        .rpc(
            "/mcp",
            "tools/call",
            json!({ "name": "server_info", "arguments": {} }),
        )
        .await
        .json();
    let result = &call["result"];
    assert_eq!(result["isError"], false);
    assert_eq!(result["structuredContent"]["name"], "nit");
    // The text block is the same result, for agents that only read text.
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["name"], "nit");

    let unknown = server
        .rpc("/mcp", "tools/call", json!({ "name": "nope" }))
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

/// One tool call over `/mcp`.
async fn tool(server: &Server, name: &str, arguments: Value) -> Value {
    server
        .rpc(
            "/mcp",
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await
        .json()
}

#[tokio::test]
async fn an_agent_reads_a_refusal_as_a_tool_result_it_can_act_on() {
    let server = server().await;

    let listed = tool(&server, "worktree_ls", json!({})).await;
    assert_eq!(listed["result"]["isError"], false);
    assert_eq!(
        listed["result"]["structuredContent"]["worktrees"],
        json!([])
    );

    // A repo that isn't there is not a protocol error: the agent gets a
    // result saying so, and what to do about it.
    let missing = tool(&server, "worktree_ls", json!({ "repo": "nope" })).await;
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
    assert!(root.body.contains("Use the nit CLI"), "{}", root.body);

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
