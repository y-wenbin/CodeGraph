//! The small HTTP/1.1 layer below the Explorer and the MCP server.

use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// How many symbols a search finds, because its answer is a plain list
pub const MATCHES_TOTAL: &str = "X-Matches-Total";

pub const JSON: &str = "application/json; charset=utf-8";

const MAX_HEAD_BYTES: u64 = 64 * 1024;
const MAX_BODY_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: Vec<u8>,
    version: String,
    headers: Vec<(String, String)>,
}

impl Request {
    /// The parameters behind the `?`, decoded
    pub fn params(&self) -> HashMap<String, String> {
        let pairs = self.query.split('&').filter_map(|pair| pair.split_once('='));
        pairs.map(|(name, value)| (decode_param(name), decode_param(value))).collect()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn decode_param(text: &str) -> String {
    percent_decode(&text.replace('+', " "))
}

/// Replaces each `%2F` by the byte it stands for, and leaves a `%` without two digits as it is.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let digits = bytes.get(i + 1..i + 3).filter(|_| bytes[i] == b'%').and_then(|d| std::str::from_utf8(d).ok());
        let decoded = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        out.push(decoded.unwrap_or(bytes[i]));
        i += if decoded.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Who may use a server that has no login. Without these rules any website could read local code: a
/// browser can reach `127.0.0.1`, and a site can also point its own domain name at it.
#[derive(Debug, Clone, Default)]
pub struct AccessRules {
    /// Names besides `localhost` and IP addresses under which the server is reached
    pub allowed_hosts: Vec<String>,
}

impl AccessRules {
    /// The error is the reason to give to the caller.
    fn check(&self, req: &Request) -> std::result::Result<(), String> {
        let host = req.header("host");
        if let Some(name) = host.map(host_name) {
            if !(is_loopback(&name) || name.parse::<IpAddr>().is_ok() || self.allows(&name)) {
                return Err(format!(
                    "host `{name}` is not allowed; start the server with `--allow-host {name}`"
                ));
            }
        }
        // `<script>` and `<img>` send no origin. Whether they load tells a website which files exist.
        let is_embedded = req.header("origin").is_none()
            && req.header("sec-fetch-site") == Some("cross-site")
            && req.header("sec-fetch-mode") != Some("navigate");
        if is_embedded {
            return Err("other websites are not allowed".into());
        }
        if let Some(origin) = req.header("origin") {
            let web_page = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://"));
            let authority = web_page.unwrap_or("");
            let name = host_name(authority);
            if !(is_loopback(&name) || Some(authority) == host || self.allows(&name)) {
                return Err(format!("requests from `{origin}` are not allowed"));
            }
        }
        Ok(())
    }

    fn allows(&self, name: &str) -> bool {
        !name.is_empty() && self.allowed_hosts.iter().any(|h| host_name(h) == name)
    }
}

/// `localhost` for `LOCALHOST:7421`, `::1` for `[::1]:7421`, or empty when malformed.
fn host_name(authority: &str) -> String {
    let (name, rest) = match authority.strip_prefix('[') {
        Some(ipv6) => match ipv6.split_once(']') {
            Some((addr, rest)) => (addr, rest),
            None => return String::new(),
        },
        None => match authority.split_once(':') {
            Some((host, _)) => (host, &authority[host.len()..]),
            None => (authority, ""),
        },
    };
    let port_ok = rest.is_empty()
        || rest.strip_prefix(':').is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !port_ok {
        return String::new();
    }
    name.trim_end_matches('.').to_ascii_lowercase()
}

fn is_loopback(name: &str) -> bool {
    name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The answering side of one connection. Closes it cleanly when dropped.
pub struct Reply {
    stream: TcpStream,
    /// The other local page that may read the answer
    origin: Option<String>,
}

impl Reply {
    /// Reads a request. Requests that are malformed or not allowed are answered here and give `None`.
    pub fn accept(stream: TcpStream, rules: &AccessRules) -> Result<Option<(Request, Self)>> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut reply = Self { stream, origin: None };
        let req = match read_request(&mut reply.stream)? {
            Ok(Some(req)) => req,
            Ok(None) => return Ok(None),
            Err((status, reason)) => {
                reply.send_json(status, &json!({ "error": reason }))?;
                return Ok(None);
            }
        };
        if let Err(reason) = rules.check(&req) {
            reply.send_json(403, &json!({ "error": reason }))?;
            return Ok(None);
        }
        reply.origin = req.header("origin").map(str::to_string);
        if req.method == "OPTIONS" {
            let allow = [
                ("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS"),
                (
                    "Access-Control-Allow-Headers",
                    "Content-Type, Accept, Authorization, Mcp-Session-Id, Mcp-Protocol-Version",
                ),
            ];
            reply.send(204, "text/plain", &allow, b"")?;
            return Ok(None);
        }
        Ok(Some((req, reply)))
    }

    pub fn send(
        &mut self,
        status: u16,
        content_type: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<()> {
        let mut message = self.head(status, content_type, headers);
        message.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
        let mut message = message.into_bytes();
        message.extend_from_slice(body);
        self.stream.write_all(&message)?;
        self.stream.flush()?;
        Ok(())
    }

    pub fn send_json(&mut self, status: u16, value: &Value) -> Result<()> {
        self.send(status, JSON, &[], &serde_json::to_vec(value)?)
    }

    /// Starts an answer without an end. Its parts follow through [`Self::push`].
    pub fn start_events(&mut self) -> Result<()> {
        let mut head = self.head(200, "text/event-stream", &[("Cache-Control", "no-cache")]);
        head.push_str("Connection: keep-alive\r\n\r\n");
        self.push(&head)
    }

    pub fn push(&mut self, text: &str) -> Result<()> {
        self.stream.write_all(text.as_bytes())?;
        self.stream.flush()?;
        Ok(())
    }

    fn head(&self, status: u16, content_type: &str, headers: &[(&str, &str)]) -> String {
        let reason = match status {
            200 => "OK",
            201 => "Created",
            202 => "Accepted",
            204 => "No Content",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            411 => "Length Required",
            413 => "Content Too Large",
            _ => "Error",
        };
        let mut head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nVary: Origin\r\n{FRAME_POLICY}");
        if let Some(origin) = &self.origin {
            head.push_str(&format!(
                "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Expose-Headers: Mcp-Session-Id, {MATCHES_TOTAL}\r\n"
            ));
        }
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head
    }
}

/// Other websites can't put the Explorer in a frame and have its buttons clicked. Local pages and
/// the browser in VS Code can.
const FRAME_POLICY: &str = "Content-Security-Policy: frame-ancestors 'self' http://localhost:* http://127.0.0.1:* vscode-webview:\r\n";

impl Drop for Reply {
    /// Reads what the client still sends before closing. Windows otherwise reports a reset connection
    /// (`WSAECONNRESET`) and drops the answer.
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Write);
        let _ = self.stream.set_read_timeout(Some(Duration::from_millis(200)));
        let give_up = Instant::now() + Duration::from_secs(2);
        let mut rest = [0u8; 16 * 1024];
        while Instant::now() < give_up && matches!(self.stream.read(&mut rest), Ok(n) if n > 0) {}
    }
}

type Rejection = (u16, &'static str);

/// `Ok(None)` when the client closed the connection without a request.
fn read_request(stream: &mut TcpStream) -> Result<std::result::Result<Option<Request>, Rejection>> {
    let mut reader = BufReader::new(stream.take(MAX_HEAD_BYTES));
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 {
        return Ok(Ok(None));
    }
    let start = String::from_utf8_lossy(&line).into_owned();
    let mut words = start.split_whitespace();
    let (Some(method), Some(target), Some(version)) = (words.next(), words.next(), words.next()) else {
        return Ok(Err((400, "malformed request")));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut req = Request {
        method: method.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        version: version.to_string(),
        ..Request::default()
    };
    loop {
        line.clear();
        reader.read_until(b'\n', &mut line)?;
        if !line.ends_with(b"\n") {
            return Ok(Err((400, "malformed request")));
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            break;
        }
        if let Some((name, value)) = text.split_once(':') {
            req.headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }

    let hosts = req.headers.iter().filter(|(name, _)| name.eq_ignore_ascii_case("host")).count();
    if hosts > 1 || (hosts == 0 && req.version != "HTTP/1.0") {
        return Ok(Err((400, "send exactly one Host header")));
    }
    if req.header("transfer-encoding").is_some() {
        return Ok(Err((411, "send the body with a Content-Length")));
    }
    let length = match req.header("content-length").map(str::parse::<u64>) {
        None => 0,
        Some(Ok(n)) if n <= MAX_BODY_BYTES => n,
        Some(Ok(_)) => return Ok(Err((413, "the request is too large"))),
        Some(Err(_)) => return Ok(Err((400, "malformed Content-Length"))),
    };
    reader.get_mut().set_limit(length);
    req.body = vec![0; length as usize];
    reader.read_exact(&mut req.body)?;
    Ok(Ok(Some(req)))
}

/// A server that runs in the background
pub struct ServerHandle {
    pub addr: SocketAddr,
    stopped: Arc<AtomicBool>,
}

impl ServerHandle {
    pub fn shutdown(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wakes the thread that waits for the next connection
        let _ = TcpStream::connect(self.addr);
    }
}

/// Runs `serve` with a listener on a free local port.
pub fn spawn_on_free_port(serve: impl FnOnce(TcpListener, Arc<AtomicBool>) + Send + 'static) -> Result<ServerHandle> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let stopped = Arc::new(AtomicBool::new(false));
    let handle = ServerHandle { addr, stopped: Arc::clone(&stopped) };
    thread::spawn(move || serve(listener, stopped));
    Ok(handle)
}

/// Answers each connection on a thread of its own, until `stopped`.
pub fn serve(
    listener: &TcpListener,
    rules: AccessRules,
    stopped: &AtomicBool,
    answer: impl Fn(&Request, Reply) -> Result<()> + Send + Sync + 'static,
) {
    let shared = Arc::new((rules, answer));
    for stream in listener.incoming() {
        if stopped.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let shared = Arc::clone(&shared);
        thread::spawn(move || {
            let (rules, answer) = &*shared;
            if let Ok(Some((req, reply))) = Reply::accept(stream, rules) {
                let _ = answer(&req, reply);
            }
        });
    }
}

/// Listens on `host`, which may be an IPv6 address in brackets.
pub fn listen(host: &str, port: u16) -> Result<TcpListener> {
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    TcpListener::bind((host, port)).with_context(|| format!("could not listen on {host}, port {port}"))
}

/// Anyone who can reach a public address can read the code, because the servers have no login.
pub fn warn_if_public(addr: SocketAddr) {
    if !addr.ip().is_loopback() {
        eprintln!(
            "[the-cartographer] warning: {addr} is reachable from other machines, without a login or encryption. \
             See \"Remote access\" in docs/mcp-reference.md."
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(rules: &AccessRules, host: &str, origin: Option<&str>) -> bool {
        let mut req = Request { headers: vec![("Host".into(), host.into())], ..Request::default() };
        req.headers.extend(origin.map(|o| ("Origin".to_string(), o.to_string())));
        rules.check(&req).is_ok()
    }

    #[test]
    fn parameters_are_decoded() {
        let req = Request { query: "q=a+b%2Fc%C3%A9&bad=%zz%4&flag&x=1=2".into(), ..Request::default() };
        let expected = [("q", "a b/cé"), ("bad", "%zz%4"), ("x", "1=2")];
        assert_eq!(req.params(), expected.map(|(name, value)| (name.to_string(), value.to_string())).into());
    }

    #[test]
    fn only_local_pages_and_named_hosts_get_in() {
        let default = AccessRules::default();
        for host in ["localhost:7421", "127.0.0.1", "[::1]:7421", "LOCALHOST.", "192.168.1.5:7420"] {
            assert!(check(&default, host, None), "{host}");
        }
        assert!(check(&default, "127.0.0.1:7420", Some("http://localhost:5173")));
        assert!(check(&default, "192.168.1.5:7420", Some("http://192.168.1.5:7420")));

        assert!(!check(&default, "evil.example:7421", None), "DNS rebinding");
        assert!(!check(&default, "evil.example", Some("http://evil.example")), "DNS rebinding");
        assert!(!check(&default, "localhost:evil", None), "malformed port");
        assert!(!check(&default, "[::1]evil.example", None), "trailing IPv6 suffix");
        for origin in [
            "https://evil.example",
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example",
            "http://[::1]evil.example",
            "http://localhost:evil",
            "http://localhost:7421/path",
            "http://192.168.1.9",
            "chrome-extension://localhost",
            "app://localhost",
            "localhost:5173",
            "null",
            "",
        ] {
            assert!(!check(&default, "127.0.0.1:7421", Some(origin)), "{origin}");
        }

        let named = AccessRules { allowed_hosts: vec!["Cartographer".into()] };
        assert!(check(&named, "cartographer:7421", Some("http://cartographer:7421")));
        assert!(!check(&named, "other:7421", None));
    }
}
