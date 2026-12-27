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

pub(crate) const DECIDING_CHARS: usize = 8192;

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

    /// Decides by content where an extension has two meanings:
    /// - `.m` with `@interface`, `#import` and the like is Objective-C, not MATLAB, and is skipped.
    /// - `.h` with `namespace`, `class`, `template` and the like is C++.
    ///
    /// Only the first [`DECIDING_CHARS`] count, so the start of a file gives the same answer as all of it.
    pub fn from_path_and_content(path: &Path, content: &str) -> Option<Self> {
        let content = match content.char_indices().nth(DECIDING_CHARS) {
            Some((end, _)) => &content[..end],
            None => content,
        };
        let base = Self::from_path(path)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match (base, ext.as_str()) {
            (Self::Matlab, "m") if looks_like_objective_c(content) => None,
            (Self::C, "h") if looks_like_cpp_header(content) => Some(Self::Cpp),
            _ => Some(base),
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

fn looks_like_objective_c(content: &str) -> bool {
    content.lines().take(80).any(|line| {
        let t = line.trim_start();
        t.starts_with("#import ")
            || t.starts_with("#import<")
            || t.starts_with("@interface ")
            || t.starts_with("@implementation ")
            || t.starts_with("@protocol ")
            || t.starts_with("@property")
            || t.starts_with("@synthesize")
            || t == "@end"
            || t.contains("NS_ASSUME_NONNULL")
    })
}

fn looks_like_cpp_header(content: &str) -> bool {
    content.lines().take(120).any(|line| {
        let t = line.trim_start();
        if t.starts_with("//") || t.starts_with('*') || t.starts_with("/*") {
            return false;
        }
        t.starts_with("namespace ")
            || t.starts_with("class ")
            || t.starts_with("template<")
            || t.starts_with("template <")
            || t.starts_with("public:")
            || t.starts_with("private:")
            || t.starts_with("protected:")
            || t.starts_with("virtual ")
            || t.starts_with("using ")
            || t.contains("std::")
            || t.contains("extern \"C\"")
    })
}
