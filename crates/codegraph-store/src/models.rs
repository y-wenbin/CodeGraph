use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    File,
    Module,
    Class,
    Interface,
    Struct,
    Trait,
    Enum,
    Function,
    Method,
    Test,
    Route,
    Table,
    Event,
    Concept,
    Feature,
    Prototype,
    DesignComponent,
    UiSurface,
    UiElement,
    Ticket,
    FeatureFlag,
    Requirement,
    Unknown,
}

impl NodeKind {
    /// Something that a source file declares, unlike routes, tables, tickets or UI elements.
    pub fn is_code_symbol(&self) -> bool {
        matches!(
            self,
            Self::Module | Self::Class | Self::Interface | Self::Struct | Self::Trait | Self::Enum
                | Self::Function | Self::Method | Self::Test
        )
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Module => "module",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Struct => "struct",
            Self::Trait => "trait",
            Self::Enum => "enum",
            Self::Function => "function",
            Self::Method => "method",
            Self::Test => "test",
            Self::Route => "route",
            Self::Table => "table",
            Self::Event => "event",
            Self::Concept => "concept",
            Self::Feature => "feature",
            Self::Prototype => "prototype",
            Self::DesignComponent => "design_component",
            Self::UiSurface => "ui_surface",
            Self::UiElement => "ui_element",
            Self::Ticket => "ticket",
            Self::FeatureFlag => "feature_flag",
            Self::Requirement => "requirement",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "file" => Self::File,
            "module" | "namespace" | "package" => Self::Module,
            "class" => Self::Class,
            "interface" => Self::Interface,
            "struct" => Self::Struct,
            "trait" => Self::Trait,
            "enum" => Self::Enum,
            "function" | "fn" => Self::Function,
            "method" => Self::Method,
            "test" => Self::Test,
            "route" | "endpoint" => Self::Route,
            "table" => Self::Table,
            "event" => Self::Event,
            "concept" => Self::Concept,
            "feature" => Self::Feature,
            "prototype" | "design_frame" | "frame" => Self::Prototype,
            "design_component" | "token" => Self::DesignComponent,
            "ui_surface" | "screen" | "page" => Self::UiSurface,
            "ui_element" | "button" | "control" => Self::UiElement,
            "ticket" | "issue" => Self::Ticket,
            "feature_flag" | "flag" => Self::FeatureFlag,
            "requirement" | "spec" | "prd" => Self::Requirement,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EdgeKind {
    Contains,
    Imports,
    Calls,
    Extends,
    Implements,
    Uses,
    Tests,
    CoChangesWith,
    ExposesRoute,
    CallsRoute,
    ReadsTable,
    WritesTable,
    PublishesEvent,
    SubscribesEvent,
    RationaleFor,
    ImplementsFeature,
    DesignedIn,
    TokensFrom,
    ContainsUi,
    Triggers,
    TrackedBy,
    GatedBy,
    SpecifiedBy,
    VerifiedByE2e,
    Related,
}

impl EdgeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Contains => "CONTAINS",
            Self::Imports => "IMPORTS",
            Self::Calls => "CALLS",
            Self::Extends => "EXTENDS",
            Self::Implements => "IMPLEMENTS",
            Self::Uses => "USES",
            Self::Tests => "TESTS",
            Self::CoChangesWith => "CO_CHANGES_WITH",
            Self::ExposesRoute => "EXPOSES_ROUTE",
            Self::CallsRoute => "CALLS_ROUTE",
            Self::ReadsTable => "READS_TABLE",
            Self::WritesTable => "WRITES_TABLE",
            Self::PublishesEvent => "PUBLISHES_EVENT",
            Self::SubscribesEvent => "SUBSCRIBES_EVENT",
            Self::RationaleFor => "RATIONALE_FOR",
            Self::ImplementsFeature => "IMPLEMENTS_FEATURE",
            Self::DesignedIn => "DESIGNED_IN",
            Self::TokensFrom => "TOKENS_FROM",
            Self::ContainsUi => "CONTAINS_UI",
            Self::Triggers => "TRIGGERS",
            Self::TrackedBy => "TRACKED_BY",
            Self::GatedBy => "GATED_BY",
            Self::SpecifiedBy => "SPECIFIED_BY",
            Self::VerifiedByE2e => "VERIFIED_BY_E2E",
            Self::Related => "RELATED",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "CONTAINS" | "METHOD" => Self::Contains,
            "IMPORTS" | "IMPORTS_FROM" => Self::Imports,
            "CALLS" => Self::Calls,
            "EXTENDS" | "INHERITS" => Self::Extends,
            "IMPLEMENTS" => Self::Implements,
            "USES" => Self::Uses,
            "TESTS" => Self::Tests,
            "CO_CHANGES_WITH" => Self::CoChangesWith,
            "EXPOSES_ROUTE" => Self::ExposesRoute,
            "CALLS_ROUTE" => Self::CallsRoute,
            "READS_TABLE" => Self::ReadsTable,
            "WRITES_TABLE" => Self::WritesTable,
            "PUBLISHES_EVENT" => Self::PublishesEvent,
            "SUBSCRIBES_EVENT" => Self::SubscribesEvent,
            "RATIONALE_FOR" => Self::RationaleFor,
            "IMPLEMENTS_FEATURE" => Self::ImplementsFeature,
            "DESIGNED_IN" => Self::DesignedIn,
            "TOKENS_FROM" => Self::TokensFrom,
            "CONTAINS_UI" => Self::ContainsUi,
            "TRIGGERS" => Self::Triggers,
            "TRACKED_BY" => Self::TrackedBy,
            "GATED_BY" => Self::GatedBy,
            "SPECIFIED_BY" => Self::SpecifiedBy,
            "VERIFIED_BY_E2E" => Self::VerifiedByE2e,
            _ => Self::Related,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Provenance {
    CompilerVerified,
    AstExtracted,
    UiExtracted,
    DesignSync,
    FrameworkRule,
    TicketSync,
    ProductManifest,
    GitObserved,
    Inferred,
    Ambiguous,
    AgentInferred,
    HumanAnnotated,
}

impl Provenance {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CompilerVerified => "COMPILER_VERIFIED",
            Self::AstExtracted => "AST_EXTRACTED",
            Self::UiExtracted => "UI_EXTRACTED",
            Self::DesignSync => "DESIGN_SYNC",
            Self::FrameworkRule => "FRAMEWORK_RULE",
            Self::TicketSync => "TICKET_SYNC",
            Self::ProductManifest => "PRODUCT_MANIFEST",
            Self::GitObserved => "GIT_OBSERVED",
            Self::Inferred => "INFERRED",
            Self::Ambiguous => "AMBIGUOUS",
            Self::AgentInferred => "AGENT_INFERRED",
            Self::HumanAnnotated => "HUMAN_ANNOTATED",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "COMPILER_VERIFIED" => Self::CompilerVerified,
            "AST_EXTRACTED" | "EXTRACTED" => Self::AstExtracted,
            "UI_EXTRACTED" => Self::UiExtracted,
            "DESIGN_SYNC" => Self::DesignSync,
            "FRAMEWORK_RULE" => Self::FrameworkRule,
            "TICKET_SYNC" => Self::TicketSync,
            "PRODUCT_MANIFEST" => Self::ProductManifest,
            "GIT_OBSERVED" => Self::GitObserved,
            "INFERRED" => Self::Inferred,
            "AMBIGUOUS" => Self::Ambiguous,
            "AGENT_INFERRED" => Self::AgentInferred,
            "HUMAN_ANNOTATED" => Self::HumanAnnotated,
            _ => Self::Inferred,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub lang: String,
    pub content_hash: String,
    pub mtime_ns: i64,
    pub loc: i64,
    pub git_churn: i64,
    pub last_modified_ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRefRecord {
    pub file_path: String,
    pub ref_kind: String,
    pub src_id: String,
    pub target_name: String,
    pub extra: String,
    pub line: i64,
    pub flags: i64,
}

/// Everything that is derived from the text of one file alone.
#[derive(Debug, Clone)]
pub struct IndexedFile {
    pub file: FileRecord,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub refs: Vec<FileRefRecord>,
}

/// Files that wait for the enrichment, with the hash of the text it is going to read.
#[derive(Debug, Clone)]
pub struct PendingEnrichment {
    pub(crate) files: Vec<(String, String)>,
    pub(crate) token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub name: String,
    pub qualified_name: String,
    pub file_path: String,
    pub start_line: i64,
    pub end_line: i64,
    pub signature: String,
    pub docstring: String,
    pub summary: String,
    pub content_hash: String,
    pub community_id: Option<String>,
    pub metrics_json: String,
}

impl Node {
    pub fn new(
        id: impl Into<String>,
        kind: NodeKind,
        name: impl Into<String>,
        qualified_name: impl Into<String>,
        file_path: impl Into<String>,
        start_line: i64,
        end_line: i64,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            qualified_name: qualified_name.into(),
            file_path: file_path.into(),
            start_line,
            end_line,
            signature: String::new(),
            docstring: String::new(),
            summary: String::new(),
            content_hash: String::new(),
            community_id: None,
            metrics_json: "{}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub src_id: String,
    pub dst_id: String,
    pub kind: EdgeKind,
    pub provenance: Provenance,
    pub confidence: f64,
    pub line: i64,
    pub metadata_json: String,
}

impl Edge {
    pub fn new(
        src_id: impl Into<String>,
        dst_id: impl Into<String>,
        kind: EdgeKind,
        provenance: Provenance,
        confidence: f64,
        line: i64,
    ) -> Self {
        Self {
            src_id: src_id.into(),
            dst_id: dst_id.into(),
            kind,
            provenance,
            confidence,
            line,
            metadata_json: "{}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Community {
    pub id: String,
    pub parent_id: Option<String>,
    pub level: i64,
    pub name: String,
    pub summary: String,
    pub cohesion: f64,
    pub node_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub target_id: String,
    pub author: String,
    pub kind: String,
    pub body: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalLink {
    pub id: String,
    pub node_id: String,
    pub provider: String,
    pub external_id: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub epic: String,
    pub url: String,
    pub metadata_json: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapabilityProfile {
    pub languages: Vec<String>,
    pub has_git: bool,
    pub has_ui_layer: bool,
    pub ui_frameworks: Vec<String>,
    pub has_product_manifest: bool,
    pub has_custom_config: bool,
    pub ticket_sources: Vec<String>,
    pub design_sources: Vec<String>,
    pub available_scip_indexers: Vec<String>,
    pub counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocateHit {
    pub node: Node,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraversalNode {
    pub node_id: String,
    pub depth: i64,
    pub via_kind: String,
    pub from_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotEdgeRecord {
    pub src_id: String,
    pub dst_id: String,
    pub kind: String,
    pub provenance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDiff {
    pub base: String,
    pub head: String,
    pub added_edges: Vec<SnapshotEdgeRecord>,
    pub removed_edges: Vec<SnapshotEdgeRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphStats {
    pub files: usize,
    pub nodes: usize,
    pub edges: usize,
    pub communities: usize,
    pub annotations: usize,
    pub by_node_kind: BTreeMap<String, usize>,
    pub by_edge_kind: BTreeMap<String, usize>,
    pub by_provenance: BTreeMap<String, usize>,
    pub journal_mode: String,
}
