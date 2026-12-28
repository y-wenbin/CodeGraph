//! The local server of the Explorer: its files, its API, and events for open pages when the graph changes.

use crate::embedded_ui::serve_ui;
use crate::explorer_api::{answer_api, LiveGraph};
use crate::http::{listen, serve, spawn_on_free_port, warn_if_public, AccessRules, Reply, ServerHandle};
use crate::pipeline::run_adaptive_enrichment;
use anyhow::{bail, Result};
use cartographer_graph::sync_annotations;
use cartographer_parser::sync_dirty_files;
use cartographer_store::GraphStore;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub struct ServerConfig {
    pub repo_root: PathBuf,
    pub db_path: PathBuf,
    pub ui_dist_dir: Option<PathBuf>,
    pub watch_interval_ms: u64,
}

/// Starts the local HTTP + SSE server and blocks until the process ends (for CLI `the-cartographer serve`).
pub fn run_http_server(config: ServerConfig, host: &str, port: u16, rules: AccessRules) -> Result<()> {
    let listener = listen(host, port)?;
    let addr = listener.local_addr()?;
    warn_if_public(addr);
    eprintln!(
        "the-cartographer Explorer server listening on http://{addr} (repo: {})",
        config.repo_root.display()
    );
    serve_explorer(&listener, config, rules, Arc::default());
    Ok(())
}

/// Serves on a free local port from a background thread.
pub fn spawn_ephemeral_server(config: ServerConfig) -> Result<ServerHandle> {
    spawn_on_free_port(move |listener, stopped| serve_explorer(&listener, config, AccessRules::default(), stopped))
}

fn serve_explorer(listener: &TcpListener, config: ServerConfig, rules: AccessRules, stopped: Arc<AtomicBool>) {
    let state = Arc::new((config, LiveGraph::default()));
    {
        // Read before the first page can load, so that no change after that goes unseen
        let start = GraphStore::open(&state.0.db_path).and_then(|store| store.last_change()).ok();
        let (state, stopped) = (Arc::clone(&state), Arc::clone(&stopped));
        thread::spawn(move || watch(&state.0, &state.1, start, &stopped));
    }
    let is_stopped = Arc::clone(&stopped);
    serve(listener, rules, &stopped, move |req, mut reply| {
        let (config, graph) = &*state;
        match req.path.as_str() {
            "/api/events" if req.method == "GET" => send_events(reply, graph, &is_stopped),
            path if path.starts_with("/api/") => answer_api(req, &mut reply, config, graph),
            path => serve_ui(&mut reply, path, config.ui_dist_dir.as_deref()),
        }
    });
}

fn watch(config: &ServerConfig, graph: &LiveGraph, mut seen: Option<Option<String>>, stopped: &AtomicBool) {
    let interval = Duration::from_millis(config.watch_interval_ms.max(250));
    loop {
        thread::sleep(interval);
        if stopped.load(Ordering::SeqCst) {
            break;
        }
        // Also notices what the CLI and agents indexed in the meantime
        let Ok(change) = refresh(config) else { continue };
        if seen.replace(change.clone()).is_some_and(|before| before != change) {
            graph.changed();
        }
    }
}

/// Indexes what changed on disk. Returns the last change of the database, whoever made it.
fn refresh(config: &ServerConfig) -> Result<Option<String>> {
    if !config.repo_root.is_dir() {
        bail!("{} no longer exists", config.repo_root.display());
    }
    let mut store = GraphStore::open(&config.db_path)?;
    if sync_dirty_files(&config.repo_root, &mut store)?.needs_enrichment {
        if let Err(e) = run_adaptive_enrichment(&config.repo_root, &mut store, None) {
            eprintln!("[cartographer-server] warning: background enrichment failed: {e}");
        }
    }
    // Runs too often to repeat an error here. `/api/stats` shows it.
    let _ = sync_annotations(&config.repo_root, &mut store);
    store.last_change()
}

fn send_events(mut reply: Reply, graph: &LiveGraph, stopped: &AtomicBool) -> Result<()> {
    const TICK: Duration = Duration::from_millis(150);
    const KEEPALIVE_TICKS: u32 = 100;

    reply.start_events()?;
    let mut sent = graph.revision();
    reply.push(&format!("event: connected\ndata: {{\"revision\":{sent}}}\n\n"))?;
    let mut ticks = 0u32;
    while !stopped.load(Ordering::SeqCst) {
        thread::sleep(TICK);
        let revision = graph.revision();
        if revision != sent {
            sent = revision;
            reply.push(&format!("event: reindex\ndata: {{\"revision\":{revision}}}\n\n"))?;
            continue;
        }
        ticks += 1;
        if ticks.is_multiple_of(KEEPALIVE_TICKS) {
            reply.push(": keepalive\n\n")?;
        }
    }
    Ok(())
}
