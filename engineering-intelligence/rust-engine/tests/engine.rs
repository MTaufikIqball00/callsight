//! End-to-end tests: each drives the real executable on a synthetic repository.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_engineering-intelligence");
static N: AtomicU32 = AtomicU32::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// Two unrelated modules, a test, documentation and ignored output.
    fn new(git: bool) -> Repo {
        let d = std::env::temp_dir().join(format!("ei-it-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&d).unwrap();
        let r = Repo(ei::util::canonical(&d).unwrap());
        r.write("package.json", r#"{"name":"shop","scripts":{"test":"node --test"},"dependencies":{"express":"4"}}"#);
        r.write("src/cart/total.ts", "import { rate } from './tax';\n\nexport function total(xs: number[]): number {\n  return xs.reduce((a, b) => a + b, 0) * rate();\n}\n");
        r.write("src/cart/tax.ts", "export function rate(): number {\n  return 1.1;\n}\n");
        r.write("src/mail/send.ts", "export function send(to: string) {\n  return to;\n}\n");
        r.write("tests/total.test.ts", "import { total } from '../src/cart/total';\nit('adds', () => { total([1]); });\n");
        r.write("README.md", "# Shop\n");
        r.write(".gitignore", "ignored/\n*.log\n");
        r.write("ignored/x.ts", "export const hidden = 1;\n");
        if git {
            r.git(&["init", "-q", "-b", "main"]);
            r.commit("one");
        }
        r
    }
    fn write(&self, p: &str, s: &str) {
        let f = self.0.join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, s).unwrap();
    }
    fn git(&self, args: &[&str]) {
        let o = Command::new("git").arg("-C").arg(&self.0)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    fn commit(&self, m: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", m]);
    }
    fn raw(&self, args: &[&str]) -> Output {
        Command::new(BIN).current_dir(&self.0).args(args).output().unwrap()
    }
    fn code(&self, args: &[&str]) -> i32 {
        self.raw(args).status.code().unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = Command::new(BIN).current_dir(&self.0).args(args).arg("--json").output().unwrap();
        serde_json::from_slice(&o.stdout).unwrap_or_else(|_| panic!("{args:?}: {}", String::from_utf8_lossy(&o.stdout)))
    }
    fn ok(&self, args: &[&str]) -> Value {
        let v = self.json(args);
        assert!(v.get("error").is_none(), "{args:?}: {v}");
        v
    }
    fn dump(&self) -> Vec<String> {
        ei::index::dump(&ei::store::open(&self.0).unwrap()).unwrap()
    }
    fn state(&self) -> String {
        self.ok(&["status"])["state"].as_str().unwrap().into()
    }
    /// The central guarantee: refreshing equals indexing from scratch.
    fn assert_equals_rebuild(&self) {
        let before = self.dump();
        self.ok(&["index", "--rebuild"]);
        let after = self.dump();
        let gone: Vec<_> = before.iter().filter(|l| !after.contains(l)).collect();
        let new: Vec<_> = after.iter().filter(|l| !before.contains(l)).collect();
        assert!(gone.is_empty() && new.is_empty(), "only incremental: {gone:#?}\nonly rebuild: {new:#?}");
    }
    fn paths(&self, args: &[&str]) -> Vec<String> {
        self.ok(args)["results"].as_array().unwrap().iter().map(|r| r["path"].as_str().unwrap_or("").to_string()).collect()
    }
}

fn list(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect()
}

#[test]
fn initial_index() {
    let r = Repo::new(true);
    assert_eq!(r.code(&["status"]), 3, "missing index has its own exit code");
    let run = r.ok(&["index"]);
    assert_eq!(run["mode"], "full");
    assert_eq!(r.state(), "FRESH");
    let d = r.dump();
    assert!(d.iter().any(|l| l.starts_with("S|src/cart/total.ts|function|total|3|5|0")), "{d:#?}");
    assert!(d.contains(&"E|src/cart/total.ts|./tax|src/cart/tax.ts".to_string()));
    assert!(d.contains(&"E|tests/total.test.ts|../src/cart/total|src/cart/total.ts".to_string()));
    assert!(d.contains(&"M|src/cart".to_string()));
    for f in ["INDEX.md", "MODULE_MAP.md", "TEST_MAP.md", "ARCHITECTURE.md", "DECISIONS.md", "manifest.json"] {
        assert!(r.0.join(ei::DIR).join(f).is_file(), "{f}");
    }
    let md = fs::read_to_string(r.0.join(ei::DIR).join("INDEX.md")).unwrap();
    assert!(md.contains("Express (`package.json`)") && md.contains("npm run test"), "{md}");
    assert!(!md.contains(r.0.to_str().unwrap()), "summaries must not contain absolute paths");
    assert_eq!(r.code(&["validate"]), 0);
}

#[test]
fn unchanged_tree_parses_nothing() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    for args in [&["refresh"][..], &["index"], &["refresh", "--quick"]] {
        let run = r.ok(args);
        assert_eq!((&run["mode"], &run["files_parsed"]), (&"incremental".into(), &0.into()), "{args:?}");
    }
}

#[test]
fn one_modified_file() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    r.write("src/cart/tax.ts", "// moved down\nexport function rate(): number {\n  return 1.2;\n}\nexport function vat() { return 2; }\n");
    assert_eq!(r.state(), "STALE", "uncommitted edits count");
    let q = r.ok(&["query", "symbol", "rate"]);
    assert_eq!(q["results"][0]["stale"], true, "queries flag files that changed");
    let run = r.ok(&["refresh"]);
    assert_eq!(run["files_parsed"], 1);
    assert_eq!(list(&run["changes"]["modified"]), ["src/cart/tax.ts"]);
    assert_eq!(list(&run["dependents"]), ["src/cart/total.ts"]);
    assert_eq!(list(&run["affected_modules"]), ["src/cart"]);
    assert_eq!(list(&run["declarations_changed"][0]["added"]), ["function vat"]);
    assert_eq!(r.ok(&["query", "symbol", "rate"])["results"][0]["lines"], "2-4");
    assert_eq!(r.state(), "FRESH");
    r.assert_equals_rebuild();
}

#[test]
fn content_hash_beats_timestamp() {
    let r = Repo::new(false);
    r.ok(&["index"]);
    let p = r.0.join("src/cart/tax.ts");
    let t = fs::metadata(&p).unwrap().modified().unwrap();
    let s = fs::read_to_string(&p).unwrap().replace("1.1", "9.9");
    fs::write(&p, s).unwrap();
    fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
    assert_eq!(r.ok(&["status", "--quick"])["state"], "FRESH", "quick mode is documented as weaker");
    assert_eq!(r.state(), "STALE");
}

#[test]
fn created_file_resolves_existing_imports() {
    let r = Repo::new(true);
    r.write("src/cart/tax.ts", "import { x } from './rules';\nexport function rate() { return x; }\n");
    r.ok(&["index"]);
    assert_eq!(r.ok(&["query", "deps", "src/cart/tax.ts"])["results"][0]["status"], "unresolved");
    r.write("src/cart/rules.ts", "export const x = 1;\n");
    let run = r.ok(&["refresh"]);
    assert_eq!((&run["files_parsed"], list(&run["changes"]["added"])), (&1.into(), vec!["src/cart/rules.ts"]));
    assert_eq!(r.ok(&["query", "deps", "src/cart/tax.ts"])["results"][0]["target"], "src/cart/rules.ts");
    r.assert_equals_rebuild();
}

#[test]
fn deleted_file() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    fs::remove_file(r.0.join("src/cart/tax.ts")).unwrap();
    let run = r.ok(&["refresh"]);
    assert_eq!(list(&run["changes"]["deleted"]), ["src/cart/tax.ts"]);
    assert_eq!(list(&run["dependents"]), ["src/cart/total.ts"]);
    assert_eq!(run["files_parsed"], 0);
    assert_eq!(r.ok(&["query", "symbol", "rate"])["total"], 0);
    r.assert_equals_rebuild();
}

#[test]
fn renamed_file_is_not_reparsed() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    r.ok(&["fact", "add", "Mail is sent synchronously", "--state", "VERIFIED", "--path", "src/mail/send.ts", "--lines", "1-3"]);
    fs::create_dir_all(r.0.join("src/post")).unwrap();
    fs::rename(r.0.join("src/mail/send.ts"), r.0.join("src/post/deliver.ts")).unwrap();
    let run = r.ok(&["refresh"]);
    assert_eq!(run["changes"]["renamed"][0], serde_json::json!(["src/mail/send.ts", "src/post/deliver.ts"]));
    assert_eq!(run["files_parsed"], 0);
    let f = &r.ok(&["query", "facts"])["results"][0];
    assert_eq!((&f["state"], &f["path"]), (&"VERIFIED".into(), &"src/post/deliver.ts".into()));
    r.assert_equals_rebuild();
}

#[test]
fn dependency_change() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    r.write("src/mail/send.ts", "import { total } from '../cart/total';\nexport function send() { return total([]); }\n");
    r.ok(&["refresh"]);
    assert_eq!(r.paths(&["map", "--impact", "src/cart/tax.ts"]), ["src/cart/total.ts", "src/mail/send.ts", "tests/total.test.ts"]);
    let md = fs::read_to_string(r.0.join(ei::DIR).join("MODULE_MAP.md")).unwrap();
    assert!(md.contains("## src/mail\n\n- Most referenced symbols: `send`\n- Depends on: `src/cart`"), "{md}");
    r.assert_equals_rebuild();
}

#[test]
fn manifest_change_moves_modules_and_crates() {
    let r = Repo::new(false);
    r.write("Cargo.toml", "[workspace]\n");
    r.write("a/src/lib.rs", "pub fn go() {}\n");
    r.write("b/src/lib.rs", "use alpha::go;\npub fn run() { go() }\n");
    r.ok(&["index"]);
    assert!(!r.dump().iter().any(|l| l.starts_with("E|b/")));
    r.write("a/Cargo.toml", "[package]\nname = \"alpha\"\n");
    r.ok(&["refresh"]);
    assert!(r.dump().contains(&"E|b/src/lib.rs|alpha::go|a/src/lib.rs".to_string()));
    r.assert_equals_rebuild();
    r.write("a/Cargo.toml", "[package]\nname = \"beta\"\n");
    assert_eq!(r.ok(&["refresh"])["files_parsed"], 1);
    assert!(!r.dump().iter().any(|l| l.starts_with("E|b/")));
    r.assert_equals_rebuild();
}

#[test]
fn tsconfig_change_relinks_unchanged_files() {
    let r = Repo::new(false);
    r.write("src/page.ts", "import { rate } from '@/cart/tax';\nexport function page() { return rate(); }\n");
    r.ok(&["index"]);
    let status = || r.ok(&["query", "deps", "src/page.ts"])["results"][0]["status"].clone();
    assert_eq!(status(), "unresolved");
    r.write("tsconfig.json", r#"{"compilerOptions": {"paths": {"@/*": ["./src/*"]}}}"#);
    assert_eq!(r.ok(&["refresh"])["files_parsed"], 1);
    assert_eq!(status(), "resolved");
    r.assert_equals_rebuild();
    r.write("tsconfig.json", "{}");
    r.ok(&["refresh"]);
    assert_eq!(status(), "unresolved");
    r.assert_equals_rebuild();
}

#[test]
fn branch_switch() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    r.git(&["checkout", "-q", "-b", "feature"]);
    assert_eq!(r.state(), "FRESH", "a new branch with the same content needs no work");
    let shared = Command::new("git").arg("-C").arg(&r.0).args(["ls-files", "-co", "--exclude-standard", ei::DIR]).output().unwrap();
    let shared = String::from_utf8(shared.stdout).unwrap();
    assert_eq!(shared.lines().map(ei::util::name_of).collect::<Vec<_>>(), [".gitignore", "DECISIONS.md", "exclude"], "generated files stay out of Git");
    r.write("src/cart/tax.ts", "export function rate() { return 3; }\n");
    fs::remove_file(r.0.join("src/mail/send.ts")).unwrap();
    r.commit("two");
    let run = r.ok(&["refresh"]);
    assert_eq!(run["files_parsed"], 1);
    r.git(&["checkout", "-q", "main"]);
    assert_eq!(r.state(), "STALE");
    let run = r.ok(&["refresh"]);
    assert_eq!((list(&run["changes"]["modified"]), list(&run["changes"]["added"])), (vec!["src/cart/tax.ts"], vec!["src/mail/send.ts"]));
    r.assert_equals_rebuild();
}

#[test]
fn many_random_edits_equal_rebuild() {
    let r = Repo::new(false);
    r.ok(&["index"]);
    let mut seed = 7u32;
    let mut rnd = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    for _ in 0..12 {
        for _ in 0..3 {
            let p = format!("src/m{}/f{}.ts", rnd(3), rnd(4));
            if rnd(4) == 0 {
                let _ = fs::remove_file(r.0.join(&p));
            } else {
                let to = format!("../m{}/f{}", rnd(3), rnd(4));
                r.write(&p, &format!("import {{ a }} from '{to}';\nexport function a{}() {{ a(); }}\n", rnd(5)));
            }
        }
        r.ok(&["refresh"]);
    }
    r.assert_equals_rebuild();
}

#[test]
fn facts_follow_or_go_stale() {
    let r = Repo::new(false);
    r.ok(&["index"]);
    let add = |t: &str, p: &str, l: &str| r.ok(&["fact", "add", t, "--state", "VERIFIED", "--path", p, "--lines", l]);
    add("Tax rate is a constant", "src/cart/tax.ts", "2-2");
    add("Total multiplies by the tax rate", "src/cart/total.ts", "4-4");
    let facts = || r.ok(&["query", "facts"])["results"].clone();

    r.write("src/cart/tax.ts", "// note\nexport function rate(): number {\n  return 1.1;\n}\n");
    assert_eq!(r.ok(&["refresh"])["facts_staled"], 0);
    assert_eq!((&facts()[0]["state"], &facts()[0]["lines"]), (&"VERIFIED".into(), &serde_json::json!([3, 3])));

    r.write("src/cart/tax.ts", "export function rate(): number {\n  return load();\n}\n");
    assert_eq!(r.ok(&["refresh"])["facts_staled"], 1);
    let f = facts();
    assert_eq!((&f[0]["state"], &f[1]["state"]), (&"VERIFIED".into(), &"STALE".into()), "only the affected fact");
    assert!(fs::read_to_string(r.0.join(ei::DIR).join("ARCHITECTURE.md")).unwrap().contains("STALE #1"));

    r.ok(&["fact", "verify", "1", "--lines", "2-2"]);
    assert_eq!(facts()[0]["state"], "VERIFIED");
    fs::remove_file(r.0.join("src/cart/tax.ts")).unwrap();
    assert_eq!(r.ok(&["refresh"])["facts_staled"], 1);
}

#[test]
fn facts_are_checked() {
    let r = Repo::new(false);
    r.write(".env", "TOKEN=abc\n");
    r.ok(&["index"]);
    let bad = |a: &[&str]| assert_ne!(r.code(a), 0, "{a:?}");
    bad(&["fact", "add", "no evidence", "--state", "VERIFIED"]);
    bad(&["fact", "add", "outside", "--state", "VERIFIED", "--path", "../x"]);
    bad(&["fact", "add", "secret file", "--state", "VERIFIED", "--path", ".env"]);
    bad(&["fact", "add", "bad range", "--state", "VERIFIED", "--path", "README.md", "--lines", "5-9"]);
    bad(&["fact", "add", "password = hunter2hunter2", "--state", "INFERRED"]);
    bad(&["fact", "add", "odd state", "--state", "CERTAIN"]);
    assert_eq!(r.ok(&["query", "facts"])["total"], 0);
}

#[test]
fn interrupted_run_keeps_previous_index() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    let before = r.dump();
    r.write("src/mail/send.ts", "export function other() {}\n");
    let o = Command::new(BIN).current_dir(&r.0).arg("refresh").env("EI_TEST_CRASH_BEFORE_COMMIT", "1").output().unwrap();
    assert_eq!(o.status.code(), Some(99));
    assert_eq!(r.dump(), before, "the transaction must roll back");
    let s = r.ok(&["status"]);
    assert_eq!(s["state"], "STALE");
    assert!(s["notes"][0].as_str().unwrap().contains("did not finish"));
    r.ok(&["refresh"]);
    assert_eq!(r.state(), "FRESH");
    assert_eq!(r.ok(&["stats"])["runs"]["incremental interrupted"], 1);
    r.assert_equals_rebuild();
}

#[test]
fn interrupted_first_run() {
    let r = Repo::new(false);
    Command::new(BIN).current_dir(&r.0).arg("index").env("EI_TEST_CRASH_BEFORE_COMMIT", "1").output().unwrap();
    assert_eq!(r.ok(&["status"])["state"], "EMPTY");
    assert_eq!(r.code(&["query", "symbol", "total"]), 3, "an empty index must not answer `no matches`");
    r.ok(&["index"]);
    assert_eq!(r.state(), "FRESH");
}

#[test]
fn corrupt_database() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    let db = r.0.join(ei::DIR).join("index.db");
    fs::write(&db, "this is not a database, but it was important to someone").unwrap();
    for c in ["status", "refresh", "index", "validate"] {
        assert_eq!(r.code(&[c]), 4, "{c} must not replace a damaged index on its own");
    }
    assert_eq!(r.code(&["doctor"]), 1);
    let run = r.ok(&["index", "--rebuild"]);
    assert!(run["note"].as_str().unwrap().contains("kept as"), "{run}");
    assert_eq!(r.state(), "FRESH");
    let kept = fs::read_dir(r.0.join(ei::DIR)).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("index.db.corrupt-")).count();
    assert_eq!(kept, 1);
}

#[test]
fn schema_migration_carries_facts() {
    let r = Repo::new(true);
    r.ok(&["index"]);
    r.ok(&["fact", "add", "Shop has a cart", "--state", "INFERRED", "--path", "src/cart/total.ts"]);
    let set = |v: &str| {
        let c = rusqlite::Connection::open(r.0.join(ei::DIR).join("index.db")).unwrap();
        c.execute("UPDATE metadata SET value=? WHERE key='schema_version'", [v]).unwrap();
    };
    set("0");
    assert_eq!(r.code(&["status"]), 4);
    let run = r.ok(&["index"]);
    assert!(run["note"].as_str().unwrap().contains("1 facts carried over"), "{run}");
    assert_eq!(r.ok(&["query", "facts"])["results"][0]["state"], "INFERRED");
    set("999");
    assert_eq!(r.code(&["index", "--rebuild"]), 4, "a newer index is never replaced");
}

#[test]
fn engine_upgrade_reparses() {
    let r = Repo::new(false);
    r.ok(&["index"]);
    let c = rusqlite::Connection::open(r.0.join(ei::DIR).join("index.db")).unwrap();
    c.execute("UPDATE metadata SET value='0.0.1' WHERE key='indexer_version'", []).unwrap();
    drop(c);
    assert_eq!(r.state(), "STALE");
    assert_eq!(r.ok(&["refresh"])["mode"], "full");
    assert_eq!(r.state(), "FRESH");
}

#[test]
fn exclusions() {
    for git in [true, false] {
        let r = Repo::new(git);
        r.write("node_modules/x/i.js", "function dep() {}\n");
        r.write("legacy/old.ts", "export function old() {}\n");
        r.write("logo.png", "x");
        r.write("blob.txt", "a\0b");
        r.ok(&["init"]);
        r.write(".engineering-intelligence/exclude", "legacy/\n");
        r.ok(&["index"]);
        let d = r.dump().join("\n");
        for p in ["F|ignored/", "F|node_modules", "F|legacy", "F|logo.png", "F|blob.txt", "F|.engineering", "F|.git/"] {
            assert!(!d.contains(p), "{p} (git: {git})");
        }
        for x in ["X|node_modules|dependency-or-tool-dir", "X|legacy|user-excluded", "X|logo.png|binary", "X|blob.txt|binary"] {
            assert!(d.contains(x), "{x}\n{d}");
        }
    }
}

#[test]
fn secrets_never_reach_the_index() {
    let r = Repo::new(true);
    let marker = "S3CRETMARKERVALUE";
    r.write(".env", &format!("API_KEY={marker}\n"));
    r.write("config/credentials.json", &format!("{{\"k\":\"{marker}\"}}"));
    r.write("keys/server.pem", marker);
    let pem = format!("-----BEGIN {} KEY-----\n{marker}{}\n-----END-----\n", "PRIVATE", "A".repeat(40));
    r.write("notes.txt", &pem);
    // Values inside ordinary code are read by the parser but never stored.
    r.write("src/conf.ts", &format!("export const apiKey = '{marker}';\n"));
    r.ok(&["index"]);
    let d = r.dump();
    for p in [".env", "config/credentials.json", "keys/server.pem", "notes.txt"] {
        assert!(d.contains(&format!("X|{p}|secret")), "{p}");
    }
    assert!(d.iter().any(|l| l.contains("|apiKey|")));
    for e in fs::read_dir(r.0.join(ei::DIR)).unwrap() {
        let b = fs::read(e.unwrap().path()).unwrap();
        assert!(!b.windows(marker.len()).any(|w| w == marker.as_bytes()));
    }
}

/// Directory link that needs no privileges: a junction on Windows.
fn link_dir(from: &Path, to: &Path) -> bool {
    #[cfg(windows)]
    return Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(from).arg(to).stdout(Stdio::null()).status().unwrap().success();
    #[cfg(unix)]
    return std::os::unix::fs::symlink(to, from).is_ok();
}

#[test]
fn links_do_not_escape_the_root() {
    let outside = Repo::new(false);
    outside.write("src/outside.ts", "export function outsideOnly() {}\n");
    let r = Repo::new(false);
    assert!(link_dir(&r.0.join("linked"), &outside.0));
    r.ok(&["index"]);
    let d = r.dump().join("\n");
    assert!(!d.contains("outsideOnly") && d.contains("X|linked|symlink"), "{d}");
    assert_eq!(r.code(&["query", "outline", "../outside.ts"]), 1);
    assert_ne!(r.code(&["fact", "add", "x y", "--state", "VERIFIED", "--path", "linked/src/outside.ts"]), 0);

    let s = Repo::new(false);
    assert!(link_dir(&s.0.join(ei::DIR), &outside.0));
    assert_eq!(s.code(&["index"]), 1, "must not write through a linked index directory");
    // Remove the links themselves before the fixtures are cleaned up.
    let _ = fs::remove_dir(r.0.join("linked")).or_else(|_| fs::remove_file(r.0.join("linked")));
    let _ = fs::remove_dir(s.0.join(ei::DIR)).or_else(|_| fs::remove_file(s.0.join(ei::DIR)));
    assert!(outside.0.join("src/outside.ts").exists());
}

#[test]
fn language_support_is_reported_honestly() {
    let r = Repo::new(false);
    r.write("a.dart", "void main() {}\n");
    r.write("b.rb", "def go\nend\n");
    r.write("bad.ts", "export function ( {{{\n");
    let run = r.ok(&["index"]);
    assert_eq!(list(&run["parse_errors"]), ["bad.ts"]);
    let level = |f: &str| r.ok(&["query", "file", f])["results"][0]["level"].as_str().unwrap().to_string();
    assert_eq!([level("a.dart"), level("b.rb"), level("tax.ts"), level("README.md")], ["UNSUPPORTED", "SYMBOL_SEARCH", "PARTIAL_AST", "FILE_ONLY"]);
}

#[test]
fn queries() {
    let r = Repo::new(true);
    r.write("src/other/rate.ts", "export function f() { rate(); }\n");
    r.ok(&["index"]);
    let c = r.ok(&["query", "callers", "rate"]);
    let link = |i: usize| (c["results"][i]["path"].as_str().unwrap().to_string(), c["results"][i]["link"].as_str().unwrap().to_string());
    assert_eq!(link(0), ("src/cart/total.ts".into(), "imported".into()));
    assert_eq!(link(1), ("src/other/rate.ts".into(), "name-only".into()));
    assert_eq!(r.paths(&["query", "tests", "tax.ts"]), ["tests/total.test.ts"]);
    assert_eq!(r.paths(&["query", "callees", "total"])[0], "src/cart/tax.ts");
    assert_eq!(r.ok(&["query", "symbol", "tot"])["results"][0]["name"], "total");
    let one = r.ok(&["query", "file", "src", "--limit", "1"]);
    assert!(one["results"].as_array().unwrap().len() == 1 && one["total"].as_i64().unwrap() > 1);
    r.write("trace.log", "Error: x\n    at total (/build/ci/src/cart/total.ts:4:10)\n    at node:internal/main.js:1:1\n");
    let t = r.ok(&["query", "trace", "trace.log"]);
    assert_eq!((&t["results"][0]["path"], &t["results"][0]["symbol"]), (&"src/cart/total.ts".into(), &"function total".into()));
    let o = String::from_utf8(r.raw(&["query", "trace", "trace.log", "--tail", "1"]).stdout).unwrap();
    assert!(o.starts_with("    at node:internal/main.js:1:1\n--- locations ---\nsrc/cart/total.ts:4"), "{o}");
    let bare = Repo::new(false);
    bare.write("trace.log", "it broke\n");
    let o = bare.raw(&["query", "trace", "trace.log", "--tail", "5"]);
    assert!(String::from_utf8(o.stdout).unwrap().starts_with("it broke\n") && o.status.code() == Some(3), "output survives without an index");
    assert_eq!(r.paths(&["query", "cart total"])[0], "src/cart/total.ts");
    assert_eq!(r.paths(&["query", "find", "cart", "rate"])[0], "src/cart/tax.ts");
    assert_eq!(r.code(&["query"]), 2);
    assert_eq!(r.code(&["index", "--bogus"]), 2);
}

#[test]
fn callers_of_one_declaration() {
    let r = Repo::new(false);
    r.write("src/core/text.js", "export function norm(v) { return v; }\nexport function own(v) { return norm(v); }\n");
    r.write("src/core/index.js", "export { norm } from './text.js';\n");
    r.write("src/old/text.js", "export function norm(v) { return v; }\n");
    r.write("src/a.js", "import { norm } from './core/text.js';\nfunction direct() { norm(1); }\n");
    r.write("src/b.js", "import { norm as clean } from './core/index.js';\nfunction aliased() { clean(1); }\n");
    r.write("src/c.js", "import * as t from './core/text.js';\nfunction spaced() { t.norm(1); }\n");
    r.write("src/d.js", "import { norm } from './old/text.js';\nfunction other() { norm(1); }\n");
    r.write("src/e.js", "import { own } from './core/text.js';\nfunction norm() {}\nfunction local() { norm(1); own(); }\n");
    r.ok(&["index"]);
    let v = r.ok(&["query", "callers", "norm", "--in", "src/core/text.js"]);
    let mut who: Vec<&str> = v["results"].as_array().unwrap().iter().map(|x| x["in"].as_str().unwrap()).collect();
    who.sort();
    assert_eq!(who, ["aliased", "direct", "own", "spaced"], "{v}");
    assert!(v["notes"].to_string().contains("2 other mentions"), "{v}");
    assert_eq!(r.code(&["query", "callers", "norm", "--in", "src/a.js"]), 2);
    r.write("src/core/index.js", "export const nothing = 1;\n");
    r.ok(&["refresh"]);
    assert_eq!(r.ok(&["query", "callers", "norm", "--in", "src/core/text.js"])["total"], 3);
    r.assert_equals_rebuild();
}

#[test]
fn user_text_in_architecture_survives() {
    let r = Repo::new(false);
    r.ok(&["index"]);
    let p = r.0.join(ei::DIR).join("ARCHITECTURE.md");
    let s = fs::read_to_string(&p).unwrap();
    fs::write(&p, format!("Mine above\n{s}Mine below\n")).unwrap();
    r.write("src/mail/send.ts", "import '../cart/tax';\n");
    r.ok(&["refresh"]);
    let s = fs::read_to_string(&p).unwrap();
    assert!(s.starts_with("Mine above\n") && s.ends_with("Mine below\n") && s.contains("`src/mail` -> `src/cart`"), "{s}");
    r.ok(&["init"]);
    assert_eq!(fs::read_to_string(&p).unwrap(), s);
}

fn hook(cwd: &str) -> (String, Option<i32>) {
    run_hook("session-start", cwd, "")
}

fn run_hook(which: &str, cwd: &str, auto: &str) -> (String, Option<i32>) {
    let mut c = Command::new(BIN).args(["hook", which]).env("ENGINEERING_INTELLIGENCE_AUTO", auto).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    use std::io::Write;
    write!(c.stdin.take().unwrap(), "{}", serde_json::json!({"cwd": cwd, "hook_event_name": "SessionStart"})).unwrap();
    let o = c.wait_with_output().unwrap();
    (String::from_utf8(o.stdout).unwrap(), o.status.code())
}

#[test]
fn session_hook() {
    let r = Repo::new(true);
    let at = |r: &Repo| hook(r.0.join("src").to_str().unwrap());
    let (t, code) = at(&r);
    assert_eq!((t.as_str(), code), ("", Some(0)), "silent in small projects");
    assert!(!r.0.join(ei::DIR).exists(), "the hook must not create anything");
    r.ok(&["index"]);
    assert!(at(&r).0.contains("FRESH"));
    r.write("src/mail/send.ts", "export function longer_than_before() { return 12345; }\n");
    let (t, _) = at(&r);
    assert!(t.contains("STALE") && t.contains("refresh") && t.len() < 320, "{t}");
    fs::write(r.0.join(ei::DIR).join("index.db"), "junk junk junk junk").unwrap();
    let (t, code) = at(&r);
    assert!(t.contains("unusable") && code == Some(0), "{t}");
    let plain = Repo::new(false);
    assert_eq!(at(&plain), (String::new(), Some(0)), "silent outside Git projects without an index");
    assert_eq!(hook("/definitely/not/here").1, Some(0));
}

#[test]
fn automatic_index() {
    let r = Repo::new(true);
    let at = |which: &str, auto: &str| {
        let (t, code) = run_hook(which, r.0.to_str().unwrap(), auto);
        assert_eq!(code, Some(0));
        t
    };
    let dir = r.0.join(ei::DIR);
    at("sync", "");
    assert!(!dir.exists(), "small projects are left alone");

    for i in 0..ei::index::AUTO_MIN {
        r.write(&format!("src/many/m{i}.ts"), &format!("export function f{i}() {{ return {i}; }}\n"));
    }
    r.commit("grown");
    at("sync", "0");
    assert!(!dir.exists(), "switched off");
    assert!(at("session-start", "off").contains("missing"));
    assert!(at("session-start", "").contains("being built") && !dir.exists(), "reporting creates nothing");

    assert_eq!(at("sync", ""), "");
    assert_eq!(r.state(), "FRESH");
    r.assert_equals_rebuild();
    let git = Command::new("git").arg("-C").arg(&r.0).args(["status", "--porcelain"]).output().unwrap();
    assert!(git.stdout.is_empty(), "an automatic index stays out of git status");

    r.write("src/many/m0.ts", "export function replaced() { return 'longer than before'; }\n");
    at("sync", "0");
    assert_eq!(r.state(), "STALE");
    at("sync", "");
    assert_eq!(r.state(), "FRESH");
    assert_eq!(r.paths(&["query", "symbol", "replaced"]), ["src/many/m0.ts"]);

    fs::write(dir.join("index.db"), "junk junk junk junk").unwrap();
    at("sync", "");
    assert_eq!(fs::read(dir.join("index.db")).unwrap(), b"junk junk junk junk", "damage is reported, not repaired unasked");

    let plain = Repo::new(false);
    for i in 0..ei::index::AUTO_MIN {
        plain.write(&format!("src/m{i}.ts"), "export const x = 1;\n");
    }
    run_hook("sync", plain.0.to_str().unwrap(), "");
    assert!(!plain.0.join(ei::DIR).exists(), "only Git repositories");
}
