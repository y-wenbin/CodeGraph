//! MCP over HTTP, and who may talk to the two local servers.

use crate::server::{exchange, explorer, get, send, wait_for, Response};
use crate::support::*;
use cartographer_cli::http::ServerHandle;
use cartographer_cli::mcp::McpSession;
use cartographer_cli::mcp_http::spawn_ephemeral_mcp_http_server;
use cartographer_cli::workspace::StorageMode;
use serde_json::{json, Value};
use std::path::Path;

fn mcp_server(device: &Device, repo: &Path) -> ServerHandle {
    spawn_ephemeral_mcp_http_server(device.session(repo)).unwrap()
}

fn post(server: &ServerHandle, headers: &[(&str, &str)], message: &Value) -> Response {
    send(server.addr, "POST", "/mcp", headers, &message.to_string())
}

#[test]
fn other_websites_can_not_use_the_servers() {
    let device = Device::new();
    let repo = device.project("repo");
    let explorer = explorer(&repo, 60_000);
    let mcp = mcp_server(&device, &repo);

    for (addr, method, path, body) in [
        (mcp.addr, "POST", "/mcp", capabilities(None).to_string()),
        (mcp.addr, "OPTIONS", "/mcp", String::new()),
        (explorer.addr, "GET", "/api/repos", String::new()),
        (explorer.addr, "GET", "/api/events", String::new()),
        (explorer.addr, "POST", "/api/reindex", String::new()),
    ] {
        for foreign in [
            [("Origin", "https://evil.example")].as_slice(),
            &[("Origin", "chrome-extension://localhost")],
            &[("Origin", "null"), ("Content-Type", "text/plain")],
            &[("Host", "evil.example"), ("Origin", "http://evil.example")],
            &[("Host", "evil.example")],
            &[("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "no-cors")],
        ] {
            let answer = send(addr, method, path, foreign, &body);
            assert_eq!(answer.status, 403, "{method} {path} {foreign:?}");
            assert_eq!(answer.header("Access-Control-Allow-Origin"), None);
        }
    }

    let local = [("Origin", "http://localhost:6274")];
    let answer = post(&mcp, &local, &capabilities(None));
    assert_eq!((answer.status, answered_for(&answer.json())), (200, repo));
    assert_eq!(answer.header("Access-Control-Allow-Origin"), Some("http://localhost:6274"));
    assert_eq!(send(mcp.addr, "OPTIONS", "/mcp", &local, "").status, 204);
    assert_eq!(get(&explorer, "/api/repos").status, 200);
    explorer.shutdown();
    mcp.shutdown();
}

#[test]
fn requests_name_exactly_one_host() {
    let device = Device::new();
    let repo = device.project("repo");
    let explorer = explorer(&repo, 60_000);
    let mcp = mcp_server(&device, &repo);
    for (addr, target, ok) in [(explorer.addr, "GET /api/repos", 200), (mcp.addr, "OPTIONS /mcp", 204)] {
        for (rest, expected) in [
            (" HTTP/1.1\r\nHost: localhost", ok),
            (" HTTP/1.0", ok),
            (" HTTP/1.1", 400),
            (" HTTP/1.1\r\nHost: localhost\r\nHost: evil.example", 400),
            (" HTTP/1.1\r\nHost: evil.example\r\nHost: localhost", 400),
            (" HTTP/1.0\r\nHost: evil.example", 403),
            ("", 400),
        ] {
            assert_eq!(exchange(addr, &format!("{target}{rest}\r\n\r\n")).status, expected, "{target}{rest}");
        }
    }
    explorer.shutdown();
    mcp.shutdown();
}

#[test]
fn http_clients_do_not_change_each_others_project() {
    let device = Device::new();
    let [a, b, c] = ["a", "b", "c"].map(|name| device.project(name));
    let server = mcp_server(&device, &c);
    let post = |session: Option<&str>, message: &Value| {
        let headers: Vec<_> = session.iter().map(|id| ("Mcp-Session-Id", *id)).collect();
        post(&server, &headers, message)
    };
    let connect = || {
        let answer = post(None, &message("initialize", json!({})));
        answer.header("Mcp-Session-Id").expect("a session id").to_string()
    };
    let (first, second) = (connect(), connect());
    assert_ne!(first, second);
    assert_eq!(post(Some(&first), &roots_set(&[&a])).status, 200);
    assert_eq!(post(Some(&second), &roots_set(&[&b])).status, 200);
    let project = |session: Option<&str>| answered_for(&post(session, &capabilities(None)).json());
    assert_eq!(project(Some(&first)), a);
    assert_eq!(project(Some(&second)), b);
    assert_eq!(project(None), c);

    for message in [
        roots_set(&[&a]),
        json!([roots_set(&[&a])]),
        json!([capabilities(None), roots_set(&[&a])]),
        json!([message("initialize", json!({})), roots_set(&[&a])]),
    ] {
        let answer = post(None, &message);
        assert_eq!(answer.status, 400, "{message}");
        assert_eq!(answer.header("Mcp-Session-Id"), None);
    }
    assert_eq!(post(Some(&second), &json!([roots_set(&[&c])])).status, 200);
    assert_eq!(project(Some(&second)), c);
    assert_eq!(project(None), c);
    let end = send(server.addr, "DELETE", "/mcp", &[("Mcp-Session-Id", &first)], "");
    assert_eq!(end.status, 204);
    assert_eq!(post(Some(&first), &capabilities(None)).status, 404);
    server.shutdown();
}

#[test]
fn json_rpc_batches_and_invalid_messages_are_answered_by_the_book() {
    let device = Device::new();
    let repo = device.project("repo");
    let server = mcp_server(&device, &repo);
    let ping = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"});
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let messages = [json!([ping, note, 1]), json!([]), json!("text"), json!([note]), note.clone()];

    let over_stdio = device.mcp(&repo, &[], &messages);
    let over_http: Vec<Response> = messages.iter().map(|m| post(&server, &[], m)).collect();
    assert_eq!(over_http.iter().map(|r| r.status).collect::<Vec<_>>(), [200, 200, 200, 202, 202]);
    assert_eq!(over_stdio, over_http.iter().map(Response::json).filter(|b| !b.is_null()).collect::<Vec<_>>());

    assert_eq!(over_stdio[0][0]["id"], 4);
    assert_eq!(over_stdio[0][1]["error"]["code"], -32600);
    assert_eq!(over_stdio[0].as_array().unwrap().len(), 2);
    assert_eq!(over_stdio[1]["error"]["code"], -32600);
    assert_eq!(over_stdio[2]["error"]["code"], -32600);
    server.shutdown();
}

#[test]
fn a_long_first_index_does_not_block_other_clients() {
    let device = Device::new();
    let (big, small) = (device.path("big"), device.project("small"));
    for i in 0..1500 {
        write(&big, &format!("f{i}.ts"), format!("export function f{i}() {{ return g{i}(); }}\nfunction g{i}() {{}}\n"));
    }
    let server = mcp_server(&device, &small);
    let call = |repo: &Path| answered_for(&post(&server, &[], &capabilities(repo.to_str())).json());
    std::thread::scope(|scope| {
        let first_index = scope.spawn(|| call(&big));
        wait_for("the big index to start", || big.join(".cartographer/graph.db").exists());
        assert_eq!(get(&server, "/mcp/health").status, 200);
        assert_eq!(call(&small), small);
        assert!(!first_index.is_finished(), "too fast to tell; index more files");
        assert_eq!(first_index.join().unwrap(), big);
    });
    server.shutdown();
}

#[test]
fn a_read_only_server_answers_and_refuses_to_write() {
    let device = Device::new();
    let session = McpSession::new(device.project("repo"), true, StorageMode::Local, device.home(), None);
    let server = spawn_ephemeral_mcp_http_server(session).unwrap();
    let health = get(&server, "/mcp/health");
    assert_eq!((health.status, &health.json()["status"], &health.json()["read_only"]), (200, &json!("ok"), &json!(true)));
    for (method, list) in [("prompts/list", "prompts"), ("resources/list", "resources")] {
        let answer = post(&server, &[], &message(method, json!({})));
        assert_eq!((answer.status, answer.json()["result"][list].as_array().unwrap().len()), (200, 4), "{method}");
    }
    let found = post(&server, &[], &tool_call("locate", json!({ "query": "x" })));
    assert_eq!(found.status, 200);
    assert!(!answer(&found.json()).unwrap()["data"].as_array().unwrap().is_empty());
    let refused = post(&server, &[], &tool_call("annotate", json!({ "target_id": "x", "body": "blocked" })));
    assert_eq!((refused.status, &refused.json()["result"]["isError"]), (200, &json!(true)));
    server.shutdown();
}
