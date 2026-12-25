use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    TypeScript,
    Tsx,
    JavaScript,
    Java,
    Python,
    Go,
    Rust,
    R,
    Cpp,
    C,
    CSharp,
    Swift,
    Matlab,
    Ruby,
    Kotlin,
    Php,
    Rattle,
}

impl Language {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "ts" | "mts" | "cts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "js" | "jsx" | "mjs" | "cjs" => Some(Self::JavaScript),
            "java" => Some(Self::Java),
            "py" => Some(Self::Python),
            "go" => Some(Self::Go),
            "rs" => Some(Self::Rust),
            "r" => Some(Self::R),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(Self::Cpp),
            "c" | "h" => Some(Self::C),
            "cs" => Some(Self::CSharp),
            "swift" => Some(Self::Swift),
            "m" => Some(Self::Matlab),
            "rb" | "rake" => Some(Self::Ruby),
            "kt" | "kts" => Some(Self::Kotlin),
            "php" | "phtml" => Some(Self::Php),
            "rt" => Some(Self::Rattle),
            _ => None,
        }
    }

    pub fn canonical_name(self) -> &'static str {
        match self {
            Self::TypeScript | Self::Tsx => "typescript",
            Self::JavaScript => "javascript",
            Self::Java => "java",
            Self::Python => "python",
            Self::Go => "go",
            Self::Rust => "rust",
            Self::R => "r",
            Self::Cpp => "cpp",
            Self::C => "c",
            Self::CSharp => "csharp",
            Self::Swift => "swift",
            Self::Matlab => "matlab",
            Self::Ruby => "ruby",
            Self::Kotlin => "kotlin",
            Self::Php => "php",
            Self::Rattle => "rattle",
        }
    }

    pub fn ts_language(self) -> tree_sitter::Language {
        match self {
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::Java => tree_sitter_java::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Rust | Self::Rattle => tree_sitter_rust::LANGUAGE.into(),
            Self::R => tree_sitter_r::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Self::Swift => tree_sitter_swift::LANGUAGE.into(),
            Self::Matlab => tree_sitter_matlab::LANGUAGE.into(),
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Self::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
            Self::Php => tree_sitter_php::LANGUAGE_PHP.into(),
        }
    }
}

pub fn is_test_file(rel_path: &str) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    lower.contains("/tests/")
        || lower.starts_with("tests/")
        || lower.contains("/spec/")
        || lower.starts_with("spec/")
        || lower.contains("/__tests__/")
        || file_name.starts_with("test_")
        || file_name.contains(".test.")
        || file_name.contains(".spec.")
        || file_name.ends_with("_test.go")
        || file_name.ends_with("_test.rs")
        || file_name.ends_with("_test.rt")
        || file_name.ends_with("_test.py")
        || file_name.ends_with("_test.rb")
        || file_name.ends_with("_spec.rb")
        || file_name.ends_with("test.java")
        || file_name.ends_with("tests.java")
        || file_name.ends_with("test.cs")
        || file_name.ends_with("tests.cs")
        || file_name.ends_with("test.swift")
        || file_name.ends_with("tests.swift")
        || file_name.ends_with("test.kt")
        || file_name.ends_with("tests.kt")
        || file_name.ends_with("test.php")
        || file_name.ends_with("tests.php")
        || file_name.ends_with("test.m")
        || file_name.ends_with("tests.m")
}

pub fn is_test_symbol_name(name: &str, in_test_file: bool, has_test_attr: bool) -> bool {
    if has_test_attr {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("test_")
        || (lower.starts_with("test")
            && name.len() > 4
            && name.as_bytes()[4].is_ascii_uppercase())
    {
        return true;
    }
    in_test_file && (lower.starts_with("should_") || lower.starts_with("it_"))
}
