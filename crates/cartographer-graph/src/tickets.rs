//! Imports tickets from exported files, the GitHub CLI or a command of the user.

use crate::config::TicketFieldMapping;
use anyhow::{bail, Result};
use cartographer_store::names::project_file;
use cartographer_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, Provenance,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TicketRecord {
    pub id: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub epic: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub acceptance_criteria: String,
    #[serde(default)]
    pub linked_features: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketSyncReport {
    pub provider: String,
    pub tickets_synced: usize,
    pub feature_links_added: usize,
}

/// Reads tickets from JSON, YAML or CSV. `mapping` names the fields of a tracker that has names of its own.
pub fn sync_tickets_from_file(
    repo_root: &Path,
    store: &mut GraphStore,
    path: &Path,
    provider: &str,
    mapping: Option<&TicketFieldMapping>,
) -> Result<TicketSyncReport> {
    let raw = std::fs::read_to_string(path)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let records = if ext == "csv" {
        parse_csv_tickets(&raw, provider, mapping)
    } else {
        let val: Value = if ext == "yaml" || ext == "yml" {
            serde_yaml::from_str(&raw)?
        } else {
            serde_json::from_str(&raw)?
        };
        parse_value_tickets(&val, provider, mapping)?
    };

    persist_tickets(repo_root, store, provider, &records)
}

/// Reads the last 100 issues with the `gh` CLI, which has the credentials.
pub fn sync_tickets_from_github_cli(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<TicketSyncReport> {
    let out = Command::new("gh")
        .args([
            "issue",
            "list",
            "--state",
            "all",
            "--limit",
            "100",
            "--json",
            "number,title,state,url,body",
        ])
        .current_dir(repo_root)
        .output()?;
    if !out.status.success() {
        bail!(
            "gh issue list failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let issues: Value = serde_json::from_slice(&out.stdout)?;
    let mut records = Vec::new();
    for issue in issues.as_array().into_iter().flatten() {
        let Some(number) = issue.get("number").and_then(Value::as_u64).filter(|number| *number > 0) else { continue };
        let text = |key: &str| issue.get(key).and_then(Value::as_str).unwrap_or_default();
        records.push(TicketRecord {
            id: format!("GH-{number}"),
            provider: "github".into(),
            title: text("title").to_string(),
            status: text("state").to_ascii_lowercase(),
            url: text("url").to_string(),
            acceptance_criteria: text("body").chars().take(400).collect(),
            ..Default::default()
        });
    }
    persist_tickets(repo_root, store, "github", &records)
}

/// Runs a command of the user that prints tickets as JSON.
pub fn sync_tickets_from_custom_cmd(
    repo_root: &Path,
    store: &mut GraphStore,
    cmd_str: &str,
    provider: &str,
    mapping: Option<&TicketFieldMapping>,
) -> Result<TicketSyncReport> {
    let (shell, flag) = if cfg!(windows) { ("cmd", "/C") } else { ("sh", "-c") };
    let out = Command::new(shell).args([flag, cmd_str]).current_dir(repo_root).output()?;
    if !out.status.success() {
        bail!(
            "custom ticket command failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let val: Value = serde_json::from_slice(&out.stdout)?;
    let records = parse_value_tickets(&val, provider, mapping)?;
    persist_tickets(repo_root, store, provider, &records)
}

fn persist_tickets(
    repo_root: &Path,
    store: &mut GraphStore,
    default_provider: &str,
    records: &[TicketRecord],
) -> Result<TicketSyncReport> {
    let now = unix_now();
    let mut nodes = Vec::with_capacity(records.len());
    let mut links = Vec::with_capacity(records.len());
    let mut edges = Vec::new();

    for rec in records {
        if rec.id.trim().is_empty() {
            continue;
        }
        let prov = if rec.provider.is_empty() {
            default_provider.to_string()
        } else {
            rec.provider.clone()
        };
        let tid = format!("ticket::{}", rec.id.trim());
        let mut n = Node::new(
            tid.clone(),
            NodeKind::Ticket,
            rec.id.trim(),
            format!("ticket::{prov}::{}", rec.id.trim()),
            project_file(repo_root, &format!("tickets.{prov}")),
            0,
            0,
        );
        n.signature = rec.title.clone();
        n.docstring = if rec.acceptance_criteria.is_empty() {
            rec.title.clone()
        } else {
            format!("{} — {}", rec.title, rec.acceptance_criteria)
        };
        n.metrics_json = serde_json::json!({
            "provider": prov,
            "status": rec.status,
            "priority": rec.priority,
            "epic": rec.epic,
            "url": rec.url,
        })
        .to_string();
        nodes.push(n);

        links.push(ExternalLink {
            id: format!("ext::{prov}::{}", rec.id.trim()),
            node_id: tid.clone(),
            provider: prov.clone(),
            external_id: rec.id.trim().to_string(),
            title: rec.title.clone(),
            status: rec.status.clone(),
            priority: rec.priority.clone(),
            epic: rec.epic.clone(),
            url: rec.url.clone(),
            metadata_json: serde_json::json!({
                "acceptance_criteria": rec.acceptance_criteria
            })
            .to_string(),
            updated_at: now,
        });

        for feat in &rec.linked_features {
            let fid = if feat.starts_with("feature::") {
                feat.clone()
            } else {
                format!("feature::{feat}")
            };
            edges.push(Edge::new(
                fid,
                tid.clone(),
                EdgeKind::TrackedBy,
                Provenance::TicketSync,
                1.0,
                0,
            ));
        }
    }

    let feature_links_added = edges.len();
    let tickets_synced = nodes.len();
    store.upsert_nodes(&nodes)?;
    store.upsert_external_links(&links)?;
    if !edges.is_empty() {
        store.upsert_edges(&edges)?;
    }

    Ok(TicketSyncReport {
        provider: default_provider.to_string(),
        tickets_synced,
        feature_links_added,
    })
}

fn parse_value_tickets(
    val: &Value,
    provider: &str,
    mapping: Option<&TicketFieldMapping>,
) -> Result<Vec<TicketRecord>> {
    // A plain array, or the envelope of a tracker: a Lark Bitable has `data.items`, Jira `issues`, Linear `nodes`
    let envelopes = ["/data/items", "/items", "/issues", "/nodes", "/tickets"];
    let Some(items) = [val].into_iter().chain(envelopes.iter().filter_map(|path| val.pointer(path))).find_map(Value::as_array)
    else {
        bail!("unsupported ticket JSON structure (expected array or items/issues/nodes/tickets envelope)");
    };
    let read = |item: &Value| match mapping {
        Some(mapping) => Some(mapped_ticket(item, provider, mapping, &[','])),
        None => serde_json::from_value::<TicketRecord>(item.clone()).ok(),
    };
    Ok(items.iter().filter_map(read).filter(|ticket| !ticket.id.is_empty()).collect())
}

fn parse_csv_tickets(raw: &str, provider: &str, mapping: Option<&TicketFieldMapping>) -> Vec<TicketRecord> {
    let mut rows = raw.lines().filter(|l| !l.trim().is_empty()).map(split_csv_row);
    let Some(headers) = rows.next() else { return Vec::new() };
    // Without a mapping, the columns have the names of our fields
    let own_names = TicketFieldMapping {
        id: "id".into(),
        title: Some("title".into()),
        status: Some("status".into()),
        priority: Some("priority".into()),
        epic: Some("epic".into()),
        url: Some("url".into()),
        acceptance_criteria: Some("acceptance_criteria".into()),
        linked_features: None,
    };
    let mapping = mapping.unwrap_or(&own_names);
    rows.map(|columns| {
        let columns = columns.into_iter().map(Value::String).chain(std::iter::repeat(Value::String(String::new())));
        let row = Value::Object(headers.iter().cloned().zip(columns).collect());
        mapped_ticket(&row, provider, mapping, &[';', ','])
    })
    .filter(|ticket| !ticket.id.is_empty())
    .collect()
}

/// The ticket in `item`, whose fields are where `mapping` says.
fn mapped_ticket(item: &Value, provider: &str, mapping: &TicketFieldMapping, separators: &[char]) -> TicketRecord {
    let read = |path: &Option<String>| path.as_deref().map(|path| read_dot_path(item, path)).unwrap_or_default();
    let features = read(&mapping.linked_features);
    TicketRecord {
        id: read_dot_path(item, &mapping.id),
        provider: provider.to_string(),
        title: read(&mapping.title),
        status: read(&mapping.status),
        priority: read(&mapping.priority),
        epic: read(&mapping.epic),
        url: read(&mapping.url),
        acceptance_criteria: read(&mapping.acceptance_criteria),
        linked_features: features.split(separators).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect(),
    }
}

fn read_dot_path(val: &Value, path: &str) -> String {
    let mut cur = val;
    for seg in path.split('.') {
        if let Some(next) = cur.get(seg) {
            cur = next;
        } else {
            return String::new();
        }
    }
    match cur {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn split_csv_row(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                cols.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    cols.push(cur.trim().to_string());
    cols
}
