use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Keys of a YAML entry that this version doesn't know. They are written back for the version, or the
/// person, that added them.
pub type OtherKeys = BTreeMap<String, serde_yaml::Value>;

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
    pub const KNOWN: [Self; 22] = [
        Self::File,
        Self::Module,
        Self::Class,
        Self::Interface,
        Self::Struct,
        Self::Trait,
        Self::Enum,
        Self::Function,
        Self::Method,
        Self::Test,
        Self::Route,
        Self::Table,
        Self::Event,
        Self::Concept,
        Self::Feature,
        Self::Prototype,
        Self::DesignComponent,
        Self::UiSurface,
        Self::UiElement,
        Self::Ticket,
        Self::FeatureFlag,
        Self::Requirement,
    ];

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

/// The end of a link that can break when the other end changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dependent {
    Source,
    Target,
}

impl EdgeKind {
    /// `None` for links that are not dependencies.
    pub fn dependent(&self) -> Option<Dependent> {
        match self {
            // A route answers what its handler returns, and an event carries what was published
            Self::ExposesRoute | Self::PublishesEvent => Some(Dependent::Target),
            // The place of a symbol, a pattern in git history, and what people or agents noted about it
            Self::Contains | Self::CoChangesWith | Self::RationaleFor | Self::Related => None,
            _ => Some(Dependent::Source),
        }
    }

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
    /// `import`, `heritage`, `call`, `member` (`src_id` belongs to the type `target_name`), `private`, `default`
    /// (what a JavaScript module exports by default), `module` (what a `go.mod` calls its folder), or a fact
    /// about the symbol `src_id`: `static`, `property` (of an object that is no type), `returns`, `field`
    pub ref_kind: String,
    /// `import`: the file, module or function that it is written in. `field`: the type that has the field.
    pub src_id: String,
    pub target_name: String,
    /// `import`: the names it binds, separated by commas: `name`, `local=name`, `local=*` for the module as
    /// a whole or `*` for everything in it. `call`: the receiver, such as `cart.items`,
    /// `cart:shop::Cart` for a variable of a known type, or `Cart::`. `returns` and `field`: the path of the type.
    /// `private`: the folder whose files can use the symbol, or empty for its own file only.
    pub extra: String,
    pub line: i64,
    /// `heritage`: 0 for a base class, 1 for an interface, 2 for a PHP trait. `call`: 1 from a test, plus [`FileRefRecord::LOCAL`]. `field`: 1 if its type is stated.
    pub flags: i64,
}

impl FileRefRecord {
    /// Flag of a `call` whose first name is a parameter or variable
    pub const LOCAL: i64 = 2;
}

/// Why a call was left without a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedReason {
    /// The only fitting symbol can't be used outside its own file, module or package
    UnexportedTarget,
    /// The only fitting symbol is written in a language that the caller can't call by name
    CrossLanguage,
    /// The callee or its receiver comes from a library or the language itself, or nothing in the project has the name
    ExternalModule,
    /// A method that the language's own types have too, such as `.map()`
    BuiltinMethod,
    /// One symbol has the name, but so many libraries use it that this proves nothing
    CommonName,
    /// The name means something else there: a parameter or variable, a renamed import, or a plain call or
    /// variable's method where only a method or a plain function has the name
    OtherSymbol,
    /// Several symbols have the name and nothing tells them apart
    Ambiguous,
}

impl UnresolvedReason {
    /// The call is almost certainly not to a symbol of this project.
    pub fn is_library(self) -> bool {
        matches!(self, Self::ExternalModule | Self::BuiltinMethod)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnexportedTarget => "unexported_target",
            Self::CrossLanguage => "cross_language",
            Self::ExternalModule => "external_module",
            Self::BuiltinMethod => "builtin_method",
            Self::CommonName => "common_name",
            Self::OtherSymbol => "other_symbol",
            Self::Ambiguous => "ambiguous",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "unexported_target" => Self::UnexportedTarget,
            "cross_language" => Self::CrossLanguage,
            "external_module" => Self::ExternalModule,
            "builtin_method" => Self::BuiltinMethod,
            "common_name" => Self::CommonName,
            "other_symbol" => Self::OtherSymbol,
            _ => Self::Ambiguous,
        }
    }
}

/// A call that has no link. Together with the links these are all calls in the sources.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnresolvedCall {
    pub file_path: String,
    pub caller_id: String,
    pub target_name: String,
    /// What the callee is called where it is declared, if an import gives it another name
    pub declared_as: Option<String>,
    pub line: i64,
    pub reason: UnresolvedReason,
}

/// Everything that is derived from the text of one file alone.
#[derive(Debug, Clone)]
pub struct IndexedFile {
    pub file: FileRecord,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub refs: Vec<FileRefRecord>,
    /// Another text whenever the file changes on disk
    pub disk_stamp: String,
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

    /// `src/a.ts:3`, as answers name a place
    pub fn location(&self) -> String {
        format!("{}:{}", self.file_path, self.start_line)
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
    /// Only in the file, not in the database
    #[serde(flatten)]
    pub other: OtherKeys,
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

/// Where and why a source file could not be read. Stored on its node as `syntax_errors`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadLines {
    pub first_line: usize,
    pub lines: usize,
    #[serde(default)]
    pub cause: UnreadCause,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnreadCause {
    #[default]
    SyntaxErrors,
    /// Also when the file has syntax errors elsewhere
    TooDeep,
}

impl UnreadLines {
    /// For a file of `loc` lines.
    pub fn reason(&self, loc: i64) -> String {
        let cause = match self.cause {
            UnreadCause::SyntaxErrors => "have syntax errors",
            UnreadCause::TooDeep => "are nested too deep",
        };
        format!("{} of {loc} lines {cause}, first at line {}", self.lines, self.first_line)
    }
}

/// How many calls lead to a symbol, and why the others don't.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CallLinks {
    pub linked: usize,
    /// `unresolved_in_project` and `library_calls` together
    pub unresolved: usize,
    /// Calls to something of this project, or possibly so: these are the gaps in the graph
    pub unresolved_in_project: usize,
    /// Calls into a library or the language, which have nothing in the graph to lead to
    pub library_calls: usize,
    pub unresolved_by_reason: BTreeMap<String, usize>,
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
    #[serde(default)]
    pub call_links: CallLinks,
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
    /// Its strongest link at that depth: `TESTS` first, `CONTAINS` and `CO_CHANGES_WITH` last
    pub via_kind: String,
    pub from_id: String,
}

/// What a bounded walk reached, nearest first.
#[derive(Debug, Clone, Default)]
pub struct Traversal {
    pub nodes: Vec<TraversalNode>,
    /// More nodes lie beyond the maximum depth
    pub depth_limited: bool,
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
