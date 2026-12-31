//! Change detection and the indexing transaction.
//!
//! The file system is the only source of truth for freshness: every file is
//! fingerprinted and compared with the stored hash. Git is recorded for context
//! and never used to conclude that nothing changed.

use crate::discover::{self, Content, Discovery};
use crate::error::{Error, Result};
use crate::parse::{self, Parsed};
use crate::{facts, git, project, report, resolve, store, util};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

struct Known {
    size: u64,
    mtime: i64,
    hash: String,
}

#[derive(Default, Serialize, Debug, Clone)]
pub struct Changes {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub deleted: Vec<String>,
    pub renamed: Vec<(String, String)>,
}

impl Changes {
    pub fn count(&self) -> usize {
        self.added.len() + self.modified.len() + self.deleted.len() + self.renamed.len()
    }
}

pub struct Scan {
    pub changes: Changes,
    pub disk: Discovery,
    /// Same content, new timestamp.
    touched: Vec<String>,
    pub bytes_read: u64,
}

/// Work through `items` on all cores, keeping order. Workers get a large stack
/// because the parser recurses.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len().max(1)).min(16);
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..n)
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(s, || {
                        let mut got = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(x) = items.get(i) else { return got };
                            got.push((i, f(x)));
                        }
                    })
                    .expect("spawn worker")
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("worker panicked")).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// Compare the working tree with the index. With `quick`, files whose size and
/// timestamp are unchanged are assumed unchanged; without it every file is read.
pub fn scan(root: &Path, c: &Connection, quick: bool) -> Result<Scan> {
    let mut known: HashMap<String, Known> = c
        .prepare("SELECT path,size,mtime,hash FROM files")?
        .query_map([], |r| {
            Ok((r.get(0)?, Known { size: r.get::<_, i64>(1)? as u64, mtime: r.get(2)?, hash: r.get(3)? }))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut disk = discover::discover(root)?;
    let check: Vec<String> = disk
        .files
        .iter()
        .filter(|(p, f)| {
            !(quick && known.get(*p).is_some_and(|k| k.size == f.size && k.mtime == f.mtime))
        })
        .map(|(p, _)| p.clone())
        .collect();
    let hashes = parallel(&check, |p| discover::fingerprint(&root.join(p)));

    let mut ch = Changes::default();
    let mut touched = Vec::new();
    let mut bytes = 0;
    let mut fresh: HashMap<&str, String> = HashMap::new();
    for (p, h) in check.iter().zip(hashes) {
        match h {
            Err(reason) => {
                disk.files.remove(p);
                disk.skipped.insert(p.clone(), reason.into());
            }
            Ok(h) => {
                let f = &disk.files[p];
                bytes += f.size;
                match known.get(p) {
                    None => {
                        fresh.insert(p, h);
                        ch.added.push(p.clone());
                    }
                    Some(k) if k.hash != h => ch.modified.push(p.clone()),
                    Some(k) if k.mtime != f.mtime => touched.push(p.clone()),
                    Some(_) => {}
                }
            }
        }
    }
    known.retain(|p, _| !disk.files.contains_key(p));
    ch.deleted = known.keys().cloned().collect();
    ch.deleted.sort();

    // A rename is a deleted and an added file with identical content, provided
    // the pairing is unambiguous and the file keeps its language and role.
    let mut by_hash: HashMap<&str, (Vec<&String>, Vec<&String>)> = HashMap::new();
    for d in &ch.deleted {
        by_hash.entry(&known[d].hash).or_default().0.push(d);
    }
    for a in &ch.added {
        by_hash.entry(&fresh[a.as_str()]).or_default().1.push(a);
    }
    let mut renamed: Vec<(String, String)> = by_hash
        .into_values()
        .filter_map(|(d, a)| match (&d[..], &a[..]) {
            ([d], [a])
                if known[*d].size > 0
                    && parse::language(d) == parse::language(a)
                    && parse::file_kind(d) == parse::file_kind(a)
                    && d.ends_with(".tsx") == a.ends_with(".tsx") =>
            {
                Some(((*d).clone(), (*a).clone()))
            }
            _ => None,
        })
        .collect();
    renamed.sort();
    ch.added.retain(|p| !renamed.iter().any(|r| r.1 == *p));
    ch.deleted.retain(|p| !renamed.iter().any(|r| r.0 == *p));
    ch.renamed = renamed;
    Ok(Scan { changes: ch, disk, touched, bytes_read: bytes })
}

#[derive(Serialize, Debug, Default)]
pub struct ShapeChange {
    pub path: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct Run {
    pub mode: &'static str,
    pub files_indexed: usize,
    pub files_parsed: usize,
    pub files_unchanged: usize,
    pub files_skipped: usize,
    pub parse_errors: Vec<String>,
    pub changes: Changes,
    /// Files whose set of declared symbols changed: their dependents matter most.
    pub declarations_changed: Vec<ShapeChange>,
    pub dependents: Vec<String>,
    pub affected_modules: Vec<String>,
    pub facts_staled: usize,
    pub source_bytes_read: u64,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

struct Loaded {
    path: String,
    size: u64,
    mtime: i64,
    hash: String,
    lines: usize,
    level: &'static str,
    parsed: Parsed,
}

const EXCLUDE_TEMPLATE: &str = "# Extra paths to keep out of the index, in .gitignore syntax.\n";

/// Create the directory and an empty database. Existing files are left alone.
pub fn init(root: &Path) -> Result<bool> {
    let new = !store::exists(root);
    if new {
        store::create(root)?;
    }
    scaffold(root)?;
    Ok(new)
}

fn scaffold(root: &Path) -> Result<()> {
    let d = store::dir(root);
    for (name, body) in [
        ("exclude", EXCLUDE_TEMPLATE),
        // Generated files change with every refresh. If they were committed, Git
        // would refuse to switch branches; only hand-written files are shared.
        (".gitignore", "*\n!.gitignore\n!exclude\n!DECISIONS.md\n"),
        ("DECISIONS.md", report::DECISIONS_TEMPLATE),
    ] {
        let p = d.join(name);
        if !p.exists() {
            std::fs::write(p, body)?;
        }
    }
    Ok(())
}

/// Bring the index up to date. `rebuild` re-parses everything; otherwise only
/// files whose content changed are parsed.
pub fn run(root: &Path, rebuild: bool, quick: bool) -> Result<Run> {
    let start = Instant::now();
    let store::Opened { mut conn, note } = store::open_for_index(root, rebuild)?;
    scaffold(root)?;
    let first = store::meta(&conn, "last_success")?.is_none();
    // An index written by another engine version may lack what this one extracts.
    let outdated = !first && store::meta(&conn, "indexer_version")?.as_deref() != Some(crate::VERSION);
    let full = rebuild || first || outdated;
    let mode = if full { "full" } else { "incremental" };

    conn.execute(
        "INSERT INTO index_runs(mode,state,started_at) VALUES(?,'running',?)",
        params![mode, util::now()],
    )?;
    let run_id = conn.last_insert_rowid();

    let s = scan(root, &conn, quick && !full)?;
    let mut todo: Vec<String> = s.changes.added.iter().chain(&s.changes.modified).cloned().collect();
    if full {
        todo = s.disk.files.keys().cloned().collect();
    }
    let parse_bytes = AtomicU64::new(0);
    let loaded: Vec<std::result::Result<Loaded, (String, &'static str)>> = parallel(&todo, |p| {
        let f = &s.disk.files[p];
        let lang = parse::language(p);
        let mut l = Loaded {
            path: p.clone(),
            size: f.size,
            mtime: f.mtime,
            hash: String::new(),
            lines: 0,
            level: parse::level(lang).as_str(),
            parsed: Parsed::default(),
        };
        match discover::read(&root.join(p)) {
            Content::Text(b, h) => {
                parse_bytes.fetch_add(b.len() as u64, Ordering::Relaxed);
                l.size = b.len() as u64;
                l.hash = h;
                l.lines = b.iter().filter(|c| **c == b'\n').count() + usize::from(b.last().is_some_and(|c| *c != b'\n'));
                l.parsed = parse::parse(p, &b);
            }
            Content::Large(h) => {
                l.hash = h;
                l.level = "FILE_ONLY";
            }
            Content::Skip(r) => return Err((p.clone(), r)),
        }
        Ok(l)
    });

    let mut skipped = s.disk.skipped.clone();
    let mut files: BTreeSet<String> = s.disk.files.keys().cloned().collect();
    let mut ready = Vec::new();
    for l in loaded {
        match l {
            Ok(l) => ready.push(l),
            Err((p, r)) => {
                files.remove(&p);
                skipped.insert(p, r.into());
            }
        }
    }

    let mut out = Run {
        mode,
        files_indexed: files.len(),
        files_parsed: ready.len(),
        files_unchanged: files.len().saturating_sub(ready.len()),
        files_skipped: skipped.len(),
        changes: s.changes.clone(),
        source_bytes_read: s.bytes_read + parse_bytes.into_inner(),
        note,
        ..Run::default()
    };

    let old_head = store::meta(&conn, "git_head")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    apply(&tx, root, &s, &files, &skipped, ready, full, &mut out)?;
    #[cfg(debug_assertions)]
    if std::env::var_os("EI_TEST_CRASH_BEFORE_COMMIT").is_some() {
        std::process::exit(99);
    }
    tx.execute("UPDATE index_runs SET state='interrupted' WHERE state='running' AND id<>?", [run_id])?;
    tx.execute(
        "UPDATE index_runs SET state='complete',parsed=?,bytes_read=? WHERE id=?",
        params![out.files_parsed as i64, out.source_bytes_read as i64, run_id],
    )?;
    tx.commit()?;
    if full || s.changes.count() > 0 || store::meta(&conn, "git_head")? != old_head || !report::present(root) {
        report::write_all(root, &conn)?;
    }
    out.duration_ms = start.elapsed().as_millis() as u64;
    conn.execute("UPDATE index_runs SET duration_ms=? WHERE id=?", params![out.duration_ms as i64, run_id])?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn apply(
    tx: &Transaction,
    root: &Path,
    s: &Scan,
    files: &BTreeSet<String>,
    skipped: &BTreeMap<String, String>,
    ready: Vec<Loaded>,
    full: bool,
    out: &mut Run,
) -> Result<()> {
    let ch = &s.changes;
    let manifest_dirs = project::manifest_dirs(files.iter().map(String::as_str));
    let mut touched_modules = BTreeSet::new();

    // Dependents are read before edges change, so callers of deleted files show.
    let hit: HashSet<&String> = ch.modified.iter().chain(&ch.deleted).chain(ch.renamed.iter().map(|r| &r.0)).collect();
    let mut dependents = BTreeSet::new();
    for p in &hit {
        for d in store::strings(tx, DEPENDENTS, &[p])? {
            if !hit.contains(&d) {
                dependents.insert(d);
            }
        }
        touched_modules.extend(store::strings(
            tx,
            "SELECT m.path FROM modules m JOIN files f ON f.module_id=m.id WHERE f.path=?",
            &[p],
        )?);
    }

    for (from, to) in &ch.renamed {
        tx.execute("UPDATE files SET path=? WHERE path=?", [to, from])?;
        tx.execute("UPDATE facts SET path=? WHERE path=?", [to, from])?;
    }
    for p in &ch.deleted {
        tx.execute("DELETE FROM files WHERE path=?", [p])?;
        out.facts_staled += tx.execute("UPDATE facts SET state='STALE' WHERE path=? AND state<>'STALE'", [p])?;
    }
    for p in s.touched.iter().chain(ch.renamed.iter().map(|r| &r.1)) {
        tx.execute("UPDATE files SET mtime=? WHERE path=?", params![s.disk.files[p].mtime, p])?;
    }

    let modified: HashSet<&String> = ch.modified.iter().collect();
    let mut resolve_ids = Vec::new();
    for l in &ready {
        let before = if modified.contains(&l.path) { Some(declarations(tx, &l.path)?) } else { None };
        let id = insert(tx, l, &manifest_dirs)?;
        resolve_ids.push(id);
        if l.parsed.errors {
            out.parse_errors.push(l.path.clone());
        }
        if let Some(before) = before {
            let after = declarations(tx, &l.path)?;
            if before != after {
                out.declarations_changed.push(ShapeChange {
                    path: l.path.clone(),
                    added: after.difference(&before).cloned().collect(),
                    removed: before.difference(&after).cloned().collect(),
                });
            }
        }
        out.facts_staled += facts::recheck(tx, root, &l.path)?;
    }

    // Adding or removing a manifest moves module boundaries; adding, removing or
    // renaming any file can change what other files' imports point to. Both are
    // recomputed from stored rows without re-reading source.
    let set_changed = !(ch.added.is_empty() && ch.deleted.is_empty() && ch.renamed.is_empty());
    if full || set_changed {
        let rows: Vec<(i64, String, String)> = tx
            .prepare("SELECT f.id,f.path,m.path FROM files f JOIN modules m ON m.id=f.module_id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (id, path, old) in rows {
            let m = project::module_of(&path, &manifest_dirs);
            if m != old {
                tx.execute("UPDATE files SET module_id=? WHERE id=?", params![module_id(tx, &m)?, id])?;
            }
        }
        tx.execute("DELETE FROM modules WHERE id NOT IN (SELECT module_id FROM files)", [])?;
    }
    let manifest_changed = ch.modified.iter().any(|p| resolve::is_resolution_manifest(p));
    let ctx = resolve::Context::new(root, files.iter().cloned().collect());
    if full || set_changed || manifest_changed {
        resolve_ids = tx
            .prepare("SELECT DISTINCT file_id FROM imports")?
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
    }
    link(tx, &ctx, &resolve_ids)?;

    for p in ch.added.iter().chain(&ch.modified).chain(ch.renamed.iter().map(|r| &r.1)) {
        touched_modules.extend(store::strings(
            tx,
            "SELECT m.path FROM modules m JOIN files f ON f.module_id=m.id WHERE f.path=?",
            &[p],
        )?);
    }
    out.affected_modules = touched_modules.into_iter().collect();
    out.dependents = dependents.into_iter().collect();

    tx.execute("DELETE FROM skipped", [])?;
    let mut ins = tx.prepare("INSERT INTO skipped VALUES(?,?)")?;
    for (p, r) in skipped {
        ins.execute([p, r])?;
    }
    let mains = store::strings(
        tx,
        "SELECT DISTINCT f.path FROM symbols s JOIN files f ON f.id=s.file_id
         WHERE s.name='main' AND f.kind='source'
           AND ((f.language IN('rust','go','c','cpp') AND s.parent_id IS NULL) OR f.language='java')
         ORDER BY 1",
        &[],
    )?;
    let profile = project::detect(root, files, &mains);
    store::set_meta(tx, "profile", &serde_json::to_string(&profile)?)?;
    store::set_meta(tx, "root", &root.to_string_lossy())?;
    store::set_meta(tx, "indexer_version", crate::VERSION)?;
    store::set_meta(tx, "last_success", &util::now().to_string())?;
    store::set_meta(tx, "git_head", &git::head(root).unwrap_or_default())?;
    store::set_meta(tx, "git_branch", &git::branch(root).unwrap_or_default())?;
    Ok(())
}

pub const DEPENDENTS: &str = "SELECT DISTINCT s.path FROM edges e JOIN imports i ON i.id=e.import_id
  JOIN files s ON s.id=i.file_id JOIN files t ON t.id=e.target_id WHERE t.path=? ORDER BY 1";
pub const DEPENDENCIES: &str = "SELECT DISTINCT t.path FROM edges e JOIN imports i ON i.id=e.import_id
  JOIN files s ON s.id=i.file_id JOIN files t ON t.id=e.target_id WHERE s.path=? ORDER BY 1";

fn declarations(c: &Connection, path: &str) -> Result<BTreeSet<String>> {
    Ok(store::strings(
        c,
        "SELECT s.kind||' '||COALESCE(p.name||'.','')||s.name FROM symbols s JOIN files f ON f.id=s.file_id
         LEFT JOIN symbols p ON p.id=s.parent_id WHERE f.path=?",
        &[&path],
    )?
    .into_iter()
    .collect())
}

fn module_id(c: &Connection, path: &str) -> Result<i64> {
    if let Some(id) = c
        .prepare_cached("SELECT id FROM modules WHERE path=?")?
        .query_row([path], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    c.execute("INSERT INTO modules(path) VALUES(?)", [path])?;
    Ok(c.last_insert_rowid())
}

/// Write one file's records, replacing its old ones. The file keeps its row id
/// so edges from unchanged files stay valid.
fn insert(tx: &Transaction, l: &Loaded, manifest_dirs: &BTreeSet<String>) -> Result<i64> {
    let lang = parse::language(&l.path);
    let status = if l.parsed.errors { "syntax_errors" } else { "ok" };
    let module = module_id(tx, &project::module_of(&l.path, manifest_dirs))?;
    tx.prepare_cached(
        "INSERT INTO files(path,language,kind,module_id,size,mtime,hash,lines,level,status,indexed_at)
         VALUES(?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(path) DO UPDATE SET language=excluded.language,kind=excluded.kind,module_id=excluded.module_id,
           size=excluded.size,mtime=excluded.mtime,hash=excluded.hash,lines=excluded.lines,level=excluded.level,
           status=excluded.status,indexed_at=excluded.indexed_at",
    )?
    .execute(params![
        l.path,
        lang,
        parse::file_kind(&l.path),
        module,
        l.size as i64,
        l.mtime,
        l.hash,
        l.lines as i64,
        l.level,
        status,
        util::now()
    ])?;
    let id: i64 = tx.prepare_cached("SELECT id FROM files WHERE path=?")?.query_row([&l.path], |r| r.get(0))?;
    for t in ["refs", "imports", "symbols"] {
        tx.prepare_cached(&format!("DELETE FROM {t} WHERE file_id=?"))?.execute([id])?;
    }
    let mut ids: Vec<i64> = Vec::with_capacity(l.parsed.symbols.len());
    let mut st = tx.prepare_cached(
        "INSERT INTO symbols(file_id,parent_id,name,kind,start_line,end_line,is_test) VALUES(?,?,?,?,?,?,?)",
    )?;
    for s in &l.parsed.symbols {
        let parent = s.parent.map(|i| ids[i]);
        st.execute(params![id, parent, s.name, s.kind, s.start as i64, s.end.map(|e| e as i64), s.is_test])?;
        ids.push(tx.last_insert_rowid());
    }
    let mut st = tx.prepare_cached("INSERT INTO refs(file_id,symbol_id,name,kind,line) VALUES(?,?,?,?,?)")?;
    for r in &l.parsed.refs {
        st.execute(params![id, r.from.map(|i| ids[i]), r.name, r.kind, r.line as i64])?;
    }
    let mut st = tx.prepare_cached("INSERT INTO imports(file_id,spec,kind,line,status) VALUES(?,?,?,?,'external')")?;
    for i in &l.parsed.imports {
        st.execute(params![id, i.spec, i.kind, i.line as i64])?;
    }
    Ok(id)
}

fn link(tx: &Transaction, ctx: &resolve::Context, file_ids: &[i64]) -> Result<()> {
    let ids: HashMap<String, i64> = tx
        .prepare("SELECT path,id FROM files")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut sel = tx.prepare(
        "SELECT i.id,i.spec,i.kind,f.path,f.language FROM imports i JOIN files f ON f.id=i.file_id WHERE f.id=?",
    )?;
    let mut del = tx.prepare("DELETE FROM edges WHERE import_id=?")?;
    let mut upd = tx.prepare("UPDATE imports SET status=? WHERE id=? AND status<>?1")?;
    let mut ins = tx.prepare("INSERT OR IGNORE INTO edges VALUES(?,?)")?;
    for f in file_ids {
        let rows: Vec<(i64, String, String, String, String)> = sel
            .query_map([f], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (id, spec, kind, path, lang) in rows {
            let r = ctx.resolve(&path, &lang, &kind, &spec);
            del.execute([id])?;
            upd.execute(params![r.status, id])?;
            for t in &r.targets {
                if let Some(t) = ids.get(t) {
                    ins.execute([id, *t])?;
                }
            }
        }
    }
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct Status {
    /// FRESH, STALE, INCOMPLETE, EMPTY
    pub state: &'static str,
    pub check: &'static str,
    pub last_indexed: Option<String>,
    pub indexed_revision: Option<String>,
    pub current_revision: Option<String>,
    pub uncommitted_files: Option<usize>,
    pub files: i64,
    pub symbols: i64,
    pub changed: usize,
    pub changes: Changes,
    pub stale_facts: i64,
    pub notes: Vec<String>,
}

pub fn status(root: &Path, quick: bool) -> Result<Status> {
    let c = store::open(root)?;
    let last = store::meta(&c, "last_success")?.and_then(|v| v.parse().ok());
    let mut notes = Vec::new();
    let changes = if last.is_some() { scan(root, &c, quick)?.changes } else { Changes::default() };
    let latest: Option<String> =
        c.query_row("SELECT state FROM index_runs ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()?;
    let interrupted = latest.as_deref() == Some("running");
    if interrupted {
        notes.push("the latest indexing run did not finish (or is still running); data is from the run before it".into());
    }
    let mut outdated = false;
    if let Some(v) = store::meta(&c, "indexer_version")?
        && v != crate::VERSION
    {
        outdated = true;
        notes.push(format!("indexed by engine {v}, this is {}; the next refresh re-parses everything", crate::VERSION));
    }
    if store::meta(&c, "root")?.is_some_and(|r| Path::new(&r) != root) {
        notes.push("the index was created at another location".into());
    }
    let rev = store::meta(&c, "git_head")?.filter(|s| !s.is_empty());
    let head = git::head(root);
    if rev != head && changes.count() == 0 {
        notes.push("Git revision moved but indexed content is identical".into());
    }
    Ok(Status {
        state: if last.is_none() {
            "EMPTY"
        } else if changes.count() > 0 || outdated {
            "STALE"
        } else if interrupted {
            "INCOMPLETE"
        } else {
            "FRESH"
        },
        check: if quick { "size+mtime" } else { "content-hash" },
        last_indexed: last.map(util::iso),
        indexed_revision: rev,
        current_revision: head,
        uncommitted_files: git::uncommitted(root),
        files: store::count(&c, "SELECT count(*) FROM files")?,
        symbols: store::count(&c, "SELECT count(*) FROM symbols")?,
        changed: changes.count(),
        changes,
        stale_facts: store::count(&c, "SELECT count(*) FROM facts WHERE state='STALE'")?,
        notes,
    })
}

/// Order-independent text dump of everything derived from source. Two indexes of
/// the same tree must dump identically however they were produced.
pub fn dump(c: &Connection) -> Result<Vec<String>> {
    let mut v = store::strings(c, "SELECT 'F|'||f.path||'|'||f.language||'|'||f.kind||'|'||m.path||'|'||f.hash||'|'||f.lines||'|'||f.level||'|'||f.status FROM files f JOIN modules m ON m.id=f.module_id", &[])?;
    v.extend(store::strings(c, "SELECT 'S|'||f.path||'|'||s.kind||'|'||s.name||'|'||s.start_line||'|'||COALESCE(s.end_line,'?')||'|'||s.is_test||'|'||COALESCE(p.name,'') FROM symbols s JOIN files f ON f.id=s.file_id LEFT JOIN symbols p ON p.id=s.parent_id", &[])?);
    v.extend(store::strings(c, "SELECT 'R|'||f.path||'|'||r.kind||'|'||r.name||'|'||r.line||'|'||COALESCE(s.name,'') FROM refs r JOIN files f ON f.id=r.file_id LEFT JOIN symbols s ON s.id=r.symbol_id", &[])?);
    v.extend(store::strings(c, "SELECT 'I|'||f.path||'|'||i.kind||'|'||i.spec||'|'||i.line||'|'||i.status FROM imports i JOIN files f ON f.id=i.file_id", &[])?);
    v.extend(store::strings(c, "SELECT 'E|'||f.path||'|'||i.spec||'|'||t.path FROM edges e JOIN imports i ON i.id=e.import_id JOIN files f ON f.id=i.file_id JOIN files t ON t.id=e.target_id", &[])?);
    v.extend(store::strings(c, "SELECT 'M|'||path FROM modules", &[])?);
    v.extend(store::strings(c, "SELECT 'X|'||path||'|'||reason FROM skipped", &[])?);
    v.sort();
    Ok(v)
}

#[derive(Serialize, Debug)]
pub struct Validation {
    pub ok: bool,
    pub schema_version: i64,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

/// Structural checks plus a full fingerprint comparison.
pub fn validate(root: &Path) -> Result<Validation> {
    let c = store::open(root)?;
    let mut problems = store::integrity(&c)?;
    let mut warnings = Vec::new();
    if store::meta(&c, "last_success")?.is_none() {
        problems.push("no indexing run has completed".into());
    }
    let bad = store::count(&c, "SELECT count(*) FROM symbols s JOIN files f ON f.id=s.file_id WHERE s.start_line>f.lines OR s.end_line>f.lines+1 OR s.end_line<s.start_line")?;
    if bad > 0 {
        problems.push(format!("{bad} symbols point outside their file"));
    }
    if problems.is_empty() {
        let ch = scan(root, &c, false)?.changes;
        if ch.count() > 0 {
            warnings.push(format!("{} files differ from the index; run refresh", ch.count()));
        }
        for p in store::strings(&c, "SELECT path FROM files", &[])? {
            if crate::secrets::path_is_secret(&p) {
                problems.push(format!("secret-like path is indexed: {p}"));
            }
        }
    }
    Ok(Validation { ok: problems.is_empty(), schema_version: store::version(&c)?, problems, warnings })
}

/// What the session hooks may do in this repository without being asked.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Auto {
    Build,
    Refresh,
    /// Too small to profit from an index.
    Small,
    /// Too large to index unasked, or switched off, or not a project.
    Ask,
}

/// Below this many source files, reading directly was as cheap as an index.
pub const AUTO_MIN: usize = 50;
const AUTO_MAX: usize = 20_000;

pub fn auto(root: &Path) -> Auto {
    let off = std::env::var("ENGINEERING_INTELLIGENCE_AUTO").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false"));
    if off || !root.join(".git").exists() || guard_root(root).is_err() || store::check_dir(root).is_err() {
        return Auto::Ask;
    }
    if store::exists(root) {
        return Auto::Refresh;
    }
    let Ok(d) = discover::discover(root) else { return Auto::Ask };
    let code = |p: &&String| matches!(parse::level(parse::language(p)), parse::Level::PartialAst | parse::Level::SymbolSearch);
    match d.files.keys().filter(code).count() {
        n if n < AUTO_MIN => Auto::Small,
        n if n > AUTO_MAX => Auto::Ask,
        _ => Auto::Build,
    }
}

/// Create or refresh the index as `auto` allows. A damaged one is left alone.
pub fn sync(root: &Path) -> Result<()> {
    match auto(root) {
        Auto::Build => {
            // Nobody asked for these files, so Git must not list any of them.
            let d = store::dir(root);
            if !d.exists() {
                std::fs::create_dir_all(&d)?;
                std::fs::write(d.join(".gitignore"), "*\n")?;
            }
            run(root, false, true).map(drop)
        }
        Auto::Refresh if status(root, true)?.state != "FRESH" => run(root, false, true).map(drop),
        _ => Ok(()),
    }
}

/// Find the repository root for `start`: Git's top level, else the nearest
/// ancestor that already has an index, else `start` itself.
pub fn find_root(start: &Path) -> Result<std::path::PathBuf> {
    let start = util::canonical(start).map_err(|_| Error::Usage(format!("no such directory: {}", start.display())))?;
    if !start.is_dir() {
        return Err(Error::Usage(format!("not a directory: {}", start.display())));
    }
    if let Some(t) = git::toplevel(&start) {
        return util::canonical(&t);
    }
    for a in start.ancestors() {
        if a.join(crate::DIR).is_dir() {
            return Ok(a.to_path_buf());
        }
    }
    Ok(start)
}

/// Indexing a home directory or a drive root is never what someone wants.
pub fn guard_root(root: &Path) -> Result<()> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let is_home = home.is_some_and(|h| util::canonical(Path::new(&h)).is_ok_and(|h| h == root));
    if root.parent().is_none() || is_home {
        return Err(Error::Usage(format!("refusing to index {}: not a project directory", root.display())));
    }
    Ok(())
}
