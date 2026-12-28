//! The settings of `.cartographer/config.yaml`.

use crate::answer::clip;
use crate::project_files::read_yaml;
use anyhow::Result;
use cartographer_store::names::{project_file, project_path, CONFIG};
use serde::{Deserialize, Serialize};
use serde_yaml::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;
use strsim::jaro_winkler;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CartographerConfig {
    #[serde(default)]
    pub index: IndexConfig,
    #[serde(default)]
    pub tickets: TicketConfig,
    #[serde(default)]
    pub designs: DesignConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexConfig {
    #[serde(default = "default_max_file_bytes")]
    pub max_file_bytes: u64,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            max_file_bytes: default_max_file_bytes(),
        }
    }
}

fn default_max_file_bytes() -> u64 {
    1_048_576
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketConfig {
    #[serde(default = "default_hunk_commits")]
    pub diff_hunk_commits: usize,
    #[serde(default)]
    pub field_mappings: BTreeMap<String, TicketFieldMapping>,
}

impl Default for TicketConfig {
    fn default() -> Self {
        Self {
            diff_hunk_commits: default_hunk_commits(),
            field_mappings: BTreeMap::new(),
        }
    }
}

fn default_hunk_commits() -> usize {
    200
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TicketFieldMapping {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub epic: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub acceptance_criteria: Option<String>,
    #[serde(default)]
    pub linked_features: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignConfig {
    #[serde(default = "default_proto_dirs")]
    pub prototype_dirs: Vec<String>,
    #[serde(default)]
    pub custom_url_patterns: Vec<CustomUrlRule>,
}

impl Default for DesignConfig {
    fn default() -> Self {
        Self {
            prototype_dirs: default_proto_dirs(),
            custom_url_patterns: Vec::new(),
        }
    }
}

fn default_proto_dirs() -> Vec<String> {
    vec!["prototypes".into(), "designs".into(), "mockups".into()]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomUrlRule {
    pub provider: String,
    pub host_contains: String,
}

const MAX_UNKNOWN_KEYS: usize = 5;
const MAX_KEY_CHARS: usize = 60;

/// Which settings have no effect because The Cartographer doesn't know their keys. They are no error, because
/// another version may know them.
pub fn config_warning(repo_root: &Path) -> Option<String> {
    let given: Value = read_yaml(&project_path(repo_root, CONFIG)).ok()?;
    // Every key there is, with `*` where people choose a name
    let rule = CustomUrlRule { provider: String::new(), host_contains: String::new() };
    let known = CartographerConfig {
        tickets: TicketConfig {
            field_mappings: BTreeMap::from([("*".to_string(), TicketFieldMapping::default())]),
            ..Default::default()
        },
        designs: DesignConfig { custom_url_patterns: vec![rule], ..Default::default() },
        ..Default::default()
    };
    let known = serde_yaml::to_value(known).ok()?;

    let mut valid = Vec::new();
    collect_keys(&known, "", &mut valid);
    let mut unknown = Vec::new();
    collect_unknown_keys(&given, &known, "", &mut unknown);

    // The same key in another place, then the keys beside it, then any other
    let rank = |key: &str, valid: &str| {
        let ((place, name), (valid_place, valid_name)) = (split_key(key), split_key(valid));
        (name == valid_name, place == valid_place, jaro_winkler(name, valid_name))
    };
    let named: Vec<String> = unknown
        .iter()
        .take(MAX_UNKNOWN_KEYS)
        .filter_map(|key| {
            let nearest = valid.iter().max_by(|a, b| rank(key, a).partial_cmp(&rank(key, b)).unwrap_or(Ordering::Equal))?;
            Some(format!("`{}` (nearest valid key: `{nearest}`)", clip(key, MAX_KEY_CHARS)))
        })
        .collect();
    let more = match unknown.len() - named.len() {
        _ if unknown.is_empty() => return None,
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let file = project_file(repo_root, CONFIG);
    Some(format!("{file} has unknown keys, which have no effect: {}{more}.", named.join(", ")))
}

fn key_path(path: &str, key: &Value) -> String {
    let key = key.as_str().map_or_else(|| format!("{key:?}"), str::to_string);
    if path.is_empty() { key } else { format!("{path}.{key}") }
}

/// `index` and `max_file_bytes` for `index.max_file_bytes`.
fn split_key(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

/// The path of every key in `value`, such as `index.max_file_bytes`.
fn collect_keys(value: &Value, path: &str, found: &mut Vec<String>) {
    match value {
        Value::Mapping(map) => {
            for (key, value) in map {
                let path = key_path(path, key);
                collect_keys(value, &path, found);
                found.push(path);
            }
        }
        Value::Sequence(items) => items.iter().for_each(|item| collect_keys(item, path, found)),
        _ => {}
    }
}

fn collect_unknown_keys(given: &Value, known: &Value, path: &str, found: &mut Vec<String>) {
    match (given, known) {
        (Value::Mapping(given), Value::Mapping(known)) => {
            for (key, value) in given {
                let path = key_path(path, key);
                match known.get(key).or_else(|| known.get("*")) {
                    Some(known) => collect_unknown_keys(value, known, &path, found),
                    None => found.push(path),
                }
            }
        }
        (Value::Sequence(given), Value::Sequence(known)) => {
            for (item, known) in given.iter().zip(known.iter().cycle()) {
                collect_unknown_keys(item, known, path, found);
            }
        }
        _ => {}
    }
}

/// Loads `.cartographer/config.yaml` if present; falls back cleanly to defaults when absent.
pub fn load_config(repo_root: &Path) -> Result<CartographerConfig> {
    read_yaml(&project_path(repo_root, CONFIG))
}
