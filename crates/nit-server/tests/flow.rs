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
            "issue_new",
            "issue_set",
            "pickup_ls",
            "prompt_get",
            "prompt_reset",
            "prompt_set",
            "repo_issues",
            "repo_ls",
            "repo_prune",
            "review_discard",
            "review_find",
            "review_ls",
            "review_send",
            "review_start",
            "schedule_ls",
            "schedule_new",
            "schedule_rm",
            "server_info",
            "server_stop",
            "thread_close",
            "thread_comment",
            "thread_get",
            "thread_ls",
            "thread_say",
            "thread_seen",
            "worker_attach",
            "worker_look",
            "worker_open",
            "worker_prompt",
            "worker_report",
            "worker_send",
            "worker_spawn",
            "worker_steps",
            "worktree_attach",
            "worktree_create",
            "worktree_diff",
            "worktree_ls",
            "worktree_rm",
            "worktree_strays",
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
            "issue_new",
            "issue_set",
            "repo_issues",
            "repo_ls",
            "schedule_ls",
            "schedule_new",
            "schedule_rm",
            "server_info",
            "thread_close",
            "thread_get",
            "thread_ls",
            "thread_say",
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
async fn any_other_page_is_the_web_app_or_says_it_is_not_built() {
    let server = server().await;
    // The app's page URLs are its own: each is its index (when `make web`
    // has built it), else a line saying how to build it.
    for path in ["/", "/w/app/main", "/index.html"] {
        let page = server.get(path).await;
        match page.status {
            StatusCode::OK => assert_eq!(
                page.content_type.as_deref(),
                Some("text/html; charset=utf-8"),
                "{path}"
            ),
            StatusCode::SERVICE_UNAVAILABLE => {
                assert!(page.body.contains("make web"), "{path}: {}", page.body)
            }
            other => panic!("{path}: {other}"),
        }
    }

    // A GET on an API path is refused: those routes are POST-only.
    for path in ["/rpc", "/mcp"] {
        assert_eq!(
            server.get(path).await.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_app_may_run_only_its_own_scripts_and_the_api_may_run_nothing() {
    let server = server().await;
    let app = server
        .get("/")
        .await
        .content_security_policy
        .expect("the app has a policy");
    assert!(
        app.starts_with("default-src 'none'; script-src 'self'"),
        "{app}"
    );
    assert!(!app.contains("unsafe-inline"), "{app}");
    for path in ["/_status/healthz", "/rpc"] {
        let policy = server
            .post(path, json!({}), &[])
            .await
            .content_security_policy
            .unwrap_or_else(|| panic!("{path} has no policy"));
        assert_eq!(
            policy, "default-src 'none'; frame-ancestors 'none'",
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_browser_is_answered_only_from_nit_s_own_page_on_loopback() {
    let server = server().await;
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "repo_ls", "params": {} });

    let own = server
        .post(
            "/rpc",
            call.clone(),
            &[
                ("host", "localhost:4180"),
                ("origin", "http://localhost:4180"),
                ("sec-fetch-site", "same-origin"),
            ],
        )
        .await;
    assert_eq!(own.status, StatusCode::OK, "{}", own.body);

    let forged = server
        .post(
            "/rpc",
            call.clone(),
            &[
                ("host", "localhost:4180"),
                ("origin", "https://evil.example"),
                ("sec-fetch-site", "cross-site"),
            ],
        )
        .await;
    assert_eq!(forged.status, StatusCode::FORBIDDEN);

    let rebound = server
        .post(
            "/rpc",
            call,
            &[
                ("host", "evil.example:4180"),
                ("origin", "http://evil.example:4180"),
            ],
        )
        .await;
    assert_eq!(rebound.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn mcp_offers_nit_s_skills_as_prompts_an_agent_can_ask_for() {
    let server = server().await;
    let init = server.rpc("/mcp", "initialize", json!({})).await.json();
    assert!(init["result"]["capabilities"]["prompts"].is_object());

    let list = server.rpc("/mcp", "prompts/list", json!({})).await.json();
    let prompts = list["result"]["prompts"].as_array().unwrap();
    let nit = prompts.iter().find(|p| p["name"] == "nit").unwrap();
    assert!(
        nit["description"].as_str().unwrap().contains("hand work"),
        "{nit}"
    );

    // The skill itself: its instructions, without the frontmatter.
    let asked = json!({ "name": "nit" });
    let got = server.rpc("/mcp", "prompts/get", asked).await.json();
    let message = &got["result"]["messages"][0];
    assert_eq!(message["role"], "user");
    let text = message["content"]["text"].as_str().unwrap();
    assert!(text.starts_with("# Working with nit"), "{text}");

    let asked = json!({ "name": "nope" });
    let none = server.rpc("/mcp", "prompts/get", asked).await.json();
    let why = none["error"]["message"].as_str().unwrap();
    assert!(why.contains("unknown prompt `nope`: there is nit"), "{why}");
}
