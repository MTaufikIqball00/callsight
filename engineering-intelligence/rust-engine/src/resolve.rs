//! Maps import specifiers to files in the repository. Anything not found is
//! reported as `external` or `unresolved`, never guessed.

use crate::util::{dir_of, join, name_of, normalize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

pub struct Context {
    files: HashSet<String>,
    /// Rust crate name (underscored) -> crate directory.
    crates: HashMap<String, String>,
    /// (directory, module path) from each go.mod, longest module path first.
    go_mods: Vec<(String, String)>,
    /// From tsconfig.json / jsconfig.json, deepest directory first.
    aliases: Vec<Aliases>,
    /// Directory -> non-test Go files.
    go_dirs: HashMap<String, Vec<String>>,
    /// `Name.java` -> files.
    java: HashMap<String, Vec<String>>,
}

struct Aliases {
    /// Directory the config applies to.
    dir: String,
    /// `baseUrl`, only when set: bare specifiers may then be local paths.
    base: Option<String>,
    /// (pattern, targets), targets relative to the repository root.
    paths: Vec<(String, Vec<String>)>,
}

/// tsconfig allows comments and trailing commas. `"@/*"` contains `/*`, so
/// strings have to be respected.
fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = it.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(it.next());
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '/' && it.peek() == Some(&'/') {
            while it.peek().is_some_and(|c| *c != '\n') {
                it.next();
            }
        } else if c == '/' && it.peek() == Some(&'*') {
            it.next();
            let mut last = ' ';
            for c in it.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
        } else {
            if c == '"' {
                in_string = true;
            } else if matches!(c, '}' | ']') {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
            }
            out.push(c);
        }
    }
    out
}

fn aliases(dir: &str, text: &str) -> Option<Aliases> {
    let v: serde_json::Value = serde_json::from_str(&strip_jsonc(text)).ok()?;
    let o = &v["compilerOptions"];
    let base = o["baseUrl"].as_str().and_then(|b| normalize(&join(dir, b)));
    let from = base.clone().unwrap_or_else(|| dir.to_string());
    let paths = o["paths"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, t)| {
            let t = t.as_array().into_iter().flatten().filter_map(|t| normalize(&join(&from, t.as_str()?))).collect();
            (k.clone(), t)
        })
        .collect::<Vec<_>>();
    (base.is_some() || !paths.is_empty()).then(|| Aliases { dir: dir.into(), base, paths })
}

pub struct Resolution {
    pub status: &'static str,
    pub targets: Vec<String>,
}

/// Files whose content changes how *other* files' imports resolve.
pub fn is_resolution_manifest(path: &str) -> bool {
    matches!(name_of(path), "Cargo.toml" | "go.mod" | "tsconfig.json" | "jsconfig.json")
}

fn package_name(toml: &str) -> Option<String> {
    let mut in_package = false;
    for l in toml.lines().map(str::trim) {
        if l.starts_with('[') {
            in_package = l == "[package]";
        } else if in_package
            && let Some(v) = l.strip_prefix("name").map(str::trim_start).and_then(|v| v.strip_prefix('='))
        {
            return Some(v.trim().trim_matches(['"', '\'']).replace('-', "_"));
        }
    }
    None
}

impl Context {
    pub fn new(root: &Path, files: HashSet<String>) -> Self {
        let mut c = Context {
            crates: HashMap::new(),
            go_mods: Vec::new(),
            aliases: Vec::new(),
            go_dirs: HashMap::new(),
            java: HashMap::new(),
            files: HashSet::new(),
        };
        for f in &files {
            let read = || std::fs::read_to_string(root.join(f)).unwrap_or_default();
            match name_of(f) {
                "Cargo.toml" => {
                    if let Some(n) = package_name(&read()) {
                        c.crates.insert(n, dir_of(f).into());
                    }
                }
                "go.mod" => {
                    let text = read();
                    if let Some(m) = text.lines().find_map(|l| l.trim().strip_prefix("module ")) {
                        c.go_mods.push((dir_of(f).into(), m.trim().trim_matches('"').into()));
                    }
                }
                "tsconfig.json" | "jsconfig.json" => c.aliases.extend(aliases(dir_of(f), &read())),
                n if n.ends_with(".go") && !n.ends_with("_test.go") => {
                    c.go_dirs.entry(dir_of(f).into()).or_default().push(f.clone());
                }
                n if n.ends_with(".java") => c.java.entry(n.into()).or_default().push(f.clone()),
                _ => {}
            }
        }
        c.go_mods.sort_by_key(|m| std::cmp::Reverse(m.1.len()));
        c.aliases.sort_by_key(|a| std::cmp::Reverse(a.dir.len()));
        c.files = files;
        c
    }

    fn first(&self, candidates: impl IntoIterator<Item = String>) -> Option<String> {
        candidates.into_iter().find(|p| self.files.contains(p))
    }

    pub fn resolve(&self, from: &str, lang: &str, kind: &str, spec: &str) -> Resolution {
        let targets: Vec<String> = match lang {
            "rust" => self.rust(from, kind, spec),
            "python" => self.python(from, spec),
            "javascript" | "typescript" => self.node(from, spec),
            "go" => self.go(spec),
            "java" => self.java(kind, spec),
            "solidity" => self.solidity(from, spec),
            _ => Vec::new(),
        };
        let targets: BTreeSet<String> = targets.into_iter().filter(|t| t != from).collect();
        let local = match lang {
            "rust" => kind == "mod" || spec.starts_with("crate::") || spec.starts_with("super::"),
            "javascript" | "typescript" => spec.starts_with(['.', '/', '~', '#']) || spec.starts_with("@/"),
            "python" | "solidity" => spec.starts_with('.'),
            "go" => self.go_mods.iter().any(|m| spec == m.1 || spec.starts_with(&format!("{}/", m.1))),
            _ => false,
        };
        let own = lang == "rust" && spec.starts_with("self::");
        Resolution {
            status: if !targets.is_empty() || own {
                "resolved"
            } else if local {
                "unresolved"
            } else {
                "external"
            },
            targets: targets.into_iter().collect(),
        }
    }

    // ---- Rust

    fn crate_of(&self, from: &str) -> String {
        let mut d = dir_of(from);
        loop {
            if self.files.contains(&join(d, "Cargo.toml")) {
                return d.to_string();
            }
            if d.is_empty() {
                return String::new();
            }
            d = dir_of(d);
        }
    }

    /// Longest prefix of `parts` that names a module file under `base`.
    fn rust_module(&self, base: &str, parts: &[&str]) -> Option<String> {
        (1..=parts.len()).rev().find_map(|n| {
            let p = join(base, &parts[..n].join("/"));
            self.first([format!("{p}.rs"), format!("{p}/mod.rs")])
        })
    }

    fn rust_root(&self, src: &str) -> Option<String> {
        self.first([join(src, "lib.rs"), join(src, "main.rs")])
    }

    fn rust(&self, from: &str, kind: &str, spec: &str) -> Vec<String> {
        let (dir, name) = (dir_of(from), name_of(from));
        let krate = self.crate_of(from);
        let src = join(&krate, "src");
        let is_root = matches!(name, "lib.rs" | "main.rs" | "mod.rs" | "build.rs")
            || ["tests", "examples", "benches", "src/bin"].iter().any(|d| dir == join(&krate, d));
        // Directory in which this file's child modules live.
        let own = if is_root { dir.to_string() } else { join(dir, name.trim_end_matches(".rs")) };
        if kind == "mod" {
            return self.rust_module(&own, &[spec]).into_iter().collect();
        }
        let parts: Vec<&str> = spec.split("::").filter(|p| *p != "*").collect();
        let found = match parts[0] {
            "crate" => self.rust_module(&src, &parts[1..]).or_else(|| self.rust_root(&src)),
            "self" => self.rust_module(&own, &parts[1..]),
            "super" => {
                let ups = parts.iter().take_while(|p| **p == "super").count();
                let mut base = own.as_str();
                for _ in 0..ups {
                    base = dir_of(base);
                }
                self.rust_module(base, &parts[ups..]).or_else(|| {
                    // The item lives in the parent module's own file.
                    self.first([format!("{base}.rs"), join(base, "mod.rs")])
                        .or_else(|| if base == src { self.rust_root(&src) } else { None })
                })
            }
            "std" | "core" | "alloc" => None,
            first => {
                let dep = self.crates.get(first).map(|d| join(d, "src"));
                match dep {
                    Some(s) => self.rust_module(&s, &parts[1..]).or_else(|| self.rust_root(&s)),
                    None => self.rust_module(&own, &parts),
                }
            }
        };
        found.into_iter().collect()
    }

    // ---- Python

    fn python_module(&self, base: &str, parts: &[&str]) -> Option<String> {
        if parts.is_empty() {
            return self.first([join(base, "__init__.py")]);
        }
        let p = join(base, &parts.join("/"));
        self.first([format!("{p}.py"), format!("{p}/__init__.py"), format!("{p}.pyi")])
    }

    fn python(&self, from: &str, spec: &str) -> Vec<String> {
        let dots = spec.len() - spec.trim_start_matches('.').len();
        let parts: Vec<&str> = spec[dots..].split('.').filter(|p| !p.is_empty()).collect();
        // `from a import b`: b is either a submodule or a name inside a.
        let try_base = |base: &str| {
            self.python_module(base, &parts).or_else(|| {
                (parts.len() > 1 || dots > 0)
                    .then(|| self.python_module(base, &parts[..parts.len().saturating_sub(1)]))
                    .flatten()
            })
        };
        if dots > 0 {
            let mut base = dir_of(from);
            for _ in 1..dots {
                base = dir_of(base);
            }
            return try_base(base).into_iter().collect();
        }
        // sys.path is unknown: try each ancestor directory and its `src`.
        let mut base = dir_of(from);
        loop {
            if let Some(t) = try_base(base).or_else(|| try_base(&join(base, "src"))) {
                return vec![t];
            }
            if base.is_empty() {
                return Vec::new();
            }
            base = dir_of(base);
        }
    }

    // ---- JavaScript / TypeScript

    fn node(&self, from: &str, spec: &str) -> Vec<String> {
        if spec.starts_with('.') {
            return normalize(&join(dir_of(from), spec)).and_then(|p| self.node_file(p)).into_iter().collect();
        }
        // Only the nearest config counts; `extends` is not followed.
        let applies = |a: &&Aliases| a.dir.is_empty() || from.starts_with(&format!("{}/", a.dir));
        let Some(a) = self.aliases.iter().find(applies) else { return Vec::new() };
        let mut best: Vec<(usize, String)> = Vec::new();
        for (pattern, targets) in &a.paths {
            let (pre, post) = pattern.split_once('*').unwrap_or((pattern, ""));
            let star = if pattern.contains('*') {
                spec.strip_prefix(pre).and_then(|s| s.strip_suffix(post))
            } else {
                (spec == pattern).then_some("")
            };
            if let Some(star) = star {
                best.extend(targets.iter().map(|t| (pre.len(), t.replacen('*', star, 1))));
            }
        }
        best.sort_by_key(|b| std::cmp::Reverse(b.0));
        best.extend(a.base.as_ref().map(|b| (0, join(b, spec))));
        best.into_iter().find_map(|(_, p)| self.node_file(normalize(&p)?)).into_iter().collect()
    }

    fn node_file(&self, p: String) -> Option<String> {
        const EXT: &[&str] = &["ts", "tsx", "d.ts", "js", "jsx", "mjs", "cjs", "mts", "cts", "json", "vue", "svelte"];
        let mut c = vec![p.clone()];
        // TypeScript ESM writes `./a.js` for `./a.ts`.
        if let Some(stem) = p.strip_suffix(".js").or_else(|| p.strip_suffix(".jsx")) {
            c.extend([format!("{stem}.ts"), format!("{stem}.tsx")]);
        }
        c.extend(EXT.iter().map(|e| format!("{p}.{e}")));
        c.extend(EXT.iter().map(|e| join(&p, &format!("index.{e}"))));
        self.first(c)
    }

    // ---- Go

    fn go(&self, spec: &str) -> Vec<String> {
        for (dir, module) in &self.go_mods {
            let rest = if spec == module {
                ""
            } else if let Some(r) = spec.strip_prefix(&format!("{module}/")) {
                r
            } else {
                continue;
            };
            let d = if rest.is_empty() { dir.clone() } else { join(dir, rest) };
            return self.go_dirs.get(&d).cloned().unwrap_or_default();
        }
        Vec::new()
    }

    // ---- Java

    fn java(&self, kind: &str, spec: &str) -> Vec<String> {
        let mut parts: Vec<&str> = spec.split('.').collect();
        if parts.last() == Some(&"*") {
            parts.pop();
            if kind != "static" {
                let suffix = parts.join("/");
                let hit = |d: &str| d == suffix || d.ends_with(&format!("/{suffix}"));
                return self.java.values().flatten().filter(|f| hit(dir_of(f))).cloned().collect();
            }
        }
        // Drop trailing members or nested classes until a file matches.
        while parts.len() > 1 {
            let path = format!("{}.java", parts.join("/"));
            let same = self.java.get(name_of(&path)).into_iter().flatten();
            let hits: Vec<String> =
                same.filter(|f| **f == path || f.ends_with(&format!("/{path}"))).cloned().collect();
            if !hits.is_empty() {
                return hits;
            }
            parts.pop();
        }
        Vec::new()
    }

    // ---- Solidity

    fn solidity(&self, from: &str, spec: &str) -> Vec<String> {
        let p = if spec.starts_with('.') { join(dir_of(from), spec) } else { spec.to_string() };
        normalize(&p).and_then(|p| self.first([p])).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(files: &[&str]) -> Context {
        Context::new(Path::new("/nonexistent"), files.iter().map(|s| s.to_string()).collect())
    }
    fn one(c: &Context, from: &str, lang: &str, kind: &str, spec: &str) -> String {
        let r = c.resolve(from, lang, kind, spec);
        if r.targets.is_empty() { r.status.into() } else { r.targets.join(",") }
    }

    #[test]
    fn rust() {
        let mut c = ctx(&["Cargo.toml", "src/main.rs", "src/a.rs", "src/a/b.rs", "src/c/mod.rs", "lib2/Cargo.toml", "lib2/src/lib.rs", "lib2/src/x.rs", "tests/t.rs", "tests/common/mod.rs"]);
        c.crates.insert("lib2".into(), "lib2".into());
        let r = |f: &str, k: &str, s: &str| one(&c, f, "rust", k, s);
        assert_eq!(r("src/main.rs", "mod", "a"), "src/a.rs");
        assert_eq!(r("src/a.rs", "mod", "b"), "src/a/b.rs");
        assert_eq!(r("src/main.rs", "use", "crate::a::b::Thing"), "src/a/b.rs");
        assert_eq!(r("src/a/b.rs", "use", "super::Item"), "src/a.rs");
        assert_eq!(r("src/a.rs", "use", "crate::Item"), "src/main.rs");
        assert_eq!(r("src/a.rs", "use", "super::c::*"), "src/c/mod.rs");
        assert_eq!(r("src/a.rs", "use", "lib2::x::Y"), "lib2/src/x.rs");
        assert_eq!(r("tests/t.rs", "mod", "common"), "tests/common/mod.rs");
        assert_eq!(r("src/a.rs", "use", "std::fs"), "external");
        assert_eq!(r("src/a.rs", "mod", "gone"), "unresolved");
        assert_eq!(package_name("[lib]\nname=\"no\"\n[package]\nname = \"my-crate\"\n").as_deref(), Some("my_crate"));
    }

    #[test]
    fn python() {
        let c = ctx(&["src/app/__init__.py", "src/app/m.py", "src/app/sub/__init__.py", "src/app/sub/n.py", "tests/test_m.py"]);
        let r = |f: &str, s: &str| one(&c, f, "python", "from", s);
        assert_eq!(r("src/app/sub/n.py", "..m.func"), "src/app/m.py");
        assert_eq!(r("src/app/m.py", ".sub"), "src/app/sub/__init__.py");
        assert_eq!(r("tests/test_m.py", "app.m.func"), "src/app/m.py");
        assert_eq!(r("src/app/m.py", "os"), "external");
        assert_eq!(r("src/app/m.py", ".gone.x"), "unresolved");
    }

    #[test]
    fn node_go_java_solidity() {
        let mut c = ctx(&["a/x.ts", "a/ui/index.tsx", "b.js", "svc/go.mod", "svc/db/db.go", "svc/db/db_test.go", "src/main/java/com/x/A.java", "contracts/T.sol", "contracts/v/V.sol"]);
        c.go_mods.push(("svc".into(), "ex.com/svc".into()));
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "./x.js"), "a/x.ts");
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "./ui"), "a/ui/index.tsx");
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "../b"), "b.js");
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "@/x"), "unresolved");
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "react"), "external");
        c.aliases = vec![
            aliases("a", "{ // nearest\n \"compilerOptions\": { \"paths\": { \"@/*\": [\"./*\"], \"#ui\": [\"ui\"], }, }, }").unwrap(),
            aliases("", "{\"compilerOptions\": {\"baseUrl\": \".\", /* c */ \"paths\": {\"@/*\": [\"gone/*\", \"*\"]}}}").unwrap(),
        ];
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "@/x"), "a/x.ts");
        assert_eq!(one(&c, "a/y.ts", "typescript", "import", "#ui"), "a/ui/index.tsx");
        assert_eq!(one(&c, "z.ts", "typescript", "import", "@/b"), "b.js");
        assert_eq!(one(&c, "z.ts", "typescript", "import", "a/x"), "a/x.ts");
        assert_eq!(one(&c, "z.ts", "typescript", "import", "react"), "external");
        assert_eq!(one(&c, "svc/m.go", "go", "import", "ex.com/svc/db"), "svc/db/db.go");
        assert_eq!(one(&c, "svc/m.go", "go", "import", "ex.com/svcother"), "external");
        assert_eq!(one(&c, "B.java", "java", "static", "com.x.A.run"), "src/main/java/com/x/A.java");
        assert_eq!(one(&c, "contracts/v/V.sol", "solidity", "import", "../T.sol"), "contracts/T.sol");
    }
}
