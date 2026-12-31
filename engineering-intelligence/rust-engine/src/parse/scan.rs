//! Line-pattern symbol search for languages without a bundled grammar. It finds
//! common declarations only and never reports where they end.

use super::{Parsed, Symbol};
use regex::Regex;
use std::sync::LazyLock;

type Rules = Vec<(&'static str, Regex)>;

fn rules(list: &[(&'static str, &str)]) -> Rules {
    list.iter()
        .map(|(k, p)| (*k, Regex::new(p).expect("valid regex")))
        .collect()
}

const MODS: &str = r"(?:(?:public|private|protected|internal|static|final|abstract|sealed|open|data|async|override|virtual|partial|readonly|suspend|inline|fileprivate|mutating)\s+)*";

static C: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("macro", r"^\s*#\s*define\s+(\w+)"),
        ("type", r"^\s*(?:typedef\s+)?(?:struct|union|enum(?:\s+class)?|class|namespace)\s+(\w+)[^;]*$"),
        ("function", r"^[A-Za-z_][\w\s\*&:<>,]*?[\s\*&](?:\w+::)*(~?\w+)\s*\([^;]*$"),
    ])
});
static CSHARP: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("type", &format!(r"^\s*{MODS}(?:class|interface|struct|enum|record)\s+(\w+)")),
        ("function", r"^\s*(?:(?:public|private|protected|internal|static|async|override|virtual)\s+)+[\w<>\[\],\.\?]+\s+(\w+)\s*\("),
    ])
});
static PHP: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("type", &format!(r"^\s*{MODS}(?:class|interface|trait|enum)\s+(\w+)")),
        ("function", &format!(r"^\s*{MODS}function\s+&?(\w+)")),
    ])
});
static RUBY: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("type", r"^\s*(?:class|module)\s+([A-Z][\w:]*)"),
        ("function", r"^\s*def\s+(?:self\.)?(\w+[?!=]?)"),
    ])
});
static KOTLIN: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("type", &format!(r"^\s*{MODS}(?:enum\s+)?(?:class|interface|object)\s+(\w+)")),
        ("function", &format!(r"^\s*{MODS}fun\s+(?:<[^>]+>\s*)?(?:\w+\.)?(\w+)")),
    ])
});
static SWIFT: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[
        ("type", &format!(r"^\s*{MODS}(?:class|struct|enum|protocol|actor|extension)\s+(\w+)")),
        ("function", &format!(r"^\s*{MODS}func\s+(\w+)")),
    ])
});
static SQL: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[(
        "sql-object",
        r#"(?i)^\s*create\s+(?:or\s+replace\s+)?(?:unique\s+|temp(?:orary)?\s+|materialized\s+)?(?:table|view|index|function|procedure|trigger|type)\s+(?:if\s+not\s+exists\s+)?["`\[]?([\w\.]+)"#,
    )])
});
static SHELL: LazyLock<Rules> = LazyLock::new(|| {
    rules(&[("function", r"^\s*(?:function\s+)?([\w-]+)\s*\(\)"), ("function", r"^\s*function\s+([\w-]+)")])
});

const NOT_NAMES: &[&str] = &["if", "for", "while", "switch", "return", "sizeof", "else", "catch", "new", "using", "lock"];

pub fn parse(lang: &str, src: &[u8]) -> Parsed {
    let rules: &Rules = match lang {
        "c" | "cpp" => &C,
        "csharp" => &CSHARP,
        "php" => &PHP,
        "ruby" => &RUBY,
        "kotlin" => &KOTLIN,
        "swift" => &SWIFT,
        "sql" => &SQL,
        "shell" => &SHELL,
        _ => return Parsed::default(),
    };
    let mut out = Parsed::default();
    for (i, line) in String::from_utf8_lossy(src).lines().enumerate() {
        if line.len() > 500 {
            continue;
        }
        for (kind, re) in rules {
            if let Some(c) = re.captures(line)
                && !NOT_NAMES.contains(&&c[1])
            {
                out.symbols.push(Symbol {
                    name: c[1].to_string(),
                    kind,
                    parent: None,
                    start: i + 1,
                    end: None,
                    is_test: false,
                });
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(lang: &str, src: &str) -> Vec<String> {
        parse(lang, src.as_bytes()).symbols.into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn finds_common_declarations() {
        assert_eq!(names("c", "#define MAX 3\nstatic int add(int a) {\n  return foo(a);\n}\nint x;"), ["MAX", "add"]);
        assert_eq!(names("csharp", "public class A {\n  public async Task<int> Run() {\n if (x) {"), ["A", "Run"]);
        assert_eq!(names("ruby", "module M\n class A\n  def ok?"), ["M", "A", "ok?"]);
        assert_eq!(names("sql", "CREATE TABLE IF NOT EXISTS users (\nselect 1"), ["users"]);
        assert_eq!(names("shell", "build() {\nfunction go {"), ["build", "go"]);
        assert_eq!(names("kotlin", "data class P(val a: Int)\nfun main() {}"), ["P", "main"]);
        assert_eq!(names("swift", "struct S {\n  func go() {}"), ["S", "go"]);
        assert_eq!(names("php", "final class A {\n public static function b() {"), ["A", "b"]);
    }
}
