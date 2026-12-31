//! Targeted retrieval. Each answer is a short list of locations, and every file
//! it mentions is re-fingerprinted so stale rows are marked.

use crate::error::{Error, Result};
use crate::{discover, facts, index, report, store, util};
use regex::Regex;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

pub struct Listing {
    pub rows: Vec<Row>,
    pub total: usize,
    pub notes: Vec<String>,
}

pub struct Row {
    pub path: Option<String>,
    pub text: String,
    pub json: Value,
}

fn row(path: &str, text: String, json: Value) -> Row {
    Row { path: Some(path.into()), text, json }
}

pub struct Query<'a> {
    pub root: &'a Path,
    pub c: &'a Connection,
    pub limit: usize,
    /// Only the declaration in this file (`--in`).
    pub within: Option<&'a str>,
}

fn like(s: &str) -> String {
    format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

fn span(a: i64, b: Option<i64>) -> String {
    match b {
        Some(b) if b != a => format!("{a}-{b}"),
        Some(_) => a.to_string(),
        None => format!("{a}+"), // end unknown
    }
}

impl Query<'_> {
    fn finish(&self, mut rows: Vec<Row>, notes: Vec<String>) -> Result<Listing> {
        let total = rows.len();
        rows.truncate(self.limit);
        let mut state: HashMap<String, bool> = HashMap::new();
        for r in &mut rows {
            let Some(p) = &r.path else { continue };
            let fresh = match state.get(p) {
                Some(f) => *f,
                None => {
                    let stored = store::strings(self.c, "SELECT hash FROM files WHERE path=?", &[p])?;
                    let now = discover::fingerprint(&self.root.join(p)).ok();
                    let f = now.is_some() && stored.first() == now.as_ref();
                    state.insert(p.clone(), f);
                    f
                }
            };
            if !fresh {
                r.text.push_str("  [STALE: file changed since indexing]");
                r.json["stale"] = json!(true);
            }
        }
        Ok(Listing { rows, total, notes })
    }

    pub fn symbol(&self, term: &str) -> Result<Listing> {
        let (parent, name) = match term.rsplit_once("::").or_else(|| term.rsplit_once('.')) {
            Some((p, n)) if !n.is_empty() => (Some(p.rsplit([':', '.']).next().unwrap_or(p)), n),
            _ => (None, term),
        };
        const Q: &str = "SELECT f.path,s.kind,s.name,s.start_line,s.end_line,p.name,s.is_test,f.level
            FROM symbols s JOIN files f ON f.id=s.file_id LEFT JOIN symbols p ON p.id=s.parent_id WHERE ";
        let run = |cond: &str, arg: &str| -> Result<Vec<Row>> {
            let sql = format!("{Q}{cond} ORDER BY f.kind='test',s.is_test,length(s.name),f.path,s.start_line");
            let mut st = self.c.prepare(&sql)?;
            let v = st
                .query_map([arg], |r| {
                    let (path, kind, name): (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                    let (a, b): (i64, Option<i64>) = (r.get(3)?, r.get(4)?);
                    let parent: Option<String> = r.get(5)?;
                    let owner = parent.as_ref().map(|p| format!("{p}.")).unwrap_or_default();
                    let mut j = json!({"path": path, "lines": span(a, b), "kind": kind, "name": name});
                    if let Some(p) = &parent {
                        j["parent"] = json!(p);
                    }
                    if r.get::<_, bool>(6)? {
                        j["test"] = json!(true);
                    }
                    Ok((parent, row(&path, format!("{path}:{} {kind} {owner}{name}", span(a, b)), j)))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v.into_iter().filter(|(p, _)| parent.is_none() || p.as_deref() == parent).map(|x| x.1).collect())
        };
        let mut notes = Vec::new();
        let mut rows = run("s.name=?", name)?;
        if rows.is_empty() {
            rows = run("s.name LIKE ? ESCAPE '\\'", &like(name))?;
            if !rows.is_empty() {
                notes.push("no exact match; showing names that contain the term".into());
            }
        }
        self.finish(rows, notes)
    }

    /// Free words, matched against symbol names (worth more) and paths.
    pub fn find(&self, text: &str) -> Result<Listing> {
        let lower = text.to_lowercase();
        let words: BTreeSet<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).collect();
        let score = |name: &str, path: &str| -> usize {
            let (n, p) = (name.to_lowercase(), path.to_lowercase());
            words.iter().map(|w| if n.contains(w) { 2 } else { usize::from(p.contains(w)) }).sum()
        };
        let mut st = self.c.prepare(
            "SELECT f.path,s.name,s.kind,s.start_line,s.end_line FROM symbols s JOIN files f ON f.id=s.file_id
             WHERE s.kind<>'impl' UNION ALL SELECT path,'','file',1,NULL FROM files",
        )?;
        let mut hits: Vec<(usize, String, String, String, i64, Option<i64>)> = Vec::new();
        let mut q = st.query([])?;
        while let Some(r) = q.next()? {
            let (path, name): (String, String) = (r.get(0)?, r.get(1)?);
            let s = score(&name, &path);
            if s > 0 {
                hits.push((s, path, name, r.get(2)?, r.get(3)?, r.get(4)?));
            }
        }
        // Path-only symbol hits repeat the file's own row.
        hits.retain(|h| h.2.is_empty() || words.iter().any(|w| h.2.to_lowercase().contains(w)));
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.len().cmp(&b.2.len())).then(a.1.cmp(&b.1)));
        let rows = hits
            .into_iter()
            .map(|(_, path, name, kind, a, b)| {
                if name.is_empty() {
                    row(&path, format!("{path} file"), json!({"path": path, "kind": "file"}))
                } else {
                    row(&path, format!("{path}:{} {kind} {name}", span(a, b)), json!({"path": path, "lines": span(a, b), "kind": kind, "name": name}))
                }
            })
            .collect();
        self.finish(rows, vec!["matched words in names and paths, best first; text inside files is not indexed (use Grep)".into()])
    }

    /// Places that mention `name`. The link says how strong the evidence is.
    pub fn refs(&self, name: &str, calls_only: bool) -> Result<Listing> {
        let name = name.rsplit([':', '.']).next().unwrap_or(name);
        let definers: BTreeSet<String> = store::strings(
            self.c,
            "SELECT DISTINCT f.path FROM symbols s JOIN files f ON f.id=s.file_id WHERE s.name=? AND s.kind<>'impl'",
            &[&name],
        )?
        .into_iter()
        .collect();
        let target = self.within.map(|p| self.path(p)).transpose()?;
        if let Some(t) = &target
            && !definers.contains(t)
        {
            return Err(Error::Usage(format!("`{name}` is not declared in {t}")));
        }
        let users = target.as_ref().map(|t| self.users(t)).transpose()?;
        let mut st = self.c.prepare(
            "SELECT f.path,r.line,r.kind,s.name,s.kind,f.kind FROM refs r JOIN files f ON f.id=r.file_id
             LEFT JOIN symbols s ON s.id=r.symbol_id WHERE r.name=? AND (r.kind='call' OR ?) ORDER BY f.path,r.line",
        )?;
        let raw: Vec<(String, i64, String, Option<String>, Option<String>, String)> = st
            .query_map(rusqlite::params![name, !calls_only], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut deps: HashMap<String, Vec<String>> = HashMap::new();
        let mut rows = Vec::new();
        let mut elsewhere = 0;
        for (path, line, kind, sym, _, fk) in raw {
            if let (Some(t), Some(users)) = (&target, &users) {
                // A file with its own declaration of the name uses that one.
                let sees = path == *t || (users.contains(&path) && !definers.contains(&path));
                if !sees {
                    elsewhere += 1;
                    continue;
                }
            }
            if !deps.contains_key(&path) {
                deps.insert(path.clone(), store::strings(self.c, index::DEPENDENCIES, &[&path])?);
            }
            let link = if target.as_ref().is_some_and(|t| *t != path) {
                "imported"
            } else if definers.contains(&path) {
                "same-file"
            } else if deps[&path].iter().any(|d| definers.contains(d)) {
                "imported"
            } else if definers.iter().any(|d| util::dir_of(d) == util::dir_of(&path)) {
                "same-dir"
            } else {
                "name-only"
            };
            let within = sym.as_deref().map(|s| format!(" in {s}")).unwrap_or_default();
            let rank = (link == "name-only", fk == "test");
            rows.push((
                rank,
                row(
                    &path,
                    format!("{path}:{line} {kind}{within} [{link}]"),
                    json!({"path": path, "line": line, "kind": kind, "in": sym, "link": link}),
                ),
            ));
        }
        rows.sort_by_key(|r| r.0);
        let mut notes = vec!["matches are by name (INFERRED); confirm in source".to_string()];
        if definers.is_empty() {
            notes.push(format!("`{name}` is not declared in this repository"));
        } else if target.is_some() {
            notes.push(format!("{elsewhere} other mentions of `{name}` are not linked to that file by imports"));
        } else if definers.len() > 1 {
            notes.push(format!("`{name}` is declared in {} files; add --in <path> for one of them", definers.len()));
        }
        self.finish(rows.into_iter().map(|r| r.1).collect(), notes)
    }

    /// Files that can see declarations of `path`: importers, importers of files
    /// that re-export it and, where the language works that way, its package.
    fn users(&self, path: &str) -> Result<BTreeSet<String>> {
        let mut seen = BTreeSet::new();
        let mut front = vec![path.to_string()];
        while let Some(p) = front.pop() {
            for q in store::strings(self.c, index::DEPENDENTS, &[&p])? {
                let passes_on = util::name_of(&q) == "__init__.py"
                    || !store::strings(
                        self.c,
                        "SELECT i.spec FROM edges e JOIN imports i ON i.id=e.import_id JOIN files s ON s.id=i.file_id
                         JOIN files t ON t.id=e.target_id WHERE s.path=? AND t.path=? AND i.kind='reexport'",
                        &[&q, &p],
                    )?
                    .is_empty();
                if seen.insert(q.clone()) && passes_on {
                    front.push(q);
                }
            }
        }
        if path.ends_with(".go") || path.ends_with(".java") {
            let all = store::strings(self.c, "SELECT path FROM files", &[])?;
            seen.extend(all.into_iter().filter(|f| util::dir_of(f) == util::dir_of(path)));
        }
        seen.remove(path);
        Ok(seen)
    }

    /// In-repository symbols that `term` calls.
    pub fn callees(&self, term: &str) -> Result<Listing> {
        let name = term.rsplit([':', '.']).next().unwrap_or(term);
        let mut st = self.c.prepare(
            "SELECT DISTINCT r.line,r.name,f.path,df.path,d.kind,d.start_line,d.end_line
             FROM symbols s JOIN refs r ON r.symbol_id=s.id JOIN files f ON f.id=s.file_id
             JOIN symbols d ON d.name=r.name AND d.kind NOT IN('impl','constant') JOIN files df ON df.id=d.file_id
             WHERE s.name=?1 AND r.kind='call' AND df.kind<>'test' AND (?2 IS NULL OR f.path=?2)
             ORDER BY f.path,r.line,df.path",
        )?;
        let within = self.within.map(|p| self.path(p)).transpose()?;
        let raw: Vec<(i64, String, String, String, String, i64, Option<i64>)> = st
            .query_map(rusqlite::params![name, within], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut rows = Vec::new();
        for (line, callee, from, path, kind, a, b) in raw {
            let near = from == path
                || util::dir_of(&from) == util::dir_of(&path)
                || store::strings(self.c, index::DEPENDENCIES, &[&from])?.contains(&path);
            let link = if near { "linked" } else { "name-only" };
            rows.push(row(
                &path,
                format!("{from}:{line} -> {path}:{} {kind} {callee} [{link}]", span(a, b)),
                json!({"from": format!("{from}:{line}"), "name": callee, "kind": kind, "path": path, "lines": span(a, b), "link": link}),
            ));
        }
        rows.sort_by_key(|r| r.json["link"] == "name-only");
        self.finish(rows, vec!["targets are matched by name (INFERRED); confirm in source".into()])
    }

    pub fn file(&self, term: &str) -> Result<Listing> {
        let mut st = self.c.prepare(
            "SELECT f.path,f.language,f.lines,f.kind,f.level,f.status,m.path FROM files f JOIN modules m ON m.id=f.module_id
             WHERE f.path LIKE ? ESCAPE '\\' ORDER BY length(f.path),f.path",
        )?;
        let rows = st
            .query_map([like(&term.replace('\\', "/"))], |r| {
                let (path, lang, lines, kind): (String, String, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                let (level, status, module): (String, String, String) = (r.get(4)?, r.get(5)?, r.get(6)?);
                let bad = if status == "ok" { String::new() } else { format!(" {status}") };
                Ok(row(
                    &path,
                    format!("{path} {lang} {kind} {lines} lines {level}{bad}"),
                    json!({"path": path, "language": lang, "kind": kind, "lines": lines, "level": level, "status": status, "module": module}),
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        self.finish(rows, vec![])
    }

    /// An indexed path from user input: exact, or a unique suffix.
    fn path(&self, input: &str) -> Result<String> {
        let norm = input.replace('\\', "/");
        if let Ok(p) = util::contained(self.root, input)
            && !store::strings(self.c, "SELECT path FROM files WHERE path=?", &[&p])?.is_empty()
        {
            return Ok(p);
        }
        let hits = store::strings(self.c, "SELECT path FROM files WHERE path LIKE ? ESCAPE '\\'", &[&like(&norm)])?;
        let hits: Vec<String> = hits.into_iter().filter(|p| p.ends_with(&format!("/{norm}"))).collect();
        match &hits[..] {
            [one] => Ok(one.clone()),
            [] => Err(Error::Other(format!("{input} is not in the index"))),
            many => Err(Error::Usage(format!("{input} is ambiguous: {}", many.iter().take(5).cloned().collect::<Vec<_>>().join(", ")))),
        }
    }

    pub fn outline(&self, path: &str) -> Result<Listing> {
        let path = self.path(path)?;
        let mut st = self.c.prepare(
            "SELECT s.kind,s.name,s.start_line,s.end_line,p.name FROM symbols s JOIN files f ON f.id=s.file_id
             LEFT JOIN symbols p ON p.id=s.parent_id WHERE f.path=? ORDER BY s.start_line,s.id",
        )?;
        let rows = st
            .query_map([&path], |r| {
                let (kind, name, a, b): (String, String, i64, Option<i64>) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                let parent: Option<String> = r.get(4)?;
                let owner = parent.as_ref().map(|p| format!("{p}.")).unwrap_or_default();
                Ok(row(
                    &path,
                    format!("{} {kind} {owner}{name}", span(a, b)),
                    json!({"lines": span(a, b), "kind": kind, "name": name, "parent": parent}),
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        self.finish(rows, vec![path.clone()])
    }

    pub fn deps(&self, path: &str) -> Result<Listing> {
        let path = self.path(path)?;
        let mut st = self.c.prepare(
            "SELECT i.line,i.spec,i.status,t.path FROM imports i JOIN files f ON f.id=i.file_id
             LEFT JOIN edges e ON e.import_id=i.id LEFT JOIN files t ON t.id=e.target_id
             WHERE f.path=? ORDER BY i.status<>'resolved',i.line,t.path",
        )?;
        let rows = st
            .query_map([&path], |r| {
                let (line, spec, status, target): (i64, String, String, Option<String>) =
                    (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                let to = target.as_ref().map_or(format!("[{status}]"), |t| format!("-> {t}"));
                Ok(row(&path, format!("{path}:{line} {spec} {to}"), json!({"line": line, "import": spec, "status": status, "target": target})))
            })?
            .collect::<std::result::Result<_, _>>()?;
        self.finish(rows, vec![])
    }

    /// Files that reach `path` through imports, with their distance.
    fn reach(&self, path: &str, depth: usize) -> Result<BTreeMap<String, usize>> {
        let mut seen = BTreeMap::new();
        let mut front = vec![path.to_string()];
        for d in 1..=depth {
            let mut next = Vec::new();
            for p in front {
                for q in store::strings(self.c, index::DEPENDENTS, &[&p])? {
                    if q != path && !seen.contains_key(&q) {
                        seen.insert(q.clone(), d);
                        next.push(q);
                    }
                }
            }
            front = next;
        }
        Ok(seen)
    }

    pub fn impact(&self, path: &str, depth: usize) -> Result<Listing> {
        let path = self.path(path)?;
        let mut v: Vec<(usize, String)> = self.reach(&path, depth)?.into_iter().map(|(p, d)| (d, p)).collect();
        v.sort();
        let rows = v
            .into_iter()
            .map(|(d, p)| row(&p, format!("{p} (distance {d})"), json!({"path": p, "distance": d})))
            .collect();
        self.finish(rows, vec![format!("files that import {path}, directly or through others (max distance {depth})")])
    }

    pub fn tests(&self, path: &str) -> Result<Listing> {
        let path = self.path(path)?;
        let mut rows: Vec<(usize, Row)> = Vec::new();
        let own = store::strings(
            self.c,
            "SELECT s.name FROM symbols s JOIN files f ON f.id=s.file_id WHERE f.path=? AND s.is_test=1 ORDER BY s.start_line",
            &[&path],
        )?;
        if !own.is_empty() {
            rows.push((0, row(&path, format!("{path} (tests in the same file: {})", own.len()), json!({"path": path, "link": "same-file", "tests": own}))));
        }
        let mut seen = BTreeSet::from([path.clone()]);
        for (p, d) in self.reach(&path, 4)? {
            if crate::parse::file_kind(&p) == "test" {
                rows.push((d, row(&p, format!("{p} (imports it, distance {d})"), json!({"path": p, "link": "imports", "distance": d}))));
                seen.insert(p);
            }
        }
        // Conventional names, for languages where tests need no import.
        let stem = util::name_of(&path).split('.').next().unwrap_or("").to_lowercase();
        for p in store::strings(self.c, "SELECT path FROM files WHERE kind='test' ORDER BY 1", &[])? {
            let t = util::name_of(&p).split('.').next().unwrap_or("").to_lowercase();
            let core = t.trim_start_matches("test_").trim_end_matches("tests").trim_end_matches("test").trim_end_matches('_');
            if core == stem && stem.len() > 1 && seen.insert(p.clone()) {
                rows.push((9, row(&p, format!("{p} (by name, INFERRED)"), json!({"path": p, "link": "name"}))));
            }
        }
        rows.sort_by_key(|r| r.0);
        let notes = if rows.is_empty() { vec![format!("no test found that is linked to {path}")] } else { vec![] };
        self.finish(rows.into_iter().map(|r| r.1).collect(), notes)
    }

    pub fn modules(&self, term: &str) -> Result<Listing> {
        let mut st = self.c.prepare(
            "SELECT m.path,count(*),sum(f.lines) FROM modules m JOIN files f ON f.module_id=m.id
             WHERE m.path LIKE ? ESCAPE '\\' GROUP BY 1 ORDER BY 3 DESC,1",
        )?;
        let raw: Vec<(String, i64, i64)> = st
            .query_map([like(term)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        let mut rows = Vec::new();
        for (i, (m, n, lines)) in raw.into_iter().enumerate() {
            // Rows past the limit are only counted.
            let (d, u) = if i < self.limit {
                (report::module_edges(self.c, &m, false)?, report::module_edges(self.c, &m, true)?)
            } else {
                Default::default()
            };
            let show = |l: &str, v: &[String]| if v.is_empty() { String::new() } else { format!("; {l} {}", v.join(", ")) };
            rows.push(Row {
                path: None,
                text: format!("{m}: {n} files, {lines} lines{}{}", show("depends on", &d), show("used by", &u)),
                json: json!({"module": m, "files": n, "lines": lines, "depends_on": d, "used_by": u}),
            });
        }
        self.finish(rows, vec![])
    }

    pub fn facts(&self, term: &str) -> Result<Listing> {
        let rows = facts::list(self.c, &like(term))?
            .into_iter()
            .map(|f| {
                let at = match (&f.path, f.lines) {
                    (Some(p), Some((a, b))) => format!(" ({p}:{a}-{b})"),
                    (Some(p), None) => format!(" ({p})"),
                    _ => String::new(),
                };
                Ok(Row { path: f.path.clone(), text: format!("#{} {} {}{at}", f.id, f.state, f.statement), json: serde_json::to_value(&f)? })
            })
            .collect::<Result<_>>()?;
        self.finish(rows, vec![])
    }

    /// Map stack-trace or compiler-output locations to indexed symbols.
    pub fn trace(&self, text: &str) -> Result<Listing> {
        let files = store::strings(self.c, "SELECT path FROM files", &[])?;
        let mut rows = Vec::new();
        let (mut seen, mut outside) = (BTreeSet::new(), 0);
        for (raw, line) in frames(text) {
            if !seen.insert((raw.clone(), line)) {
                continue;
            }
            let hits = locate(&files, &raw);
            if hits.is_empty() {
                outside += 1;
            }
            for path in hits.iter().take(3) {
                let mut st = self.c.prepare_cached(
                    "SELECT s.name,s.kind,s.start_line,s.end_line,p.name FROM symbols s JOIN files f ON f.id=s.file_id
                     LEFT JOIN symbols p ON p.id=s.parent_id
                     WHERE f.path=?1 AND s.start_line<=?2 AND (s.end_line>=?2 OR s.end_line IS NULL)
                     ORDER BY s.start_line DESC,s.id DESC LIMIT 1",
                )?;
                let sym = st
                    .query_map(rusqlite::params![path, line], |r| {
                        let (n, k, a, b, p): (String, String, i64, Option<i64>, Option<String>) =
                            (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
                        Ok((format!("{k} {}{n}", p.map(|p| format!("{p}.")).unwrap_or_default()), span(a, b)))
                    })?
                    .next()
                    .transpose()?;
                let amb = if hits.len() > 1 { " [ambiguous path]" } else { "" };
                let within = sym.as_ref().map(|(s, l)| format!(" in {s} ({l})")).unwrap_or_default();
                rows.push(row(
                    path,
                    format!("{path}:{line}{within}{amb}"),
                    json!({"path": path, "line": line, "symbol": sym.as_ref().map(|s| &s.0), "symbol_lines": sym.as_ref().map(|s| &s.1), "ambiguous": hits.len() > 1}),
                ));
            }
        }
        self.finish(rows, vec![format!("{outside} locations are outside the repository")])
    }
}

/// (path, line) pairs in order of appearance.
fn frames(text: &str) -> Vec<(String, i64)> {
    let re = Regex::new(concat!(
        r#"File "([^"\n]+)", line (\d+)"#,                      // Python
        r"|((?:[A-Za-z]:)?[\w@./\\~+$-]+\.[A-Za-z]{1,6})(?::|:line |\()(\d+)", // most others
    ))
    .expect("valid regex");
    re.captures_iter(text)
        .filter_map(|c| {
            let p = c.get(1).or(c.get(3))?.as_str();
            let l = c.get(2).or(c.get(4))?.as_str();
            Some((p.replace('\\', "/"), l.parse().ok()?))
        })
        .collect()
}

/// Indexed files matching a path from another machine, build or working directory.
fn locate(files: &[String], raw: &str) -> Vec<String> {
    let raw = raw.trim_start_matches("./");
    if let Some(f) = files.iter().find(|f| *f == raw) {
        return vec![f.clone()];
    }
    // An absolute path that ends with an indexed one: the longest wins.
    let inside = files.iter().filter(|f| raw.ends_with(&format!("/{f}"))).max_by_key(|f| f.len());
    if let Some(f) = inside {
        return vec![f.clone()];
    }
    if raw.starts_with('/') || raw.contains(":/") {
        return vec![];
    }
    files.iter().filter(|f| f.ends_with(&format!("/{raw}"))).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_common_trace_formats() {
        let t = "  File \"/srv/app/m.py\", line 12, in go\n    at go (C:\\w\\src\\a.ts:3:14)\nthread 'x' panicked at src/lib.rs:7:5:\n\tat com.x.A.run(A.java:9)\n   in D:\\x\\B.cs:line 4\nsrc/b.ts(8,2): error\nsee http://x.io:80";
        let f = frames(t);
        let want = [("/srv/app/m.py", 12), ("C:/w/src/a.ts", 3), ("src/lib.rs", 7), ("A.java", 9), ("D:/x/B.cs", 4), ("src/b.ts", 8)];
        for (p, l) in want {
            assert!(f.contains(&(p.to_string(), l)), "{p}:{l} missing from {f:?}");
        }
    }

    #[test]
    fn locates_foreign_paths() {
        let files: Vec<String> = ["app/m.py", "m.py", "src/x/A.java", "src/y/A.java"].map(String::from).into();
        assert_eq!(locate(&files, "/srv/app/m.py"), ["app/m.py"]);
        assert_eq!(locate(&files, "A.java").len(), 2);
        assert!(locate(&files, "/usr/lib/python3/json.py").is_empty());
    }
}
