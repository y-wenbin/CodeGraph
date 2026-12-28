//! MCP over Streamable HTTP. Each client has its own workspace; all of them share the open databases.

use crate::http::{listen, serve, spawn_on_free_port, warn_if_public, AccessRules, Reply, Request, ServerHandle, JSON};
use crate::mcp::{error_response, lock, McpSession, Workspace};
use crate::tools::repo_context;
use crate::workspace::list_registered_repos;
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;

const SESSION_HEADER: &str = "Mcp-Session-Id";
const MAX_CLIENTS: usize = 256;

struct Client {
    workspace: Workspace,
    last_used: Instant,
}

struct ServerState {
    session: McpSession,
    clients: Mutex<HashMap<String, Client>>,
}

/// Serves `POST /mcp` and `GET /mcp/health` until the process ends.
pub fn run_http_mcp_server(
    session: McpSession,
    host: &str,
    port: u16,
    rules: AccessRules,
) -> Result<()> {
    let listener = listen(host, port)?;
    let addr = listener.local_addr()?;
    eprintln!(
        "the-cartographer MCP Streamable HTTP server listening on http://{addr}/mcp (default repo: {})",
        session.default_repo.display()
    );
    warn_if_public(addr);
    serve_session(&listener, session, rules, &AtomicBool::new(false));
    Ok(())
}

pub fn spawn_ephemeral_mcp_http_server(session: McpSession) -> Result<ServerHandle> {
    spawn_on_free_port(move |listener, stopped| serve_session(&listener, session, AccessRules::default(), &stopped))
}

fn serve_session(listener: &TcpListener, session: McpSession, rules: AccessRules, stopped: &AtomicBool) {
    let state = ServerState { session, clients: Mutex::default() };
    serve(listener, rules, stopped, move |req, reply| answer(req, reply, &state));
}

fn answer(req: &Request, mut reply: Reply, state: &ServerState) -> Result<()> {
    let is_mcp = matches!(req.path.as_str(), "/mcp" | "/");
    match req.method.as_str() {
        "GET" if matches!(req.path.as_str(), "/mcp/health" | "/health") => {
            reply.send_json(200, &state.health())
        }
        "POST" if is_mcp => {
            let message = match serde_json::from_slice(&req.body) {
                Ok(message) => message,
                Err(e) => return reply.send_json(400, &error_response(Value::Null, -32700, &format!("parse error: {e}"))),
            };
            let answer = state.handle(req.header(SESSION_HEADER), &message);
            let new_session: Vec<_> =
                answer.new_session.iter().map(|id| (SESSION_HEADER, id.as_str())).collect();
            match answer.body {
                Some(body) => reply.send(
                    answer.status,
                    JSON,
                    &new_session,
                    &serde_json::to_vec(&body)?,
                ),
                None => reply.send(202, "text/plain", &[], b""),
            }
        }
        "DELETE" if is_mcp => {
            let known = req
                .header(SESSION_HEADER)
                .is_some_and(|id| lock(&state.clients).remove(id).is_some());
            reply.send(if known { 204 } else { 404 }, "text/plain", &[], b"")
        }
        // No server-sent stream is offered, which the specification answers with 405
        "GET" if is_mcp => reply.send(405, "text/plain", &[("Allow", "POST, DELETE")], b""),
        _ => reply.send_json(404, &json!({ "error": "not found; POST /mcp or GET /mcp/health" })),
    }
}

struct Answer {
    status: u16,
    body: Option<Value>,
    new_session: Option<String>,
}

impl ServerState {
    fn handle(&self, session_id: Option<&str>, message: &Value) -> Answer {
        let reply = |status, body| Answer { status, body, new_session: None };
        let method = message["method"].as_str().unwrap_or("");
        let has_in_batch = |method: &str| {
            message.as_array().is_some_and(|batch| batch.iter().any(|m| m["method"] == method))
        };
        // Its session id could not be told apart from the other answers
        if has_in_batch("initialize") {
            return reply(400, Some(error_response(Value::Null, -32600, "send `initialize` on its own, not in a batch")));
        }
        if method == "initialize" {
            let mut workspace = self.session.workspace.clone();
            let body = self.session.handle_message(&mut workspace, message);
            let new_session = body.as_ref().map(|_| {
                let id = new_session_id();
                self.remember(id.clone(), workspace);
                id
            });
            return Answer { status: 200, body, new_session };
        }
        let Some(id) = session_id else {
            if method == "roots/set" || has_in_batch("roots/set") {
                let reason = "`roots/set` needs a session: send `initialize` first, then repeat its `Mcp-Session-Id` header";
                return reply(400, Some(error_response(Value::Null, -32600, reason)));
            }
            // Plain JSON-RPC clients get the default workspace, and can't change it for others
            let mut workspace = self.session.workspace.clone();
            return reply(200, self.session.handle_message(&mut workspace, message));
        };
        // The other requests of this client go on while a tool runs
        let before = lock(&self.clients).get_mut(id).map(|client| {
            client.last_used = Instant::now();
            client.workspace.clone()
        });
        let Some(before) = before else {
            return reply(404, Some(error_response(Value::Null, -32001, "unknown session: send `initialize` again")));
        };
        let mut workspace = before.clone();
        let body = self.session.handle_message(&mut workspace, message);
        if workspace != before {
            if let Some(client) = lock(&self.clients).get_mut(id) {
                client.workspace = workspace;
            }
        }
        reply(200, body)
    }

    fn remember(&self, id: String, workspace: Workspace) {
        let mut clients = lock(&self.clients);
        if clients.len() >= MAX_CLIENTS {
            let oldest = clients.iter().min_by_key(|(_, c)| c.last_used).map(|(id, _)| id.clone());
            oldest.and_then(|id| clients.remove(&id));
        }
        clients.insert(id, Client { workspace, last_used: Instant::now() });
    }

    fn health(&self) -> Value {
        json!({
            "status": "ok",
            "service": "cartographer-mcp-http",
            "version": env!("CARGO_PKG_VERSION"),
            "read_only": self.session.read_only,
            "active_repo": repo_context(&self.session.workspace.active_repo),
            "registered_repos_count": list_registered_repos(&self.session.cartographer_home).len()
        })
    }
}

/// 128 bits from the operating system's random source, which `RandomState` takes its keys from. The id
/// tells clients apart; it is not a login.
fn new_session_id() -> String {
    let random = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", random(), random())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::StorageMode;
    use tempfile::tempdir;

    #[test]
    fn initialize_notification_does_not_allocate_a_session() {
        let dir = tempdir().unwrap();
        let home = tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let session = McpSession::new(
            dir.path().to_path_buf(),
            false,
            StorageMode::Local,
            home.path().to_path_buf(),
            None,
        );
        let state = ServerState { session, clients: Mutex::default() };

        let answer = state.handle(None, &json!({"jsonrpc": "2.0", "method": "initialize"}));
        assert!(answer.body.is_none());
        assert!(answer.new_session.is_none());
        assert!(lock(&state.clients).is_empty());
    }
}
