//! Tree-sitter extraction for the bundled grammars.

use super::{Import, Parsed, Reference, Symbol, file_kind};
use crate::secrets;
use std::collections::{HashMap, HashSet};
use tree_sitter::{Language, Node, Parser};

/// Deeper trees are cut off rather than risking a stack overflow.
const MAX_DEPTH: usize = 1200;

fn grammar(path: &str, lang: &str) -> Option<Language> {
    Some(match lang {
        "rust" => tree_sitter_rust::LANGUAGE.into(),
        "python" => tree_sitter_python::LANGUAGE.into(),
        "javascript" => tree_sitter_javascript::LANGUAGE.into(),
        "typescript" if path.ends_with(".tsx") => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "go" => tree_sitter_go::LANGUAGE.into(),
        "java" => tree_sitter_java::LANGUAGE.into(),
        "solidity" => tree_sitter_solidity::LANGUAGE.into(),
        _ => return None,
    })
}

struct Walker<'a> {
    src: &'a [u8],
    lang: &'a str,
    test_file: bool,
    out: Parsed,
    /// Local import alias -> original name, so callers are found under it.
    aliases: HashMap<String, String>,
    seen_refs: HashSet<Reference>,
    seen_imports: HashSet<Import>,
}

pub fn parse(path: &str, lang: &str, src: &[u8]) -> Parsed {
    let failed = || Parsed { errors: true, ..Parsed::default() };
    let mut parser = Parser::new();
    let Some(g) = grammar(path, lang) else { return failed() };
    if parser.set_language(&g).is_err() {
        return failed();
    }
    let Some(tree) = parser.parse(src, None) else { return failed() };
    let mut w = Walker {
        src,
        lang,
        test_file: file_kind(path) == "test",
        out: Parsed::default(),
        aliases: HashMap::new(),
        seen_refs: HashSet::new(),
        seen_imports: HashSet::new(),
    };
    w.out.errors = tree.root_node().has_error();
    w.walk(tree.root_node(), None, None, 0);
    for r in &mut w.out.refs {
        if let Some(original) = w.aliases.get(&r.name) {
            r.name.clone_from(original);
        }
    }
    w.out
}

fn row(n: Node) -> usize {
    n.start_position().row + 1
}

fn unquote(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, '"' | '\'' | '`'))
}

impl<'a> Walker<'a> {
    fn text(&self, n: Node) -> String {
        String::from_utf8_lossy(&self.src[n.byte_range()]).into_owned()
    }

    fn field(&self, n: Node, name: &str) -> Option<String> {
        n.child_by_field_name(name).map(|c| self.text(c))
    }

    fn walk(&mut self, n: Node, up: Option<Node>, scope: Option<usize>, depth: usize) {
        if depth > MAX_DEPTH {
            self.out.errors = true;
            return;
        }
        let mut scope = scope;
        if n.is_named() {
            if let Some((name, kind)) = self.symbol(n, up, scope) {
                let is_test = self.is_test(n, &name, kind);
                self.out.symbols.push(Symbol {
                    name,
                    kind,
                    parent: scope,
                    start: row(n),
                    end: Some(n.end_position().row + 1),
                    is_test,
                });
                scope = Some(self.out.symbols.len() - 1);
            }
            self.reference(n, up, scope);
            self.import(n, scope);
        }
        let mut c = n.walk();
        let kids: Vec<Node> = n.children(&mut c).collect();
        for k in kids {
            self.walk(k, Some(n), scope, depth + 1);
        }
    }

    fn in_kind(&self, scope: Option<usize>, kinds: &[&str]) -> bool {
        scope.is_some_and(|i| kinds.contains(&self.out.symbols[i].kind))
    }

    fn symbol(&self, n: Node, up: Option<Node>, scope: Option<usize>) -> Option<(String, &'static str)> {
        let named = |kind| Some((self.field(n, "name")?, kind));
        let up_kind = up.map_or("", |u| u.kind());
        match (self.lang, n.kind()) {
            ("rust", "function_item" | "function_signature_item") => {
                named(if self.in_kind(scope, &["impl", "trait"]) { "method" } else { "function" })
            }
            ("rust", "struct_item" | "union_item") => named("struct"),
            ("rust", "enum_item") => named("enum"),
            ("rust", "trait_item") => named("trait"),
            ("rust", "type_item") => named("type"),
            ("rust", "const_item" | "static_item") => named("constant"),
            ("rust", "macro_definition") => named("macro"),
            ("rust", "mod_item") if n.child_by_field_name("body").is_some() => named("module"),
            ("rust", "impl_item") => {
                let t = n.child_by_field_name("type")?;
                let t = t.child_by_field_name("type").unwrap_or(t);
                Some((self.text(t), "impl"))
            }

            ("python", "function_definition") => {
                named(if self.in_kind(scope, &["class"]) { "method" } else { "function" })
            }
            ("python", "class_definition") => named("class"),
            ("python", "assignment") if scope.is_none() => {
                let l = n.child_by_field_name("left")?;
                (l.kind() == "identifier").then(|| (self.text(l), "constant"))
            }

            ("javascript" | "typescript", k) => match k {
                "function_declaration" | "generator_function_declaration" => named("function"),
                "class_declaration" | "abstract_class_declaration" => named("class"),
                "method_definition" | "abstract_method_signature" => named("method"),
                "interface_declaration" => named("interface"),
                "type_alias_declaration" => named("type"),
                "enum_declaration" => named("enum"),
                "variable_declarator" => {
                    let id = n.child_by_field_name("name")?;
                    if id.kind() != "identifier" {
                        return None;
                    }
                    let value = n.child_by_field_name("value").map_or("", |v| v.kind());
                    if matches!(value, "arrow_function" | "function_expression" | "generator_function") {
                        Some((self.text(id), "function"))
                    } else {
                        scope.is_none().then(|| (self.text(id), "constant"))
                    }
                }
                "public_field_definition" | "field_definition" => {
                    let v = n.child_by_field_name("value")?.kind();
                    let name = self.field(n, "name").or_else(|| self.field(n, "property"))?;
                    matches!(v, "arrow_function" | "function_expression").then_some((name, "method"))
                }
                "call_expression" if self.test_file => {
                    let f = self.field(n, "function")?;
                    if !matches!(f.as_str(), "it" | "test" | "describe") {
                        return None;
                    }
                    let first = n.child_by_field_name("arguments")?.named_child(0)?;
                    if first.kind() != "string" {
                        return None;
                    }
                    let title: String = unquote(&self.text(first)).chars().take(100).collect();
                    Some((title, if f == "describe" { "suite" } else { "test" }))
                }
                _ => None,
            },

            ("go", "function_declaration") => named("function"),
            ("go", "method_declaration") => named("method"),
            ("go", "type_spec" | "type_alias") => named(match n.child_by_field_name("type").map_or("", |t| t.kind()) {
                "struct_type" => "struct",
                "interface_type" => "interface",
                _ => "type",
            }),
            ("go", "const_spec" | "var_spec") if scope.is_none() => named("constant"),

            ("java", "class_declaration" | "record_declaration") => named("class"),
            ("java", "interface_declaration" | "annotation_type_declaration") => named("interface"),
            ("java", "enum_declaration") => named("enum"),
            ("java", "method_declaration" | "constructor_declaration") => named("method"),

            ("solidity", "contract_declaration") => named("contract"),
            ("solidity", "interface_declaration") => named("interface"),
            ("solidity", "library_declaration") => named("library"),
            ("solidity", "function_definition") => named("function"),
            ("solidity", "constructor_definition") => Some(("constructor".into(), "function")),
            ("solidity", "fallback_receive_definition") => {
                let t = self.text(n);
                Some((if t.starts_with("receive") { "receive" } else { "fallback" }.into(), "function"))
            }
            ("solidity", "modifier_definition") => named("modifier"),
            ("solidity", "event_definition") => named("event"),
            ("solidity", "error_declaration") => named("error"),
            ("solidity", "struct_declaration") => named("struct"),
            ("solidity", "enum_declaration") => named("enum"),
            ("solidity", "state_variable_declaration") if up_kind != "struct_body" => named("state"),
            ("solidity", "constant_variable_declaration") => named("constant"),
            _ => None,
        }
    }

    fn is_test(&self, n: Node, name: &str, kind: &str) -> bool {
        match self.lang {
            "rust" => {
                let mut p = n.prev_named_sibling();
                while let Some(a) = p {
                    match a.kind() {
                        "attribute_item" => {
                            let t = self.text(a);
                            let t = t.trim_start_matches("#[").trim_end_matches(']');
                            let path = t.split('(').next().unwrap_or("").trim();
                            if path == "test" || path.ends_with("::test") || path == "rstest" {
                                return true;
                            }
                        }
                        "line_comment" | "block_comment" => {}
                        _ => break,
                    }
                    p = a.prev_named_sibling();
                }
                false
            }
            "python" => self.test_file && kind != "class" && name.starts_with("test"),
            "go" => self.test_file && kind == "function" && name.starts_with("Test"),
            "java" => {
                kind == "method"
                    && n.named_child(0).is_some_and(|m| {
                        m.kind() == "modifiers"
                            && ["@Test", "@ParameterizedTest"].iter().any(|a| self.text(m).contains(a))
                    })
            }
            "solidity" => self.test_file && kind == "function" && (name.starts_with("test") || name.starts_with("invariant")),
            _ => kind == "test",
        }
    }

    fn add_ref(&mut self, name: String, kind: &'static str, at: Node, from: Option<usize>) {
        // A one-letter type is nearly always a type parameter.
        if name.is_empty() || name.len() > 200 || (kind == "type" && name.len() == 1) {
            return;
        }
        let r = Reference { name, kind, line: row(at), from };
        if self.seen_refs.insert(r.clone()) {
            self.out.refs.push(r);
        }
    }

    /// The last identifier of a callee expression.
    fn callee(&self, f: Node) -> Option<String> {
        let last = match f.kind() {
            "identifier" | "field_identifier" | "property_identifier" | "type_identifier" => f,
            "field_expression" | "selector_expression" => f.child_by_field_name("field")?,
            "scoped_identifier" | "scoped_type_identifier" => f.child_by_field_name("name")?,
            "generic_function" => return self.callee(f.child_by_field_name("function")?),
            "attribute" => f.child_by_field_name("attribute")?,
            "member_expression" => f.child_by_field_name("property")?,
            "generic_type" | "expression" => return self.callee(f.named_child(0)?),
            _ => return None,
        };
        Some(self.text(last))
    }

    fn reference(&mut self, n: Node, up: Option<Node>, scope: Option<usize>) {
        let call = match (self.lang, n.kind()) {
            (_, "call_expression") | ("python", "call") => n.child_by_field_name("function"),
            ("rust", "macro_invocation") => n.child_by_field_name("macro"),
            ("javascript" | "typescript", "new_expression") => n.child_by_field_name("constructor"),
            ("javascript" | "typescript", "jsx_opening_element" | "jsx_self_closing_element") => {
                // Lower-case tags are DOM elements.
                n.child_by_field_name("name")
                    .filter(|t| self.src[t.start_byte()].is_ascii_uppercase())
            }
            ("java", "method_invocation") => n.child_by_field_name("name"),
            ("java", "object_creation_expression") => n.child_by_field_name("type"),
            ("solidity", "modifier_invocation") => n.named_child(0),
            _ => None,
        };
        if let Some(name) = call.and_then(|f| self.callee(f)) {
            self.add_ref(name, "call", n, scope);
            return;
        }
        match (self.lang, n.kind()) {
            // Macro arguments are raw tokens: `name (` is a call in practice.
            ("rust", "identifier") if up.is_some_and(|u| u.kind() == "token_tree") => {
                let next = n.next_sibling();
                if next.is_some_and(|t| t.kind() == "token_tree" && self.src[t.start_byte()] == b'(') {
                    self.add_ref(self.text(n), "call", n, scope);
                }
            }
            (_, "type_identifier") => {
                let defines = up.and_then(|u| u.child_by_field_name("name")).is_some_and(|d| d == n);
                if !defines || up.is_some_and(|u| u.kind().starts_with("scoped")) {
                    self.add_ref(self.text(n), "type", n, scope);
                }
            }
            ("solidity", "user_defined_type") => {
                let t = self.text(n);
                self.add_ref(t.rsplit('.').next().unwrap_or(&t).to_string(), "type", n, scope);
            }
            ("python", "class_definition") => {
                if let Some(bases) = n.child_by_field_name("superclasses") {
                    let mut c = bases.walk();
                    let list: Vec<Node> = bases.named_children(&mut c).collect();
                    for b in list {
                        if let Some(name) = self.callee(b) {
                            self.add_ref(name, "type", b, scope);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn add_import(&mut self, spec: String, kind: &'static str, at: Node) {
        let spec = spec.split_whitespace().collect::<String>();
        if spec.is_empty() || spec.len() > 300 || secrets::text_has_secret(&spec) {
            return;
        }
        let i = Import { spec, kind, line: row(at) };
        if self.seen_imports.insert(i.clone()) {
            self.out.imports.push(i);
        }
    }

    fn alias(&mut self, n: Node, original: &str) {
        if let (Some(o), Some(a)) = (self.field(n, original), self.field(n, "alias")) {
            let o = o.rsplit([':', '.']).next().unwrap_or(&o).to_string();
            if o != a && o != "default" && a != "_" {
                self.aliases.insert(a, o);
            }
        }
    }

    fn import(&mut self, n: Node, scope: Option<usize>) {
        match (self.lang, n.kind()) {
            ("javascript" | "typescript", "import_specifier") => self.alias(n, "name"),
            ("rust", "use_as_clause") => self.alias(n, "path"),
            ("python", "aliased_import") => self.alias(n, "name"),
            ("rust", "mod_item") if n.child_by_field_name("body").is_none() => {
                if let Some(name) = self.field(n, "name") {
                    self.add_import(name, "mod", n);
                }
            }
            ("rust", "use_declaration") => {
                let public = n.named_child(0).is_some_and(|c| c.kind() == "visibility_modifier");
                let mut inline = 0;
                let mut s = scope;
                while let Some(i) = s {
                    inline += usize::from(self.out.symbols[i].kind == "module");
                    s = self.out.symbols[i].parent;
                }
                if let Some(arg) = n.child_by_field_name("argument") {
                    let mut specs = Vec::new();
                    self.use_paths(arg, "", &mut specs);
                    for mut spec in specs {
                        // Inside `mod tests { .. }`, `super` is still this file.
                        for _ in 0..inline {
                            if let Some(rest) = spec.strip_prefix("super::") {
                                spec = if rest.starts_with("super::") { rest.into() } else { format!("self::{rest}") };
                            }
                        }
                        self.add_import(spec, if public { "reexport" } else { "use" }, n);
                    }
                }
            }
            ("python", "import_statement") => {
                let mut c = n.walk();
                let names: Vec<Node> = n.children_by_field_name("name", &mut c).collect();
                for m in names {
                    let m = m.child_by_field_name("name").unwrap_or(m);
                    self.add_import(self.text(m), "import", n);
                }
            }
            ("python", "import_from_statement") => {
                let Some(module) = self.field(n, "module_name") else { return };
                let mut c = n.walk();
                let names: Vec<Node> = n.children_by_field_name("name", &mut c).collect();
                if names.is_empty() {
                    self.add_import(module.clone(), "import", n);
                }
                for m in names {
                    let name = self.text(m.child_by_field_name("name").unwrap_or(m));
                    let dot = if module.ends_with('.') { "" } else { "." };
                    self.add_import(format!("{module}{dot}{name}"), "from", n);
                }
            }
            ("javascript" | "typescript", "import_statement" | "export_statement") => {
                if let Some(s) = self.field(n, "source") {
                    let kind = if n.kind() == "export_statement" { "reexport" } else { "import" };
                    self.add_import(unquote(&s).into(), kind, n);
                }
            }
            ("javascript" | "typescript", "call_expression") => {
                let f = self.field(n, "function");
                if matches!(f.as_deref(), Some("require" | "import"))
                    && let Some(a) = n.child_by_field_name("arguments").and_then(|a| a.named_child(0))
                    && a.kind() == "string"
                {
                    self.add_import(unquote(&self.text(a)).into(), "import", n);
                }
            }
            ("go", "import_spec") => {
                if let Some(p) = self.field(n, "path") {
                    self.add_import(unquote(&p).into(), "import", n);
                }
            }
            ("java", "import_declaration") => {
                let t = self.text(n);
                let t = t.trim_start_matches("import").trim_end_matches(';').trim();
                let (kind, t) = t.strip_prefix("static ").map_or(("import", t), |r| ("static", r));
                self.add_import(t.into(), kind, n);
            }
            ("solidity", "import_directive") => {
                if let Some(s) = self.field(n, "source") {
                    self.add_import(unquote(&s).into(), "import", n);
                }
            }
            _ => {}
        }
    }

    /// Flatten `a::{b, c::d}` into `a::b`, `a::c::d`.
    fn use_paths(&self, n: Node, prefix: &str, out: &mut Vec<String>) {
        let join = |p: String| if prefix.is_empty() { p } else { format!("{prefix}::{p}") };
        match n.kind() {
            "use_list" => {
                let mut c = n.walk();
                for k in n.named_children(&mut c) {
                    self.use_paths(k, prefix, out);
                }
            }
            "scoped_use_list" => {
                let p = self.field(n, "path").map_or(prefix.to_string(), join);
                if let Some(l) = n.child_by_field_name("list") {
                    self.use_paths(l, &p, out);
                }
            }
            "use_as_clause" => {
                if let Some(p) = n.child_by_field_name("path") {
                    self.use_paths(p, prefix, out);
                }
            }
            "line_comment" | "block_comment" => {}
            _ => out.push(join(self.text(n))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;

    fn syms(path: &str, src: &str) -> Vec<String> {
        let p = parse(path, src.as_bytes());
        assert!(!p.errors, "fixture must parse cleanly");
        p.symbols.iter().map(|s| format!("{} {} {}-{}", s.kind, s.name, s.start, s.end.unwrap())).collect()
    }
    fn calls(path: &str, src: &str) -> Vec<String> {
        parse(path, src.as_bytes()).refs.into_iter().filter(|r| r.kind == "call").map(|r| r.name).collect()
    }
    fn types(path: &str, src: &str) -> Vec<String> {
        parse(path, src.as_bytes()).refs.into_iter().filter(|r| r.kind == "type").map(|r| r.name).collect()
    }
    fn imports(path: &str, src: &str) -> Vec<String> {
        parse(path, src.as_bytes()).imports.into_iter().map(|i| i.spec).collect()
    }

    #[test]
    fn rust() {
        let src = "mod db;\nuse crate::{a::B, c as d};\npub struct S;\nimpl S {\n    fn go(&self) -> Order { helper(); self.run(); m::f() }\n}\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn t() { assert_eq!(helper(), 1); }\n}\n";
        assert_eq!(syms("a.rs", src), ["struct S 3-3", "impl S 4-6", "method go 5-5", "module tests 8-12", "function t 11-11"]);
        assert_eq!(calls("a.rs", src), ["helper", "run", "f", "assert_eq", "helper"]);
        assert_eq!(types("a.rs", src), ["Order"]);
        assert_eq!(imports("a.rs", src), ["db", "crate::a::B", "crate::c", "self::*"]);
        let p = parse("a.rs", src.as_bytes());
        assert_eq!(p.symbols[2].parent, Some(1));
        assert_eq!(p.symbols.iter().filter(|s| s.is_test).map(|s| &s.name).collect::<Vec<_>>(), ["t"]);
    }

    #[test]
    fn python() {
        let src = "import os, a.b as c\nfrom . import x\nfrom .m import y as z\nfrom p import *\nMAX = 3\nclass A(Base):\n    def go(self):\n        self.run(); helper()\n";
        assert_eq!(syms("a.py", src), ["constant MAX 5-5", "class A 6-8", "method go 7-8"]);
        assert_eq!(calls("a.py", src), ["run", "helper"]);
        assert_eq!(types("a.py", src), ["Base"]);
        assert_eq!(imports("a.py", src), ["os", "a.b", ".x", ".m.y", "p"]);
    }

    #[test]
    fn typescript() {
        let src = "import { a } from './a';\nexport * from '../b';\nconst fs = require('fs');\ninterface I { x: Foo }\nexport const go = async () => { a(); new Bar(); };\nclass C { run() { this.go(); } }\nexport type T = I;\n";
        assert_eq!(syms("a.ts", src), ["constant fs 3-3", "interface I 4-4", "function go 5-5", "class C 6-6", "method run 6-6", "type T 7-7"]);
        assert_eq!(calls("a.ts", src), ["require", "a", "Bar", "go"]);
        assert_eq!(imports("a.ts", src), ["./a", "../b", "fs"]);
    }

    #[test]
    fn aliases_and_reexports() {
        assert_eq!(calls("a.js", "import { go as run, x } from './a';\nrun(); x();\n"), ["go", "x"]);
        assert_eq!(calls("a.py", "from m import go as run\nrun()\n"), ["go"]);
        assert_eq!(calls("a.rs", "use crate::m::go as run;\nfn f() { run(); }\n"), ["go"]);
        let kind = |p: &str, s: &str| parse(p, s.as_bytes()).imports[0].kind;
        assert_eq!(kind("a.ts", "export { go } from './a';"), "reexport");
        assert_eq!(kind("a.rs", "pub use a::go;"), "reexport");
        assert_eq!(kind("a.rs", "use a::go;"), "use");
    }

    #[test]
    fn jsx_and_test_titles() {
        let src = "export function App() { return <div><Card x={1} /></div>; }\n";
        assert_eq!(syms("a.tsx", src), ["function App 1-1"]);
        assert_eq!(calls("a.jsx", src), ["Card"]);
        let t = "describe('cart', () => {\n  it('adds', () => { add(1); });\n});\n";
        assert_eq!(syms("cart.test.js", t), ["suite cart 1-3", "test adds 2-2"]);
        assert!(syms("cart.js", t).is_empty());
    }

    #[test]
    fn go() {
        let src = "package a\nimport (\n\t\"fmt\"\n\tx \"ex.com/m/db\"\n)\nconst Max = 1\ntype S struct{ o Order }\nfunc (s *S) Go() { x.Open(); help() }\nfunc help() {}\n";
        assert_eq!(syms("a.go", src), ["constant Max 6-6", "struct S 7-7", "method Go 8-8", "function help 9-9"]);
        assert_eq!(calls("a.go", src), ["Open", "help"]);
        assert_eq!(imports("a.go", src), ["fmt", "ex.com/m/db"]);
    }

    #[test]
    fn java() {
        let src = "package p;\nimport a.b.C;\nimport static a.D.f;\npublic class A {\n  A() {}\n  @Test\n  void go() { new C().run(); f(); }\n}\n";
        assert_eq!(syms("A.java", src), ["class A 4-8", "method A 5-5", "method go 6-7"]);
        assert_eq!(calls("A.java", src), ["run", "C", "f"]);
        assert_eq!(imports("A.java", src), ["a.b.C", "a.D.f"]);
        assert!(parse("A.java", src.as_bytes()).symbols[2].is_test);
    }

    #[test]
    fn solidity() {
        let src = "pragma solidity ^0.8.0;\nimport \"./Token.sol\";\nimport {A} from \"../A.sol\";\ncontract Vault is Base {\n  uint256 public total;\n  event Paid(address a);\n  error Nope();\n  modifier only() { _; }\n  constructor() {}\n  function pay(Token t) external only { t.send(1); _do(); }\n  function _do() internal {}\n}\n";
        assert_eq!(syms("V.sol", src), ["contract Vault 4-12", "state total 5-5", "event Paid 6-6", "error Nope 7-7", "modifier only 8-8", "function constructor 9-9", "function pay 10-10", "function _do 11-11"]);
        assert_eq!(calls("V.sol", src), ["only", "send", "_do"]);
        assert_eq!(imports("V.sol", src), ["./Token.sol", "../A.sol"]);
    }

    #[test]
    fn survives_bad_input() {
        assert!(parse("a.rs", b"fn ( { ] struct").errors);
        parse("a.py", &[0xff, 0xfe, b'x', b'=', 0x80]);
        let deep = format!("x = {}1{}", "(".repeat(20_000), ")".repeat(20_000));
        std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
            assert!(parse("a.py", deep.as_bytes()).errors);
        }).unwrap().join().unwrap();
    }
}
