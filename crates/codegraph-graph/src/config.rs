use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CodeGraphConfig {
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
    #[serde(default = "default_storage_mode")]
    pub storage_mode: String,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            max_file_bytes: default_max_file_bytes(),
            storage_mode: default_storage_mode(),
        }
    }
}

fn default_max_file_bytes() -> u64 {
    1_048_576
}

fn default_storage_mode() -> String {
    "local".to_string()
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

/// Loads `.codegraph/config.yaml` if present; falls back cleanly to defaults when absent.
pub fn load_config(repo_root: &Path) -> Result<CodeGraphConfig> {
    let path = repo_root.join(".codegraph/config.yaml");
    if !path.is_file() {
        return Ok(CodeGraphConfig::default());
    }
    let raw = std::fs::read_to_string(&path)?;
    let cfg: CodeGraphConfig = serde_yaml::from_str(&raw)?;
    Ok(cfg)
}
