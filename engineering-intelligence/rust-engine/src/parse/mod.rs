//! Turns one source file into symbols, references and imports.
//!
//! Extraction is syntactic. Names are not resolved to types, so references are
//! name matches and must be reported as inferred, never as verified call edges.

mod ast;
mod scan;

use crate::util::name_of;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Level {
    #[serde(rename = "PARTIAL_AST")]
    PartialAst,
    #[serde(rename = "SYMBOL_SEARCH")]
    SymbolSearch,
    #[serde(rename = "FILE_ONLY")]
    FileOnly,
    #[serde(rename = "UNSUPPORTED")]
    Unsupported,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::PartialAst => "PARTIAL_AST",
            Level::SymbolSearch => "SYMBOL_SEARCH",
            Level::FileOnly => "FILE_ONLY",
            Level::Unsupported => "UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub kind: &'static str,
    /// Index into `Parsed::symbols`.
    pub parent: Option<usize>,
    pub start: usize,
    /// `None` when the extractor cannot see where the symbol ends.
    pub end: Option<usize>,
    pub is_test: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    pub name: String,
    pub kind: &'static str,
    pub line: usize,
    pub from: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Import {
    pub spec: String,
    pub kind: &'static str,
    pub line: usize,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub symbols: Vec<Symbol>,
    pub refs: Vec<Reference>,
    pub imports: Vec<Import>,
    /// The parser recovered from syntax errors, so results may have gaps.
    pub errors: bool,
}

/// (language, level, what that level does not cover)
pub const LANGUAGES: &[(&str, Level, &str)] = &[
    ("rust", Level::PartialAst, "macro-generated items; trait dispatch"),
    ("python", Level::PartialAst, "dynamic attributes; runtime imports"),
    ("javascript", Level::PartialAst, "computed members; path aliases"),
    ("typescript", Level::PartialAst, "type resolution; tsconfig path aliases"),
    ("go", Level::PartialAst, "interface dispatch; build tags"),
    ("java", Level::PartialAst, "same-package dependencies; overload resolution"),
    ("solidity", Level::PartialAst, "import remappings; inherited dispatch"),
    ("c", Level::SymbolSearch, "line patterns only"),
    ("cpp", Level::SymbolSearch, "line patterns only"),
    ("csharp", Level::SymbolSearch, "line patterns only"),
    ("php", Level::SymbolSearch, "line patterns only"),
    ("ruby", Level::SymbolSearch, "line patterns only"),
    ("kotlin", Level::SymbolSearch, "line patterns only"),
    ("swift", Level::SymbolSearch, "line patterns only"),
    ("sql", Level::SymbolSearch, "line patterns only"),
    ("shell", Level::SymbolSearch, "line patterns only"),
];

pub fn language(path: &str) -> &'static str {
    let name = name_of(path);
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext.to_ascii_lowercase().as_str() {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "go" => "go",
        "java" => "java",
        "sol" => "solidity",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "php" => "php",
        "rb" => "ruby",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "sql" => "sql",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" | "psm1" => "powershell",
        "vue" => "vue",
        "svelte" => "svelte",
        "scala" => "scala",
        "dart" => "dart",
        "ex" | "exs" => "elixir",
        "lua" => "lua",
        "r" => "r",
        "zig" => "zig",
        "html" | "htm" => "html",
        "css" | "scss" | "less" => "css",
        "ipynb" => "notebook",
        "md" | "mdx" | "rst" | "txt" => "text",
        "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "xml" | "properties" | "gradle" | "mod" => "config",
        _ if matches!(name, "Dockerfile" | "Makefile" | "Jenkinsfile" | "Procfile") => "config",
        _ => "other",
    }
}

pub fn level(lang: &str) -> Level {
    if let Some(l) = LANGUAGES.iter().find(|l| l.0 == lang) {
        return l.1;
    }
    match lang {
        "text" | "config" | "html" | "css" | "notebook" | "other" => Level::FileOnly,
        _ => Level::Unsupported,
    }
}

/// test | generated | config | doc | source | other
pub fn file_kind(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    let name = name_of(&lower);
    let stem = name.split('.').next().unwrap_or(name);
    let lang = language(path);
    let code = !matches!(lang, "text" | "config" | "html" | "css" | "notebook" | "other");
    let generated = name.contains(".min.")
        || name.contains(".generated.")
        || name.ends_with(".g.cs")
        || name.ends_with("_pb2.py")
        || name.ends_with(".pb.go")
        || name.ends_with(".d.ts.map")
        || name.ends_with(".lock")
        || name.ends_with(".map")
        || matches!(name, "package-lock.json" | "pnpm-lock.yaml" | "go.sum" | "npm-shrinkwrap.json");
    if generated {
        return "generated";
    }
    if code {
        let camel = name_of(path).split('.').next().unwrap_or("");
        let test = name.contains(".test.")
            || name.contains(".spec.")
            || name.ends_with(".t.sol")
            || stem.starts_with("test_")
            || stem.ends_with("_test")
            || stem == "conftest"
            || camel.ends_with("Test")
            || camel.ends_with("Tests")
            || lower
                .split('/')
                .rev()
                .skip(1)
                .any(|d| matches!(d, "test" | "tests" | "__tests__" | "spec" | "specs" | "e2e"));
        return if test { "test" } else { "source" };
    }
    match lang {
        "config" => "config",
        "text" => "doc",
        "html" | "css" | "notebook" => "source",
        _ => "other",
    }
}

pub fn parse(path: &str, src: &[u8]) -> Parsed {
    if file_kind(path) == "generated" {
        return Parsed::default();
    }
    let lang = language(path);
    match level(lang) {
        Level::PartialAst => ast::parse(path, lang, src),
        Level::SymbolSearch => scan::parse(lang, src),
        _ => Parsed::default(),
    }
}
