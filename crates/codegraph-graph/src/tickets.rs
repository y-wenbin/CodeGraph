use crate::config::TicketFieldMapping;
use anyhow::{anyhow, Result};
use codegraph_store::{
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

/// Ingests tickets from JSON, YAML, or CSV using either canonical fields or a custom
/// dot-path `TicketFieldMapping` (supporting Lark Bitables, Jira, Linear, GitHub, Notion, CSV).
pub fn sync_tickets_from_file(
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
        parse_csv_tickets(&raw, provider, mapping)?
    } else {
        let val: Value = if ext == "yaml" || ext == "yml" {
            serde_yaml::from_str(&raw)?
        } else {
            serde_json::from_str(&raw)?
        };
        parse_value_tickets(&val, provider, mapping)?
    };

    persist_tickets(store, provider, &records)
}

/// Syncs open/recent GitHub Issues via local `gh` CLI (zero extra credentials needed).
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
        anyhow::bail!(
            "gh issue list failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let val: Value = serde_json::from_slice(&out.stdout)?;
    let arr = val.as_array().cloned().unwrap_or_default();
    let mut records = Vec::new();
    for item in arr {
        let num = item.get("number").and_then(|v| v.as_u64()).unwrap_or(0);
        if num == 0 {
            continue;
        }
        records.push(TicketRecord {
            id: format!("GH-{num}"),
            provider: "github".into(),
            title: item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            status: item
                .get("state")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase(),
            priority: String::new(),
            epic: String::new(),
            url: item
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            acceptance_criteria: item
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(400)
                .collect(),
            linked_features: Vec::new(),
        });
    }
    persist_tickets(store, "github", &records)
}

/// Universal custom tracker adapter: executes a user command outputting JSON records and applies field mapping.
pub fn sync_tickets_from_custom_cmd(
    repo_root: &Path,
    store: &mut GraphStore,
    cmd_str: &str,
    provider: &str,
    mapping: Option<&TicketFieldMapping>,
) -> Result<TicketSyncReport> {
    let out = if cfg!(windows) {
        Command::new("cmd")
            .args(["/C", cmd_str])
            .current_dir(repo_root)
            .output()?
    } else {
        Command::new("sh")
            .args(["-c", cmd_str])
            .current_dir(repo_root)
            .output()?
    };
    if !out.status.success() {
        anyhow::bail!(
            "custom ticket command failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let val: Value = serde_json::from_slice(&out.stdout)?;
    let records = parse_value_tickets(&val, provider, mapping)?;
    persist_tickets(store, provider, &records)
}

fn persist_tickets(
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
            format!(".codegraph/tickets.{prov}"),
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
    // Support top-level array OR standard tracker envelopes:
    // Lark Bitable `data.items[]`, Jira `issues[]`, Linear `nodes[]`, or `tickets[]` / `items[]`
    let items: &[Value] = if let Some(arr) = val.as_array() {
        arr
    } else if let Some(arr) = val
        .get("data")
        .and_then(|d| d.get("items"))
        .and_then(|v| v.as_array())
    {
        arr
    } else if let Some(arr) = val.get("items").and_then(|v| v.as_array()) {
        arr
    } else if let Some(arr) = val.get("issues").and_then(|v| v.as_array()) {
        arr
    } else if let Some(arr) = val.get("nodes").and_then(|v| v.as_array()) {
        arr
    } else if let Some(arr) = val.get("tickets").and_then(|v| v.as_array()) {
        arr
    } else {
        return Err(anyhow!("unsupported ticket JSON structure (expected array or items/issues/nodes/tickets envelope)"));
    };

    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if let Some(map) = mapping {
            let id = read_dot_path(item, &map.id);
            if id.is_empty() {
                continue;
            }
            let linked_str = map
                .linked_features
                .as_deref()
                .map(|p| read_dot_path(item, p))
                .unwrap_or_default();
            let linked_features = linked_str
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            out.push(TicketRecord {
                id,
                provider: provider.to_string(),
                title: map
                    .title
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                status: map
                    .status
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                priority: map
                    .priority
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                epic: map
                    .epic
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                url: map
                    .url
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                acceptance_criteria: map
                    .acceptance_criteria
                    .as_deref()
                    .map(|p| read_dot_path(item, p))
                    .unwrap_or_default(),
                linked_features,
            });
        } else if let Ok(mut rec) = serde_json::from_value::<TicketRecord>(item.clone()) {
            if rec.provider.is_empty() {
                rec.provider = provider.to_string();
            }
            if !rec.id.is_empty() {
                out.push(rec);
            }
        }
    }
    Ok(out)
}

fn parse_csv_tickets(
    raw: &str,
    provider: &str,
    mapping: Option<&TicketFieldMapping>,
) -> Result<Vec<TicketRecord>> {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return Ok(Vec::new());
    };
    let headers = split_csv_row(header_line);
    let mut out = Vec::new();

    for line in lines {
        let cols = split_csv_row(line);
        let mut obj = serde_json::Map::new();
        for (idx, h) in headers.iter().enumerate() {
            let val = cols.get(idx).cloned().unwrap_or_default();
            obj.insert(h.trim().to_string(), Value::String(val));
        }
        let row_val = Value::Object(obj);
        if let Some(map) = mapping {
            let id = read_dot_path(&row_val, &map.id);
            if id.is_empty() {
                continue;
            }
            let linked = map
                .linked_features
                .as_deref()
                .map(|p| read_dot_path(&row_val, p))
                .unwrap_or_default()
                .split(';')
                .flat_map(|s| s.split(','))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            out.push(TicketRecord {
                id,
                provider: provider.to_string(),
                title: map.title.as_deref().map(|p| read_dot_path(&row_val, p)).unwrap_or_default(),
                status: map.status.as_deref().map(|p| read_dot_path(&row_val, p)).unwrap_or_default(),
                priority: map.priority.as_deref().map(|p| read_dot_path(&row_val, p)).unwrap_or_default(),
                epic: map.epic.as_deref().map(|p| read_dot_path(&row_val, p)).unwrap_or_default(),
                url: map.url.as_deref().map(|p| read_dot_path(&row_val, p)).unwrap_or_default(),
                acceptance_criteria: map
                    .acceptance_criteria
                    .as_deref()
                    .map(|p| read_dot_path(&row_val, p))
                    .unwrap_or_default(),
                linked_features: linked,
            });
        } else {
            let id = read_dot_path(&row_val, "id");
            if id.is_empty() {
                continue;
            }
            out.push(TicketRecord {
                id,
                provider: provider.to_string(),
                title: read_dot_path(&row_val, "title"),
                status: read_dot_path(&row_val, "status"),
                priority: read_dot_path(&row_val, "priority"),
                epic: read_dot_path(&row_val, "epic"),
                url: read_dot_path(&row_val, "url"),
                acceptance_criteria: read_dot_path(&row_val, "acceptance_criteria"),
                linked_features: Vec::new(),
            });
        }
    }
    Ok(out)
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
