use std::borrow::Cow;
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

/// Whether the extension has two meanings, so that [`Language::from_path_and_content`] is needed.
pub(crate) fn is_ambiguous(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("m") || ext.eq_ignore_ascii_case("h"))
}

impl Language {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        // Links are resolved by the languages of their files, so this is asked too often for a new string each time
        let is_lowercase = !ext.bytes().any(|b| b.is_ascii_uppercase());
        let ext = if is_lowercase { Cow::Borrowed(ext) } else { Cow::Owned(ext.to_ascii_lowercase()) };
        match ext.as_ref() {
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
        match Self::from_path(path)? {
            Self::Matlab if looks_like_objective_c(content) => None,
            Self::C if is_ambiguous(path) && looks_like_cpp_header(content) => Some(Self::Cpp),
            lang => Some(lang),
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

    /// Languages that can call each other by name are one family, named after one of them.
    pub fn family(self) -> Self {
        match self {
            Self::TypeScript | Self::Tsx | Self::JavaScript => Self::TypeScript,
            Self::Java | Self::Kotlin => Self::Java,
            Self::C | Self::Cpp => Self::C,
            Self::Rust | Self::Rattle => Self::Rust,
            other => other,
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

/// The family of the file's language, see [`Language::family`]
pub fn family_of(path: &str) -> Option<Language> {
    Language::from_path(Path::new(path)).map(Language::family)
}

pub fn is_test_file(rel_path: &str) -> bool {
    const FOLDERS: [&str; 3] = ["/tests/", "/spec/", "/__tests__/"];
    const ENDS: [&str; 18] = [
        "_test.go", "_test.rs", "_test.rt", "_test.py", "_test.rb", "_spec.rb", "test.java", "tests.java", "test.cs", "tests.cs",
        "test.swift", "tests.swift", "test.kt", "tests.kt", "test.php", "tests.php", "test.m", "tests.m",
    ];
    let path = rel_path.to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    path.starts_with("tests/")
        || path.starts_with("spec/")
        || FOLDERS.iter().any(|folder| path.contains(folder))
        || name.starts_with("test_")
        || name.contains(".test.")
        || name.contains(".spec.")
        || ENDS.iter().any(|end| name.ends_with(end))
}

/// Whether a function is a test by its attributes or its name: `test_total`, `testTotal`, and in a test file also
/// `should_add` and `it_adds`.
pub(crate) fn is_test_symbol_name(name: &str, in_test_file: bool, has_test_attr: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    let after_test = lower.strip_prefix("test").map(|_| name.as_bytes().get(4));
    has_test_attr
        || matches!(after_test, Some(Some(b'_' | b'A'..=b'Z')))
        || (in_test_file && (lower.starts_with("should_") || lower.starts_with("it_")))
}

fn looks_like_objective_c(content: &str) -> bool {
    const STARTS: [&str; 7] =
        ["#import ", "#import<", "@interface ", "@implementation ", "@protocol ", "@property", "@synthesize"];
    content.lines().take(80).map(str::trim_start).any(|line| {
        STARTS.iter().any(|start| line.starts_with(start)) || line == "@end" || line.contains("NS_ASSUME_NONNULL")
    })
}

fn looks_like_cpp_header(content: &str) -> bool {
    const STARTS: [&str; 9] = [
        "namespace ", "class ", "template<", "template <", "public:", "private:", "protected:", "virtual ", "using ",
    ];
    let is_comment = |line: &&str| ["//", "*", "/*"].iter().any(|start| line.starts_with(start));
    content.lines().take(120).map(str::trim_start).filter(|line| !is_comment(line)).any(|line| {
        STARTS.iter().any(|start| line.starts_with(start)) || line.contains("std::") || line.contains("extern \"C\"")
    })
}
