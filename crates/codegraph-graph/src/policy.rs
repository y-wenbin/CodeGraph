use crate::design_sync::compute_design_drift;
use crate::product_queries::feature_coverage;
use crate::queries::detect_file_cycles;
use anyhow::Result;
use codegraph_store::{GraphStore, Node};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn default_policy_version() -> u32 {
    1
}

fn default_max_depth() -> i64 {
    6
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyConfig {
    #[serde(default = "default_policy_version")]
    pub version: u32,
    #[serde(default)]
    pub forbid_paths: Vec<ForbidPathRule>,
    #[serde(default)]
    pub max_cycles: Option<usize>,
    #[serde(default)]
    pub fail_on_design_drift: bool,
    #[serde(default)]
    pub min_e2e_coverage: Option<f64>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            version: 1,
            forbid_paths: Vec::new(),
            max_cycles: None,
            fail_on_design_drift: false,
            min_e2e_coverage: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForbidPathRule {
    pub name: String,
    pub from: String,
    pub to: String,
    #[serde(default = "default_max_depth")]
    pub max_depth: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyViolation {
    pub rule: String,
    pub category: String,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicySummary {
    pub rules_evaluated: usize,
    pub cycles_found: usize,
    pub stale_design_implementations: usize,
    pub e2e_coverage_ratio: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyCheckReport {
    pub passed: bool,
    pub policy_file: String,
    pub violations: Vec<PolicyViolation>,
    pub summary: PolicySummary,
}

pub fn load_policy(repo_root: &Path, override_path: Option<&Path>) -> Result<(String, PolicyConfig)> {
    let path = override_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| repo_root.join(".codegraph/policy.yaml"));
    let display = path.to_string_lossy().to_string();
    if !path.is_file() {
        return Ok((display, PolicyConfig::default()));
    }
    let raw = std::fs::read_to_string(&path)?;
    let cfg: PolicyConfig = serde_yaml::from_str(&raw)?;
    Ok((display, cfg))
}

/// Evaluates `.codegraph/policy.yaml` rules against the live SQLite graph using bounded
/// recursive CTE path traversal (`forbid_paths`), cycle limits, design drift, and E2E coverage.
pub fn evaluate_policy(
    repo_root: &Path,
    store: &GraphStore,
    override_path: Option<&Path>,
) -> Result<PolicyCheckReport> {
    let (policy_file, cfg) = load_policy(repo_root, override_path)?;
    let mut violations: Vec<PolicyViolation> = Vec::new();
    let mut rules_evaluated = 0usize;

    let all_nodes = store.list_nodes()?;
    let node_by_id: HashMap<&str, &Node> = all_nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    // 1. Bounded recursive CTE evaluation for every `forbid_paths` rule
    for rule in &cfg.forbid_paths {
        rules_evaluated += 1;
        let depth = rule.max_depth.clamp(1, 12);
        let src_nodes: Vec<&Node> = all_nodes
            .iter()
            .filter(|n| matches_selector(n, &rule.from))
            .collect();
        let dst_ids: HashSet<&str> = all_nodes
            .iter()
            .filter(|n| matches_selector(n, &rule.to))
            .map(|n| n.id.as_str())
            .collect();

        if src_nodes.is_empty() || dst_ids.is_empty() {
            continue;
        }

        let mut reported_pairs: HashSet<(String, String)> = HashSet::new();
        for src in &src_nodes {
            let paths = store.find_bounded_dependency_paths(&src.id, depth, &dst_ids)?;
            for witness in paths {
                let target_id = witness.last().cloned().unwrap_or_default();
                if !reported_pairs.insert((src.id.clone(), target_id.clone())) {
                    continue;
                }
                let formatted_path: Vec<String> = witness
                    .iter()
                    .map(|nid| {
                        if let Some(n) = node_by_id.get(nid.as_str()) {
                            format!("{} ({}:{})", n.name, n.file_path, n.start_line)
                        } else {
                            nid.clone()
                        }
                    })
                    .collect();
                violations.push(PolicyViolation {
                    rule: rule.name.clone(),
                    category: "forbid_paths".to_string(),
                    message: format!(
                        "Forbidden path from `{}` to `{}`: {}",
                        rule.from,
                        rule.to,
                        formatted_path.join(" -> ")
                    ),
                    path: formatted_path,
                });
                if violations.len() >= 100 {
                    break;
                }
            }
            if violations.len() >= 100 {
                break;
            }
        }
    }

    // 2. `max_cycles` check
    let cycles = detect_file_cycles(store)?;
    if let Some(max_c) = cfg.max_cycles {
        rules_evaluated += 1;
        if cycles.len() > max_c {
            for cyc in &cycles {
                violations.push(PolicyViolation {
                    rule: format!("max_cycles <= {max_c}"),
                    category: "max_cycles".to_string(),
                    message: format!(
                        "Found {} circular dependencies (limit {max_c}): {}",
                        cycles.len(),
                        cyc.join(" -> ")
                    ),
                    path: cyc.clone(),
                });
            }
        }
    }

    // 3. `fail_on_design_drift` check
    let drift = compute_design_drift(store)?;
    let stale_count = drift.stale_implementations.len();
    if cfg.fail_on_design_drift {
        rules_evaluated += 1;
        for st in &drift.stale_implementations {
            violations.push(PolicyViolation {
                rule: "fail_on_design_drift".to_string(),
                category: "design_drift".to_string(),
                message: format!(
                    "Design prototype `{}` ({}) is newer than implementation `{}` ({})",
                    st.prototype_name, st.provider, st.code_node_id, st.code_file
                ),
                path: vec![st.prototype_id.clone(), st.code_node_id.clone()],
            });
        }
    }

    // 4. `min_e2e_coverage` check
    let cov = feature_coverage(store)?;
    let e2e_ratio = if !cov.features.is_empty() {
        let covered = cov.features.iter().filter(|f| f.e2e_tests > 0).count();
        Some(covered as f64 / cov.features.len() as f64)
    } else {
        None
    };
    if let Some(min_cov) = cfg.min_e2e_coverage {
        rules_evaluated += 1;
        if let Some(actual) = e2e_ratio {
            if actual + 1e-9 < min_cov {
                let uncovered: Vec<String> = cov
                    .features
                    .iter()
                    .filter(|f| f.e2e_tests == 0)
                    .map(|f| f.feature_name.clone())
                    .collect();
                violations.push(PolicyViolation {
                    rule: format!("min_e2e_coverage >= {:.0}%", min_cov * 100.0),
                    category: "min_e2e_coverage".to_string(),
                    message: format!(
                        "Feature E2E coverage is {:.1}% (below required {:.1}%); uncovered: {}",
                        actual * 100.0,
                        min_cov * 100.0,
                        uncovered.join(", ")
                    ),
                    path: uncovered,
                });
            }
        }
    }

    Ok(PolicyCheckReport {
        passed: violations.is_empty(),
        policy_file,
        violations,
        summary: PolicySummary {
            rules_evaluated,
            cycles_found: cycles.len(),
            stale_design_implementations: stale_count,
            e2e_coverage_ratio: e2e_ratio,
        },
    })
}

fn matches_selector(node: &Node, selector: &str) -> bool {
    let sel = selector.trim();
    if sel.is_empty() {
        return false;
    }
    if let Some(kind_pat) = sel.strip_prefix("kind:") {
        return node.kind.as_str().eq_ignore_ascii_case(kind_pat.trim());
    }
    if let Some(dom_pat) = sel.strip_prefix("domain:") {
        return node
            .community_id
            .as_deref()
            .map(|c| c.contains(dom_pat.trim()))
            .unwrap_or(false);
    }
    glob_match(sel, &node.file_path) || glob_match(sel, &node.id) || glob_match(sel, &node.name)
}

/// Simple deterministic glob matching supporting `*` and `**` wildcards.
fn glob_match(pattern: &str, text: &str) -> bool {
    if pattern == "*" || pattern == "**" {
        return true;
    }
    let norm_pat = pattern.replace("**/", "*");
    let parts: Vec<&str> = norm_pat.split('*').collect();
    if parts.len() == 1 {
        return text == pattern || text.starts_with(&format!("{pattern}/"));
    }
    let mut rest = text;
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 {
            if let Some(after) = rest.strip_prefix(part) {
                rest = after;
            } else {
                return false;
            }
        } else if idx == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(pos) = rest.find(part) {
            rest = &rest[pos + part.len()..];
        } else {
            return false;
        }
    }
    true
}
