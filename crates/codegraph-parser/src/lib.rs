pub mod design_extract;
pub mod extract;
pub mod git;
pub mod indexer;
pub mod lang;
pub mod resolve;
pub mod ui_extract;

pub use design_extract::{
    extract_design_layer, CustomDesignPattern, DesignExtractConfig, DesignExtractReport,
};
pub use extract::{file_node_id, parse_source_file, ParsedFile};
pub use git::{
    current_git_head, extract_ticket_keys, mine_git_signals, mine_git_signals_with_hunk_limit,
    mine_inline_ticket_tags, GitSignalsReport,
};
pub use indexer::{
    discover_source_files, discover_source_files_with_limit, index_repository,
    index_repository_with_options, sync_dirty_files, IndexOptions, IndexReport,
};
pub use lang::{is_test_file, Language};
pub use ui_extract::{extract_ui_layer, UiExtractReport};

pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "typescript",
    "javascript",
    "java",
    "python",
    "go",
    "rust",
    "r",
    "cpp",
    "c",
    "csharp",
];
