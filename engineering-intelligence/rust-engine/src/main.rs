use ei::error::{Error, Result};
use ei::query::{Listing, Query};
use ei::{DIR, VERSION, discover, facts, git, index, parse, report, store};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "engineering-intelligence: local, incremental codebase index

USAGE: engineering-intelligence <command> [options]

  doctor                     check engine, repository, Git, parsers and index
  init                       create an empty index directory (never overwrites)
  index [--rebuild]          create or update the index; --rebuild re-parses all
  refresh [--quick]          update only what changed
  status [--quick]           freshness summary
  changes [--quick]          files that differ from the index
  validate                   database integrity and fingerprints
  stats                      measured counts and run history
  query find <words>         names and paths matching free words (default kind)
  query symbol <name>        declarations (Name or Parent.name)
  query refs <name>          mentions: calls and type uses
  query callers <name>       call sites only
  query callees <name>       repository symbols it calls
                             --in <path>: only the declaration in that file
                             (refs, callers, callees)
  query outline <path>       symbols in one file
  query file <text>          paths containing text
  query deps <path>          imports of a file
  query tests <path>         tests linked to a file
  query module <text>        modules and their dependencies
  query facts [text]         recorded facts
  query trace [file]         map a stack trace (file or stdin) to symbols;
                             --tail N first repeats the last N input lines
  map [module]               module dependency overview
  map --impact <path>        files that depend on a file [--depth N]
  fact add <text> --state S [--path P] [--lines A-B]
  fact verify <id> [--lines A-B]      after re-reading the source
  fact remove <id>
  export <files|symbols|deps|modules|facts|manifest>   JSON on stdout
  hook session-start         one-line status for the plugin's hook (JSON on stdin)
  hook sync                  create or refresh the index when it is worth it

OPTIONS: --root <dir>  --json  --limit <n> (default 20; refs and callers 100)  --help  --version
  --quick compares size and time only; the default compares content hashes.
EXIT: 0 ok, 1 error, 2 usage, 3 no index, 4 index unusable, 5 validation failed
";

struct Args {
    pos: Vec<String>,
    opt: HashMap<String, String>,
}

impl Args {
    fn parse(it: impl Iterator<Item = String>) -> Result<Args> {
        const VALUES: &[&str] = &["root", "limit", "depth", "state", "path", "lines", "tail", "in"];
        const FLAGS: &[&str] = &["json", "quick", "rebuild", "impact", "help", "version"];
        let (mut pos, mut opt) = (Vec::new(), HashMap::new());
        let mut it = it.peekable();
        while let Some(a) = it.next() {
            if a == "--" {
                pos.extend(it.by_ref());
            } else if let Some(f) = a.strip_prefix("--") {
                let (k, inline) = f.split_once('=').map_or((f, None), |(k, v)| (k, Some(v.to_string())));
                if VALUES.contains(&k) {
                    let v = inline.or_else(|| it.next()).ok_or_else(|| Error::Usage(format!("--{k} needs a value")))?;
                    opt.insert(k.to_string(), v);
                } else if FLAGS.contains(&k) && inline.is_none() {
                    opt.insert(k.to_string(), String::new());
                } else {
                    return Err(Error::Usage(format!("unknown option {a}; see --help")));
                }
            } else if a == "-h" {
                opt.insert("help".into(), String::new());
            } else {
                pos.push(a);
            }
        }
        Ok(Args { pos, opt })
    }
    fn has(&self, k: &str) -> bool {
        self.opt.contains_key(k)
    }
    fn at(&self, i: usize) -> &str {
        self.pos.get(i).map_or("", String::as_str)
    }
    fn number(&self, k: &str, default: usize) -> Result<usize> {
        self.opt.get(k).map_or(Ok(default), |v| {
            v.parse().map_err(|_| Error::Usage(format!("--{k} must be a number")))
        })
    }
    fn lines(&self) -> Result<Option<(i64, i64)>> {
        let Some(v) = self.opt.get("lines") else { return Ok(None) };
        let (a, b) = v.split_once('-').unwrap_or((v, v));
        a.parse().ok().zip(b.parse().ok()).map(Some).ok_or_else(|| Error::Usage("--lines must look like 10-20".into()))
    }
}

/// Text for people, or one JSON document.
struct Out {
    text: String,
    json: Value,
    code: u8,
}

fn out(text: impl Into<String>, json: Value) -> Result<Out> {
    Ok(Out { text: text.into(), json, code: 0 })
}

fn capped(v: &[String]) -> String {
    let more = if v.len() > 10 { format!(", +{} more", v.len() - 10) } else { String::new() };
    format!("{}{more}", v.iter().take(10).cloned().collect::<Vec<_>>().join(", "))
}

fn change_lines(c: &index::Changes) -> String {
    let ren: Vec<String> = c.renamed.iter().map(|(a, b)| format!("{a} -> {b}")).collect();
    [("added", &c.added), ("modified", &c.modified), ("deleted", &c.deleted), ("renamed", &ren)]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(l, v)| format!("{l} {}: {}\n", v.len(), capped(v)))
        .collect()
}

/// JSON must stay small too: long path lists are cut, with the count kept.
fn trim_lists(v: &mut Value, max: usize) {
    match v {
        Value::Object(o) => {
            let mut cut = Vec::new();
            for (k, x) in o.iter_mut() {
                if let Value::Array(a) = x
                    && a.len() > max
                {
                    cut.push((format!("{k}_total"), a.len()));
                    a.truncate(max);
                }
                trim_lists(x, max);
            }
            for (k, n) in cut {
                o.insert(k, json!(n));
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| trim_lists(x, max)),
        _ => {}
    }
}

fn run_text(r: &index::Run) -> String {
    let mut t = format!(
        "{} index: {} files indexed, {} parsed, {} unchanged, {} skipped, {} ms\n{}",
        r.mode, r.files_indexed, r.files_parsed, r.files_unchanged, r.files_skipped, r.duration_ms,
        if r.mode == "full" { String::new() } else { change_lines(&r.changes) }
    );
    for d in r.declarations_changed.iter().take(10) {
        t += &format!("declarations in {}: +[{}] -[{}]\n", d.path, capped(&d.added), capped(&d.removed));
    }
    if r.mode != "full" && !r.dependents.is_empty() {
        t += &format!("dependents to consider: {}\n", capped(&r.dependents));
    }
    if r.facts_staled > 0 {
        t += &format!("facts now STALE: {}\n", r.facts_staled);
    }
    if !r.parse_errors.is_empty() {
        t += &format!("syntax errors, partial symbols: {}\n", capped(&r.parse_errors));
    }
    if let Some(n) = &r.note {
        t += &format!("note: {n}\n");
    }
    t
}

fn doctor(root: &Path) -> Result<Out> {
    let gitv = git::version();
    let (state, problem) = match store::open(root) {
        Ok(c) => match store::integrity(&c) {
            Ok(p) if p.is_empty() => ("ok".to_string(), false),
            Ok(p) => (format!("damaged: {}", p.join("; ")), true),
            Err(e) => (e.to_string(), true),
        },
        Err(Error::Missing) => ("missing (run index)".into(), false),
        Err(e) => (e.to_string(), true),
    };
    let rules = discover::discover(root).map(|d| (d.files.len(), d.skipped.len()));
    let (rules_ok, found) = match &rules {
        Ok((f, s)) => (true, format!("{f} files visible, {s} entries skipped")),
        Err(e) => (false, e.to_string()),
    };
    let is_repo = git::head(root).is_some() || root.join(".git").exists();
    let mut t = format!(
        "engine: {VERSION} ({}-{})\nroot: {}\ngit: {}{}\nindex: {state}\ndiscovery: {found}\nparsers:\n",
        std::env::consts::OS, std::env::consts::ARCH, root.display(),
        gitv.as_deref().unwrap_or("not found (optional)"),
        if is_repo { "" } else { ", not a Git repository" },
    );
    for (l, lev, gap) in parse::LANGUAGES {
        t += &format!("  {l}: {} (not covered: {gap})\n", lev.as_str());
    }
    let parsers: Vec<Value> = parse::LANGUAGES.iter().map(|(l, v, g)| json!({"language": l, "level": v, "not_covered": g})).collect();
    Ok(Out {
        text: t,
        json: json!({"engine": VERSION, "os": std::env::consts::OS, "arch": std::env::consts::ARCH, "root": root,
            "git": gitv, "git_repository": is_repo, "index": state, "discovery": found, "parsers": parsers}),
        code: u8::from(problem || !rules_ok),
    })
}

fn stats(root: &Path) -> Result<Out> {
    let c = store::open(root)?;
    let n = |sql: &str| store::count(&c, sql);
    let pairs = |sql: &str| -> Result<Vec<(String, i64)>> {
        let v = c.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(v)
    };
    let skipped = pairs("SELECT reason,count(*) FROM skipped GROUP BY 1 ORDER BY 1")?;
    let runs = pairs("SELECT mode||' '||state,count(*) FROM index_runs GROUP BY 1 ORDER BY 1")?;
    let imports = pairs("SELECT status,count(*) FROM imports GROUP BY 1 ORDER BY 1")?;
    let last: (Option<i64>, Option<i64>) = c.query_row(
        "SELECT (SELECT parsed FROM index_runs WHERE state='complete' ORDER BY id DESC LIMIT 1),
                (SELECT duration_ms FROM index_runs WHERE state='complete' ORDER BY id DESC LIMIT 1)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let size = std::fs::metadata(store::db_path(root))?.len();
    let map = |v: &[(String, i64)]| v.iter().map(|(k, n)| (k.clone(), json!(n))).collect::<serde_json::Map<_, _>>();
    let j = json!({
        "files": n("SELECT count(*) FROM files")?, "source_lines": n("SELECT COALESCE(sum(lines),0) FROM files")?,
        "symbols": n("SELECT count(*) FROM symbols")?, "references": n("SELECT count(*) FROM refs")?,
        "modules": n("SELECT count(*) FROM modules")?, "test_cases": n("SELECT count(*) FROM symbols WHERE is_test=1")?,
        "parse_failures": n("SELECT count(*) FROM files WHERE status<>'ok'")?, "facts": n("SELECT count(*) FROM facts")?,
        "imports": map(&imports), "skipped": map(&skipped), "runs": map(&runs),
        "last_run_parsed": last.0, "last_run_ms": last.1, "index_bytes": size,
    });
    let text = j.as_object().unwrap().iter().map(|(k, v)| format!("{k}: {v}\n")).collect::<String>();
    out(text, j)
}

fn listing(l: Listing) -> Result<Out> {
    let mut t: String = l.rows.iter().map(|r| format!("{}\n", r.text)).collect();
    if l.total == 0 {
        t += "no matches\n";
    }
    if l.total > l.rows.len() {
        t += &format!("({} of {} shown; use --limit)\n", l.rows.len(), l.total);
    }
    for n in &l.notes {
        t += &format!("note: {n}\n");
    }
    out(t, json!({"total": l.total, "results": l.rows.into_iter().map(|r| r.json).collect::<Vec<_>>(), "notes": l.notes}))
}

fn read_stdin() -> Result<String> {
    let mut b = Vec::new();
    std::io::stdin().take(4 << 20).read_to_end(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

/// `<tests> | query trace --tail N` replaces the test output on screen, so that
/// output must survive even when there is no usable index.
fn trace(root: &Path, a: &Args) -> Result<Out> {
    let term = a.at(2);
    let text = if term.is_empty() || term == "-" {
        read_stdin()?
    } else {
        String::from_utf8_lossy(&std::fs::read(term)?).into_owned()
    };
    let n = a.number("tail", 0)?;
    let limit = a.number("limit", 20)?;
    let lines: Vec<&str> = text.lines().collect();
    let shown = lines[lines.len().saturating_sub(n)..].join("\n");
    let found = store::open(root).and_then(|c| {
        if store::meta(&c, "last_success")?.is_none() {
            return Err(Error::Missing);
        }
        listing(Query { root, c: &c, limit, within: None }.trace(&text)?)
    });
    match found {
        Err(e) if n > 0 => Ok(Out {
            text: format!("{shown}\n--- locations ---\nnot available: {e}\n"),
            json: json!({"error": e.to_string(), "exit_code": e.exit_code(), "input": shown}),
            code: e.exit_code(),
        }),
        Ok(mut o) if n > 0 => {
            o.text.insert_str(0, &format!("{shown}\n--- locations ---\n"));
            Ok(o)
        }
        r => r,
    }
}

fn query(root: &Path, a: &Args) -> Result<Out> {
    if a.at(1) == "trace" {
        return trace(root, a);
    }
    let c = store::open(root)?;
    if store::meta(&c, "last_success")?.is_none() {
        return Err(Error::Missing);
    }
    const KINDS: &[&str] =
        &["find", "symbol", "refs", "callers", "callees", "outline", "file", "deps", "tests", "module", "facts"];
    let words;
    let (what, term) = if KINDS.contains(&a.at(1)) && a.at(1) != "find" {
        (a.at(1), a.at(2))
    } else {
        // `query occupancy report` is what people and models type first.
        words = a.pos[1..].iter().skip(usize::from(a.at(1) == "find")).cloned().collect::<Vec<_>>().join(" ");
        ("find", words.as_str())
    };
    // A cut-off caller list cannot answer "who uses this", so these show more.
    let rows = if matches!(what, "refs" | "callers") { 100 } else { 20 };
    let q = Query { root, c: &c, limit: a.number("limit", rows)?, within: a.opt.get("in").map(String::as_str) };
    if term.is_empty() && !matches!(what, "facts" | "module") {
        return Err(Error::Usage("usage: query <kind> <term>; see --help".into()));
    }
    listing(match what {
        "find" => q.find(term)?,
        "symbol" => q.symbol(term)?,
        "refs" => q.refs(term, false)?,
        "callers" => q.refs(term, true)?,
        "callees" => q.callees(term)?,
        "outline" => q.outline(term)?,
        "file" => q.file(term)?,
        "deps" => q.deps(term)?,
        "tests" => q.tests(term)?,
        "module" => q.modules(term)?,
        _ => q.facts(term)?,
    })
}

fn fact(root: &Path, a: &Args) -> Result<Out> {
    let c = store::open(root)?;
    let id = || a.at(2).parse::<i64>().map_err(|_| Error::Usage("expected a fact id".into()));
    let r = match a.at(1) {
        "add" => {
            let state = a.opt.get("state").ok_or_else(|| Error::Usage("--state is required".into()))?;
            let id = facts::add(&c, root, a.at(2), &state.to_uppercase(), a.opt.get("path").map(String::as_str), a.lines()?)?;
            out(format!("fact #{id} recorded\n"), json!({"id": id}))
        }
        "verify" => {
            facts::verify(&c, root, id()?, a.lines()?)?;
            out(format!("fact #{} verified\n", id()?), json!({"id": id()?}))
        }
        "remove" => {
            let removed = facts::remove(&c, id()?)?;
            out(if removed { "removed\n" } else { "no such fact\n" }, json!({"removed": removed}))
        }
        _ => return Err(Error::Usage("usage: fact add|verify|remove; see --help".into())),
    }?;
    if store::meta(&c, "last_success")?.is_some() {
        report::write_all(root, &c)?;
    }
    Ok(r)
}

fn export(root: &Path, what: &str) -> Result<Out> {
    let c = store::open(root)?;
    let table = |sql: &str| -> Result<Value> {
        let mut s = c.prepare(sql)?;
        let names: Vec<String> = s.column_names().map(|n| n.to_string()).collect();
        let rows = s
            .query_map([], |r| {
                let mut o = serde_json::Map::new();
                for (i, n) in names.iter().enumerate() {
                    use rusqlite::types::ValueRef::{Integer, Null, Text};
                    let v = match r.get_ref(i)? {
                        Integer(x) => json!(x),
                        Text(t) => json!(String::from_utf8_lossy(t)),
                        Null => Value::Null,
                        _ => json!("?"),
                    };
                    o.insert(n.clone(), v);
                }
                Ok(Value::Object(o))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Value::Array(rows))
    };
    let v = match what {
        "files" => table("SELECT f.path,f.language,f.kind,f.lines,f.hash,f.level,m.path AS module FROM files f JOIN modules m ON m.id=f.module_id ORDER BY 1")?,
        "symbols" => table("SELECT f.path,s.kind,s.name,s.start_line,s.end_line,p.name AS parent FROM symbols s JOIN files f ON f.id=s.file_id LEFT JOIN symbols p ON p.id=s.parent_id ORDER BY 1,4")?,
        "deps" => table("SELECT f.path AS source,i.line,i.spec,i.status,t.path AS target FROM imports i JOIN files f ON f.id=i.file_id LEFT JOIN edges e ON e.import_id=i.id LEFT JOIN files t ON t.id=e.target_id ORDER BY 1,2,5")?,
        "modules" => table("SELECT m.path,count(*) AS files,sum(f.lines) AS lines FROM modules m JOIN files f ON f.module_id=m.id GROUP BY 1 ORDER BY 1")?,
        "facts" => serde_json::to_value(facts::list(&c, "%")?)?,
        "manifest" => report::manifest(&c)?,
        _ => return Err(Error::Usage("export files|symbols|deps|modules|facts|manifest".into())),
    };
    out(format!("{}\n", serde_json::to_string(&v)?), v)
}

/// SessionStart hooks: at most a few lines, never an error, never a full read.
/// `sync` does the work in the background while `session-start` reports.
fn hook(sync: bool) -> Option<String> {
    let input: Value = serde_json::from_str(&read_stdin().ok()?).unwrap_or_default();
    let cwd = input["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok())?;
    let root = index::find_root(&cwd).ok()?;
    if sync {
        let _ = index::sync(&root);
        return None;
    }
    const CLI: &str = "engineering-intelligence";
    let auto = index::auto(&root);
    if !store::exists(&root) {
        if auto == index::Auto::Build {
            return Some(format!(
                "Codebase index: being built in the background. Once ready, `{CLI} query callers <name> --in <declaring file>` shows who uses something and `query find <words>` locates code. Until then use Grep."
            ));
        }
        // Stay quiet outside projects and in small ones.
        return (auto != index::Auto::Small && root.join(".git").exists() && index::guard_root(&root).is_ok()).then(|| {
            format!("Codebase index: missing. For work spanning several files, `{CLI} index` builds a local one.")
        });
    }
    Some(match index::status(&root, true) {
        Ok(s) => {
            let next = match s.state {
                "FRESH" => format!("To see who uses something: `{CLI} query callers <name> --in <declaring file>`. To locate code: `query find <words>`."),
                _ if auto == index::Auto::Refresh => format!("Being updated in the background; `{CLI} refresh` makes sure of it."),
                "EMPTY" => format!("Run `{CLI} index`."),
                _ => format!("Run `{CLI} refresh` before relying on it."),
            };
            let facts = if s.stale_facts > 0 { format!(" {} stale facts.", s.stale_facts) } else { String::new() };
            format!(
                "Codebase index: {} ({} files, {} changed, indexed {}).{facts} {next} Overview: {DIR}/INDEX.md",
                s.state, s.files, s.changed, s.last_indexed.as_deref().unwrap_or("never")
            )
        }
        Err(e) => format!("Codebase index: unusable. {e}. Continue with normal inspection meanwhile."),
    })
}

fn dispatch(a: &Args) -> Result<Out> {
    if a.has("version") {
        return out(format!("engineering-intelligence {VERSION}\n"), json!({"version": VERSION}));
    }
    if a.has("help") || a.pos.is_empty() || a.at(0) == "help" {
        return out(HELP, json!({"help": HELP}));
    }
    let start = a.opt.get("root").map_or_else(std::env::current_dir, |r| Ok(PathBuf::from(r)))?;
    let root = &index::find_root(&start)?;
    match a.at(0) {
        "doctor" => doctor(root),
        "init" => {
            index::guard_root(root)?;
            let new = index::init(root)?;
            out(
                if new { format!("created {DIR}/ (empty; run index)\n") } else { "already initialised; nothing overwritten\n".into() },
                json!({"created": new}),
            )
        }
        cmd @ ("index" | "refresh") => {
            index::guard_root(root)?;
            if cmd == "refresh" && !store::exists(root) {
                return Err(Error::Missing);
            }
            let r = index::run(root, cmd == "index" && a.has("rebuild"), a.has("quick"))?;
            let mut j = serde_json::to_value(&r)?;
            trim_lists(&mut j, a.number("limit", 20)?);
            out(run_text(&r), j)
        }
        "status" | "changes" => {
            let s = index::status(root, a.has("quick"))?;
            let mut j = if a.at(0) == "status" { serde_json::to_value(&s)? } else { serde_json::to_value(&s.changes)? };
            trim_lists(&mut j, a.number("limit", 20)?);
            if a.at(0) == "changes" {
                return out(if s.changed == 0 { "no changes since indexing\n".into() } else { change_lines(&s.changes) }, j);
            }
            let short = |r: &Option<String>| r.as_deref().map_or("none".to_string(), |r| r[..r.len().min(12)].to_string());
            let mut t = format!(
                "{} ({} check): {} files, {} symbols, {} changed, {} stale facts\nindexed {} at {}, HEAD {}, uncommitted {}\n{}",
                s.state, s.check, s.files, s.symbols, s.changed, s.stale_facts,
                s.last_indexed.as_deref().unwrap_or("never"), short(&s.indexed_revision), short(&s.current_revision),
                s.uncommitted_files.map_or("n/a".into(), |n| n.to_string()), change_lines(&s.changes)
            );
            for n in &s.notes {
                t += &format!("note: {n}\n");
            }
            out(t, j)
        }
        "validate" => {
            let v = index::validate(root)?;
            let mut t = format!("{} (schema {})\n", if v.ok { "valid" } else { "INVALID" }, v.schema_version);
            for p in &v.problems {
                t += &format!("problem: {p}\n");
            }
            for w in &v.warnings {
                t += &format!("warning: {w}\n");
            }
            Ok(Out { text: t, code: if v.ok { 0 } else { 5 }, json: serde_json::to_value(&v)? })
        }
        "stats" => stats(root),
        "query" => query(root, a),
        "map" => {
            let c = store::open(root)?;
            let q = Query { root, c: &c, limit: a.number("limit", 20)?, within: None };
            listing(if a.has("impact") {
                if a.at(1).is_empty() {
                    return Err(Error::Usage("map --impact <path>".into()));
                }
                q.impact(a.at(1), a.number("depth", 3)?)?
            } else {
                q.modules(a.at(1))?
            })
        }
        "fact" => fact(root, a),
        "export" => export(root, a.at(1)),
        c => Err(Error::Usage(format!("unknown command `{c}`; see --help"))),
    }
}

fn main() -> ExitCode {
    // The hook must never fail a session, whatever its input.
    if std::env::args().nth(1).as_deref() == Some("hook") {
        if let Some(t) = hook(std::env::args().nth(2).as_deref() == Some("sync")) {
            let _ = writeln!(std::io::stdout(), "{t}");
        }
        return ExitCode::SUCCESS;
    }
    let raw_json = std::env::args().any(|a| a == "--json");
    let result = Args::parse(std::env::args().skip(1)).and_then(|a| dispatch(&a));
    let mut so = std::io::stdout().lock();
    match result {
        Ok(o) => {
            // Ignore a closed pipe (`| head`).
            let _ = if raw_json { writeln!(so, "{}", o.json) } else { write!(so, "{}", o.text) };
            ExitCode::from(o.code)
        }
        Err(e) => {
            if raw_json {
                let _ = writeln!(so, "{}", json!({"error": e.to_string(), "exit_code": e.exit_code()}));
            } else {
                eprintln!("error: {e}");
            }
            ExitCode::from(e.exit_code())
        }
    }
}
