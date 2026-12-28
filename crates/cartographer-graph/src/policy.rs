//! `check`: whether the graph keeps the rules of `.cartographer/policy.yaml`.

use crate::cycles::file_cycles;
use crate::design_sync::drift_of;
use crate::product_queries::coverage_of;
use crate::project_files::read_yaml;
use anyhow::{bail, Result};
use cartographer_store::names::project_path;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// A rule reports this many paths at most, and counts the others.
const MAX_REPORTED_PATHS: usize = 100;

fn default_policy_version() -> u32 {
    1
}

fn default_max_depth() -> i64 {
    6
}

/// Links with evidence in the source. The resolver's guesses score lower.
fn default_min_confidence() -> f64 {
    0.90
}

// An unknown key is an error, because a misspelled rule would otherwise never run
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// `forbid_paths` only follows links at least this certain
    #[serde(default = "default_min_confidence")]
    pub min_confidence: f64,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            version: 1,
            forbid_paths: Vec::new(),
            max_cycles: None,
            fail_on_design_drift: false,
            min_e2e_coverage: None,
            min_confidence: default_min_confidence(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForbidPathRule {
    pub name: String,
    pub from: String,
    pub to: String,
    #[serde(default = "default_max_depth")]
    pub max_depth: i64,
    /// Overrides the `min_confidence` of the policy
    #[serde(default)]
    pub min_confidence: Option<f64>,
    /// Passes when a selector matches nothing, for a layer that does not exist yet
    #[serde(default)]
    pub allow_empty: bool,
}

/// What one `forbid_paths` rule looked at.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForbidPathCheck {
    pub rule: String,
    pub from_matches: usize,
    pub to_matches: usize,
    pub max_depth: i64,
    pub min_confidence: f64,
    pub low_confidence_edges_ignored: usize,
    pub violations_omitted: usize,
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
    /// Rules with nothing to check, `allow_empty` ones included
    pub rules_not_evaluated: usize,
    /// Distinct links that at least one `forbid_paths` rule did not follow
    pub low_confidence_edges_ignored: usize,
    pub cycles_found: usize,
    pub stale_design_implementations: usize,
    pub e2e_coverage_ratio: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyCheckReport {
    pub passed: bool,
    pub policy_file: String,
    pub violations: Vec<PolicyViolation>,
    pub forbid_path_checks: Vec<ForbidPathCheck>,
    pub summary: PolicySummary,
}

pub fn load_policy(repo_root: &Path, override_path: Option<&Path>) -> Result<(String, PolicyConfig)> {
    let path = override_path.map_or_else(|| project_path(repo_root, "policy.yaml"), Path::to_path_buf);
    let display = path.to_string_lossy().to_string();
    // Having no policy is fine, but a file that somebody names has to exist
    if override_path.is_some() && !path.is_file() {
        bail!("policy file not found: {display}");
    }
    let cfg: PolicyConfig = read_yaml(&path)?;
    let thresholds = cfg.forbid_paths.iter().filter_map(|r| r.min_confidence);
    for value in thresholds.chain([cfg.min_confidence]).chain(cfg.min_e2e_coverage) {
        // Outside this range a rule could never fail, or never pass
        if !(0.0..=1.0).contains(&value) {
            bail!("{display}: `min_confidence` and `min_e2e_coverage` go from 0 to 1, not {value}");
        }
    }
    Ok((display, cfg))
}

/// Checks every rule of the policy. One that has nothing to check fails, as it would otherwise pass unnoticed.
pub fn evaluate_policy(
    repo_root: &Path,
    store: &GraphStore,
    override_path: Option<&Path>,
) -> Result<PolicyCheckReport> {
    let (policy_file, cfg) = load_policy(repo_root, override_path)?;
    let mut violations: Vec<PolicyViolation> = Vec::new();
    let mut rules_evaluated = 0usize;
    let mut rules_not_evaluated = 0usize;

    let all_nodes = store.list_nodes()?;
    let node_by_id: HashMap<&str, &Node> = all_nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let all_edges = store.list_edges()?;
    let dependencies = DependencyGraph::new(&all_edges);
    let mut forbid_path_checks = Vec::new();
    let mut ignored_links: HashSet<(&str, &str)> = HashSet::new();

    // How many nodes a selector matches, and all that it covers: a class does what its methods do
    let select = |selector: &str| -> Result<(usize, Vec<&str>)> {
        let matches: Vec<&Node> = all_nodes.iter().filter(|n| matches_selector(n, selector)).collect();
        let covered = store.with_members(&matches.iter().map(|n| n.id.clone()).collect::<Vec<_>>())?;
        // A layer ends with its files, although an `impl` in another one can add methods to its types
        let is_layer = |n: &&&Node| selector.trim().starts_with("domain:") || glob_match(selector.trim(), &n.file_path);
        let layer: HashSet<&str> = matches.iter().filter(is_layer).map(|n| n.file_path.as_str()).collect();
        let covered = covered.iter().filter_map(|id| node_by_id.get(id.as_str()));
        let covered = covered.filter(|n| layer.is_empty() || layer.contains(n.file_path.as_str()));
        Ok((matches.len(), covered.map(|n| n.id.as_str()).collect()))
    };

    for rule in &cfg.forbid_paths {
        let (from_matches, sources) = select(&rule.from)?;
        let (to_matches, targets) = select(&rule.to)?;
        let targets: HashSet<&str> = targets.into_iter().collect();
        let mut check = ForbidPathCheck {
            rule: rule.name.clone(),
            from_matches,
            to_matches,
            max_depth: rule.max_depth.clamp(1, 12),
            min_confidence: rule.min_confidence.unwrap_or(cfg.min_confidence),
            low_confidence_edges_ignored: 0,
            violations_omitted: 0,
        };

        if sources.is_empty() || targets.is_empty() {
            rules_not_evaluated += 1;
            if !rule.allow_empty {
                let empty: Vec<String> = [("from", &rule.from, from_matches), ("to", &rule.to, to_matches)]
                    .into_iter()
                    .filter(|(_, _, matches)| *matches == 0)
                    .map(|(side, selector, _)| format!("`{side}: {selector}` matched 0 nodes"))
                    .collect();
                violations.push(unevaluated(
                    &rule.name,
                    format!(
                        "this rule checked 0 files: {}. Correct the selector, or set `allow_empty: true` if this layer does not exist yet",
                        empty.join(" and ")
                    ),
                ));
            }
            forbid_path_checks.push(check);
            continue;
        }

        rules_evaluated += 1;
        let mut ignored = HashSet::new();
        let mut reported = 0;
        for src in sources {
            for path in dependencies.paths(src, check.max_depth, check.min_confidence, &targets, &mut ignored) {
                if reported == MAX_REPORTED_PATHS {
                    check.violations_omitted += 1;
                    continue;
                }
                reported += 1;
                let path: Vec<String> = path
                    .into_iter()
                    .map(|id| match node_by_id.get(id) {
                        Some(n) => format!("{} ({})", n.name, n.location()),
                        None => id.to_string(),
                    })
                    .collect();
                violations.push(PolicyViolation {
                    rule: rule.name.clone(),
                    category: "forbid_paths".to_string(),
                    message: format!(
                        "Forbidden path from `{}` to `{}`: {}",
                        rule.from,
                        rule.to,
                        path.join(" -> ")
                    ),
                    path,
                });
            }
        }
        check.low_confidence_edges_ignored = ignored.len();
        ignored_links.extend(ignored);
        forbid_path_checks.push(check);
    }

    let cycles = file_cycles(&all_edges);
    if let Some(max_c) = cfg.max_cycles {
        if all_nodes.is_empty() {
            rules_not_evaluated += 1;
            violations.push(unevaluated("max_cycles", "this rule checked 0 files: the index is empty"));
        } else {
            rules_evaluated += 1;
        }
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

    let drift = drift_of(&all_nodes, &all_edges, &store.list_files()?);
    let stale_count = drift.stale_implementations.len();
    if cfg.fail_on_design_drift {
        if drift.compared_links == 0 {
            rules_not_evaluated += 1;
            violations.push(unevaluated(
                "fail_on_design_drift",
                "this rule checked 0 designs: no code links to a design with a known date",
            ));
        } else {
            rules_evaluated += 1;
        }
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

    let cov = coverage_of(&all_nodes, &all_edges);
    let e2e_ratio = if !cov.features.is_empty() {
        let covered = cov.features.iter().filter(|f| f.e2e_tests > 0).count();
        Some(covered as f64 / cov.features.len() as f64)
    } else {
        None
    };
    if let Some(min_cov) = cfg.min_e2e_coverage {
        if let Some(actual) = e2e_ratio {
            rules_evaluated += 1;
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
        } else {
            rules_not_evaluated += 1;
            violations.push(unevaluated(
                "min_e2e_coverage",
                "this rule checked 0 features: the graph has none",
            ));
        }
    }

    if Path::new(&policy_file).is_file() && rules_evaluated + rules_not_evaluated == 0 {
        violations.push(unevaluated(
            "no_rules",
            format!(
                "{policy_file} has no rule, so nothing was checked. Add `forbid_paths`, `max_cycles`, \
                 `fail_on_design_drift: true` or `min_e2e_coverage`, or remove the file"
            ),
        ));
    }

    Ok(PolicyCheckReport {
        passed: violations.is_empty(),
        policy_file,
        violations,
        forbid_path_checks,
        summary: PolicySummary {
            rules_evaluated,
            rules_not_evaluated,
            low_confidence_edges_ignored: ignored_links.len(),
            cycles_found: cycles.len(),
            stale_design_implementations: stale_count,
            e2e_coverage_ratio: e2e_ratio,
        },
    })
}

fn unevaluated(rule: &str, message: impl Into<String>) -> PolicyViolation {
    PolicyViolation {
        rule: rule.to_string(),
        category: "unevaluated_rule".to_string(),
        message: message.into(),
        path: Vec::new(),
    }
}

/// Dependencies by source, each with the confidence of its most certain edge.
struct DependencyGraph<'a>(HashMap<&'a str, BTreeMap<&'a str, f64>>);

impl<'a> DependencyGraph<'a> {
    fn new(edges: &'a [Edge]) -> Self {
        let mut links: HashMap<&str, BTreeMap<&str, f64>> = HashMap::new();
        for e in edges {
            if matches!(
                e.kind,
                EdgeKind::Imports
                    | EdgeKind::Calls
                    | EdgeKind::Uses
                    | EdgeKind::Extends
                    | EdgeKind::Implements
                    | EdgeKind::Triggers
                    | EdgeKind::CallsRoute
                    | EdgeKind::ExposesRoute
                    | EdgeKind::ReadsTable
                    | EdgeKind::WritesTable
                    | EdgeKind::PublishesEvent
                    | EdgeKind::SubscribesEvent
            ) {
                let best = links.entry(&e.src_id).or_default().entry(&e.dst_id).or_insert(e.confidence);
                *best = best.max(e.confidence);
            }
        }
        Self(links)
    }

    /// Shortest path from `start` to every target within `max_depth` steps. Links below
    /// `min_confidence` are not followed, and end up in `ignored`.
    fn paths(
        &self,
        start: &'a str,
        max_depth: i64,
        min_confidence: f64,
        targets: &HashSet<&str>,
        ignored: &mut HashSet<(&'a str, &'a str)>,
    ) -> Vec<Vec<&'a str>> {
        let mut parent: HashMap<&str, &str> = HashMap::new();
        let mut hits = Vec::new();
        let mut frontier = vec![start];
        for _ in 0..max_depth {
            let mut next = Vec::new();
            for from in frontier {
                for (&to, &confidence) in self.0.get(from).into_iter().flatten() {
                    if confidence < min_confidence {
                        ignored.insert((from, to));
                    } else if to != start && !parent.contains_key(to) {
                        parent.insert(to, from);
                        next.push(to);
                        if targets.contains(to) {
                            hits.push(to);
                        }
                    }
                }
            }
            frontier = next;
        }
        hits.into_iter()
            .map(|hit| {
                let mut path: Vec<&str> =
                    std::iter::successors(Some(hit), |id| parent.get(id).copied()).collect();
                path.reverse();
                path
            })
            .collect()
    }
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

/// `*` and `**` stand for any text. A pattern without either also matches what is inside of that folder.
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
