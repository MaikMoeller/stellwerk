//! The MCP server end to end, as an assistant uses it: find "Game of Thrones" on the NAS, make
//! a folder, preview and apply the shares, and the files arrive on the laptop.

mod common;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{pair_agent, start_zentrale, wait_for, wait_for_file};
use serde_json::{Value, json};
use stellwerk_agent::status::Link;
use stellwerk_agent::status_file::{self, Reading};
use stellwerk_zentrale::auth::token_hash;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{Scope, now};
use tower::ServiceExt;

/// An MCP client with a token: one JSON-RPC message per POST.
struct Client {
    router: Router,
    token: &'static str,
    next_id: u64,
}

impl Client {
    async fn post(&self, message: Value) -> (StatusCode, Value) {
        self.post_with(message, &[]).await
    }

    async fn post_with(&self, message: Value, headers: &[(&str, &str)]) -> (StatusCode, Value) {
        let request = headers
            .iter()
            .fold(Request::post("/mcp"), |request, (name, value)| {
                request.header(*name, *value)
            })
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .body(Body::from(message.to_string()))
            .unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let message =
            json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        let (status, answer) = self.post(message).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["id"], self.next_id);
        answer
    }

    /// A tool's result: the JSON it returned, or the text of its error.
    async fn call(&mut self, tool: &str, arguments: Value) -> Result<Value, String> {
        let answer = self
            .request(
                "tools/call",
                json!({ "name": tool, "arguments": arguments }),
            )
            .await;
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_string();
        if result["isError"] == true {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap())
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::too_many_lines, reason = "ein Szenario von Anfang bis Ende")]
async fn an_assistant_finds_a_folder_and_syncs_it_to_another_device() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let nas = pair_agent(&zentrale, tmp.path().join("nas")).await;
    let laptop = pair_agent(&zentrale, tmp.path().join("laptop")).await;
    wait_for("both devices online", || async {
        (app.online_devices().len() == 2).then_some(())
    })
    .await;

    let media = tmp.path().join("media");
    let thrones = media.join("Serien").join("Game.of.Thrones");
    std::fs::create_dir_all(thrones.join("S01")).unwrap();
    std::fs::write(thrones.join("S01/E01.txt"), "Winter is coming").unwrap();

    let store = app.store();
    store
        .create_api_token("reader", Scope::Read, &token_hash("stw_read"), now())
        .await
        .unwrap();
    store
        .create_api_token("claude", Scope::Manage, &token_hash("stw_manage"), now())
        .await
        .unwrap();
    let router = router(app.clone());
    let mut client = Client {
        router: router.clone(),
        token: "stw_manage",
        next_id: 0,
    };

    let init = client
        .request(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } }),
        )
        .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let (status, _) = client
        .post(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let tools = client.request("tools/list", json!({})).await;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 9);

    let devices = client.call("list_devices", json!({})).await.unwrap();
    assert_eq!(devices.as_array().unwrap().len(), 2);

    let found = client
        .call(
            "search_device",
            json!({ "device": "nas", "query": "game of thrones",
                    "path": media.to_string_lossy() }),
        )
        .await
        .unwrap();
    let source = found["dirs"][0]["path"].as_str().unwrap().to_string();
    assert_eq!(source, thrones.to_string_lossy());

    let folder = client
        .call("create_folder", json!({ "label": "Game of Thrones" }))
        .await
        .unwrap();
    assert_eq!(folder["label"], "Game of Thrones");

    let target = tmp.path().join("laptop-files").join("Game of Thrones");
    let draft = json!({ "changes": [
        { "folder": "Game of Thrones", "device": "nas", "mode": "sendOnly", "path": source },
        { "folder": "Game of Thrones", "device": "laptop", "mode": "receiveOnly",
          "path": target.to_string_lossy() },
    ]});
    let before = app.store().revision().await.unwrap();
    let preview = client.call("preview_shares", draft.clone()).await.unwrap();
    let summary = preview["summary"][0].as_str().unwrap();
    assert!(
        summary.starts_with("Game of Thrones on nas: only sends at"),
        "{summary}"
    );
    let after = app.store().revision().await.unwrap();
    assert_eq!(before, after, "a preview changes nothing");

    // A read-only token can look, but not apply.
    let mut reader = Client {
        router,
        token: "stw_read",
        next_id: 0,
    };
    assert!(reader.call("preview_shares", draft.clone()).await.is_ok());
    let refused = reader
        .call("apply_shares", draft.clone())
        .await
        .unwrap_err();
    assert!(refused.contains("only read"), "{refused}");

    let applied = client.call("apply_shares", draft).await.unwrap();
    assert_eq!(applied["applied"], 2);
    wait_for_file(&target.join("S01/E01.txt"), "Winter is coming").await;

    let folders = client.call("list_folders", json!({})).await.unwrap();
    assert_eq!(folders[0]["shares"].as_array().unwrap().len(), 2);

    // On the laptop, `stellwerk-agent status` reads what its running agent wrote.
    let on_laptop = wait_for("the folder in the laptop's status file", || async {
        match status_file::read(&laptop.data_dir, status_file::now()).ok()? {
            Reading::Running(file) if file.folders.iter().any(|f| f.label == "Game of Thrones") => {
                Some(file)
            }
            _ => None,
        }
    })
    .await;
    assert_eq!(on_laptop.connection, Link::Connected);
    let laptop_dir = laptop.data_dir.clone();

    nas.stop().await;
    laptop.stop().await;
    assert_eq!(
        status_file::read(&laptop_dir, status_file::now()).unwrap(),
        Reading::Missing,
        "a stopped agent has no status"
    );
    zentrale.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_endpoint_wants_a_token_and_speaks_json_rpc() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let router = router(zentrale.app.clone());
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });

    let anonymous = Request::post("/mcp")
        .body(Body::from(ping.to_string()))
        .unwrap();
    let response = router.clone().oneshot(anonymous).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");

    zentrale
        .app
        .store()
        .create_api_token("t", Scope::Read, &token_hash("stw_t"), now())
        .await
        .unwrap();
    let mut client = Client {
        router: router.clone(),
        token: "stw_t",
        next_id: 0,
    };
    assert_eq!(client.request("ping", json!({})).await["result"], json!({}));
    let unknown = client.request("resources/list", json!({})).await;
    assert_eq!(unknown["error"]["code"], -32601);
    let tool = client
        .request("tools/call", json!({ "name": "rm_rf" }))
        .await;
    assert_eq!(tool["error"]["code"], -32602);
    let offline = client
        .call("search_device", json!({ "device": "nobody", "query": "x" }))
        .await
        .unwrap_err();
    assert!(offline.contains("nobody"), "{offline}");
    let (status, _) = client.post(json!([ping])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let stream = Request::get("/mcp")
        .header(header::AUTHORIZATION, "Bearer stw_t")
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(stream).await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    zentrale.stop().await.unwrap();
}

/// A request as a client of protocol 2026-07-28 sends it: version and capabilities in `_meta`,
/// version, method and tool name also in the headers.
async fn modern(client: &Client, id: u64, method: &str, params: Value) -> (StatusCode, Value) {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let name = params["name"].as_str().map(str::to_string);
    let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let mut headers = vec![
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", method),
    ];
    if let Some(name) = &name {
        headers.push(("Mcp-Name", name));
    }
    client.post_with(message, &headers).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_2026_07_28_needs_no_handshake() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let store = zentrale.app.store();
    store
        .create_api_token("claude", Scope::Manage, &token_hash("stw_m"), now())
        .await
        .unwrap();
    let client = Client {
        router: router(zentrale.app.clone()),
        token: "stw_m",
        next_id: 0,
    };

    let (status, discovered) = modern(&client, 1, "server/discover", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{discovered}");
    let result = &discovered["result"];
    assert_eq!(result["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(result["resultType"], "complete");
    assert_eq!(
        result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "stellwerk"
    );

    let (_, tools) = modern(&client, 2, "tools/list", json!({})).await;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 9);
    assert_eq!(tools["result"]["cacheScope"], "private");

    let (_, created) = modern(
        &client,
        3,
        "tools/call",
        json!({ "name": "create_folder", "arguments": { "label": "Projekte" } }),
    )
    .await;
    assert_eq!(created["result"]["resultType"], "complete");
    assert_eq!(created["result"]["isError"], false);
    let (_, updated) = modern(
        &client,
        4,
        "tools/call",
        json!({ "name": "update_folder",
                "arguments": { "folder": "projekte", "ignorePatterns": ["node_modules", "*.tmp"] } }),
    )
    .await;
    let text = updated["result"]["content"][0]["text"].as_str().unwrap();
    let folder: Value = serde_json::from_str(text).unwrap();
    assert_eq!(folder["ignorePatterns"], json!(["node_modules", "*.tmp"]));
    assert_eq!(folder["conflicts"], 0);
    let config = store.config().await.unwrap();
    assert_eq!(config.folders[0].ignore_patterns, ["node_modules", "*.tmp"]);

    let (_, activity) = modern(
        &client,
        5,
        "tools/call",
        json!({ "name": "list_activity", "arguments": { "limit": 5 } }),
    )
    .await;
    assert_eq!(activity["result"]["isError"], false, "{activity}");

    zentrale.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_2026_07_28_is_refused_when_headers_or_version_do_not_fit() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let store = zentrale.app.store();
    store
        .create_api_token("claude", Scope::Manage, &token_hash("stw_m"), now())
        .await
        .unwrap();
    store.create_folder("Projekte", now()).await.unwrap();
    let client = Client {
        router: router(zentrale.app.clone()),
        token: "stw_m",
        next_id: 0,
    };

    // No handshake and no ping any more: an unknown method is a 404.
    let (status, ping) = modern(&client, 6, "ping", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ping["error"]["code"], -32601);

    // The header names a reading tool, the body one that changes something.
    let message = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {
        "name": "update_folder", "arguments": { "folder": "Projekte", "label": "X" },
        "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                   "io.modelcontextprotocol/clientCapabilities": {} } } });
    let headers = [
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", "list_folders"),
    ];
    let (status, mismatch) = client.post_with(message, &headers).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(mismatch["error"]["code"], -32020);
    assert_eq!(store.config().await.unwrap().folders[0].label, "Projekte");

    let future = json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/list", "params": {
        "_meta": { "io.modelcontextprotocol/protocolVersion": "2099-01-01",
                   "io.modelcontextprotocol/clientCapabilities": {} } } });
    let headers = [
        ("MCP-Protocol-Version", "2099-01-01"),
        ("Mcp-Method", "tools/list"),
    ];
    let (status, unsupported) = client.post_with(future, &headers).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(unsupported["error"]["code"], -32022);
    assert_eq!(
        unsupported["error"]["data"]["supported"],
        json!(["2026-07-28"])
    );
    zentrale.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn update_folder_without_a_change_is_refused_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let store = zentrale.app.store();
    store
        .create_api_token("claude", Scope::Manage, &token_hash("stw_m"), now())
        .await
        .unwrap();
    let mut client = Client {
        router: router(zentrale.app.clone()),
        token: "stw_m",
        next_id: 0,
    };
    client
        .call("create_folder", json!({ "label": "Projekte" }))
        .await
        .unwrap();
    let before = store.config().await.unwrap().revision;

    let refused = client
        .call("update_folder", json!({ "folder": "Projekte" }))
        .await
        .unwrap_err();
    assert!(refused.contains("ignorePatterns"), "{refused}");
    assert_eq!(store.config().await.unwrap().revision, before);

    zentrale.stop().await.unwrap();
}

/// Der neue Weg ohne Handshake umgeht weder das Token noch dessen Scope.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_2026_07_28_gets_no_more_than_its_token_allows() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let store = zentrale.app.store();
    store
        .create_api_token("leser", Scope::Read, &token_hash("stw_r"), now())
        .await
        .unwrap();
    let folder = store.create_folder("Serien", now()).await.unwrap();
    let reader = Client {
        router: router(zentrale.app.clone()),
        token: "stw_r",
        next_id: 0,
    };
    let anonymous = Client {
        router: router(zentrale.app.clone()),
        token: "falsch",
        next_id: 0,
    };

    let (status, _) = modern(&anonymous, 1, "server/discover", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let update = json!({ "name": "update_folder",
        "arguments": { "folder": "Serien", "label": "Gekapert", "ignorePatterns": ["*"] } });
    let (status, _) = modern(&anonymous, 2, "tools/call", update.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (_, answer) = modern(&reader, 3, "tools/call", update).await;
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let config = store.config().await.unwrap();
    let after = config.folders.iter().find(|f| f.id == folder.id).unwrap();
    assert_eq!(after.label, "Serien");
    assert!(after.ignore_patterns.is_empty());
    zentrale.stop().await.unwrap();
}

/// Ein Handy ohne Agent lässt sich nicht durchsuchen: Das sagt die Antwort, statt das Handy
/// „offline“ zu nennen, während `list_devices` es online zeigt.
#[tokio::test(flavor = "multi_thread")]
async fn browse_and_search_on_a_phone_say_it_has_no_agent() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let store = zentrale.app.store();
    store
        .add_unmanaged("PHONE-ID", "pixel", now())
        .await
        .unwrap();
    store
        .create_api_token("t", Scope::Read, &token_hash("stw_t"), now())
        .await
        .unwrap();
    let mut client = Client {
        router: router(zentrale.app.clone()),
        token: "stw_t",
        next_id: 0,
    };
    for (tool, arguments) in [
        ("browse_device", json!({ "device": "pixel" })),
        (
            "search_device",
            json!({ "device": "pixel", "query": "DCIM" }),
        ),
    ] {
        let error = client.call(tool, arguments).await.unwrap_err();
        assert_eq!(
            error, "this device runs Syncthing without the Stellwerk agent",
            "{tool}"
        );
    }
    zentrale.stop().await.unwrap();
}
