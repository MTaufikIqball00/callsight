//! Compact Markdown summaries and the portable manifest.

use crate::error::Result;
use crate::project::{Detected, Profile};
use crate::{DIR, facts, parse, store, util};
use rusqlite::Connection;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

const MAX_MODULES: usize = 40;
const START: &str = "<!-- ei:generated:start -->";
const END: &str = "<!-- ei:generated:end -->";

pub const DECISIONS_TEMPLATE: &str = "# Engineering decisions

Written by people or by Claude with evidence; the engine never edits this file.
Record documented intent only. Behaviour inferred from code belongs in a fact
(`engineering-intelligence fact add --state INFERRED ...`).

<!-- Template:
## YYYY-MM-DD: Title
- Decision:
- Context:
- Reason:
- Alternatives evaluated:
- Impact:
- Evidence (path:lines, commit or document):
-->
";

const ARCHITECTURE_TEMPLATE: &str = "# Architecture

Notes outside the generated block are kept across refreshes. Give each statement
a state (VERIFIED, INFERRED, UNKNOWN) and a source path.

Not determined by the engine: system boundaries, data flow, authentication,
deployment model.
";

/// Replace a file through a temporary sibling, and only when it changed.
fn write(path: &Path, body: &str) -> Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == body) {
        return Ok(());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn profile(c: &Connection) -> Result<Profile> {
    Ok(store::meta(c, "profile")?.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default())
}

type Groups = BTreeMap<String, Vec<String>>;

/// First column -> values of the second, in one pass over the table.
fn groups(c: &Connection, sql: &str) -> Result<Groups> {
    let mut out = Groups::new();
    let mut s = c.prepare(sql)?;
    let mut rows = s.query([])?;
    while let Some(r) = rows.next()? {
        out.entry(r.get(0)?).or_default().push(r.get(1)?);
    }
    Ok(out)
}

/// Per-module data shared by the summaries. Collected with whole-table queries:
/// asking per module is far too slow on repositories with many modules.
struct Overview {
    depends: Groups,
    used_by: Groups,
    tests: Groups,
}

fn overview(c: &Connection) -> Result<Overview> {
    let depends = groups(
        c,
        "SELECT DISTINCT ms.path,mt.path FROM edges e JOIN imports i ON i.id=e.import_id
         JOIN files s ON s.id=i.file_id JOIN files t ON t.id=e.target_id
         JOIN modules ms ON ms.id=s.module_id JOIN modules mt ON mt.id=t.module_id
         WHERE ms.id<>mt.id ORDER BY 1,2",
    )?;
    let mut used_by = Groups::new();
    for (m, ds) in &depends {
        for d in ds {
            used_by.entry(d.clone()).or_default().push(m.clone());
        }
    }
    let tests = groups(
        c,
        "SELECT m.path,s.path FROM edges e JOIN imports i ON i.id=e.import_id JOIN files s ON s.id=i.file_id
           JOIN files t ON t.id=e.target_id JOIN modules m ON m.id=t.module_id WHERE s.kind='test'
         UNION SELECT m.path,f.path FROM symbols y JOIN files f ON f.id=y.file_id JOIN modules m ON m.id=f.module_id
           WHERE y.is_test=1 ORDER BY 1,2",
    )?;
    Ok(Overview { depends, used_by, tests })
}

pub fn present(root: &Path) -> bool {
    ["INDEX.md", "MODULE_MAP.md", "TEST_MAP.md", "manifest.json"].iter().all(|f| store::dir(root).join(f).is_file())
}

pub fn write_all(root: &Path, c: &Connection) -> Result<()> {
    let d = store::dir(root);
    let o = overview(c)?;
    write(&d.join("INDEX.md"), &index_md(c)?)?;
    write(&d.join("MODULE_MAP.md"), &module_md(c, &o)?)?;
    write(&d.join("TEST_MAP.md"), &test_md(c, &o)?)?;
    let arch = d.join("ARCHITECTURE.md");
    let old = std::fs::read_to_string(&arch).unwrap_or_else(|_| format!("{ARCHITECTURE_TEMPLATE}\n{START}\n{END}\n"));
    // If someone removed the markers, the file is theirs.
    if let (Some(a), Some(b)) = (old.find(START), old.find(END))
        && a < b
    {
        let body = format!("{}{START}\n{}{}", &old[..a], architecture_block(c, &o)?, &old[b..]);
        write(&arch, &body)?;
    }
    write(&d.join("manifest.json"), &format!("{}\n", serde_json::to_string_pretty(&manifest(c)?)?))
}

pub fn manifest(c: &Connection) -> Result<serde_json::Value> {
    let last = store::meta(c, "last_success")?.and_then(|v| v.parse().ok()).map(util::iso);
    Ok(json!({
        "schema_version": store::SCHEMA_VERSION,
        "indexer_version": store::meta(c, "indexer_version")?,
        "last_indexed": last,
        "git_revision": store::meta(c, "git_head")?.filter(|s| !s.is_empty()),
        "git_branch": store::meta(c, "git_branch")?.filter(|s| !s.is_empty()),
        "files": store::count(c, "SELECT count(*) FROM files")?,
        "symbols": store::count(c, "SELECT count(*) FROM symbols")?,
        "profile": profile(c)?,
    }))
}

/// (language, files, lines) for code only, largest first.
pub fn languages(c: &Connection) -> Result<Vec<(String, i64, i64)>> {
    let v = c
        .prepare(
            "SELECT language,count(*),sum(lines) FROM files
             WHERE language NOT IN('text','config','other') AND kind<>'generated' GROUP BY 1 ORDER BY 3 DESC, 1",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

fn section(o: &mut String, title: &str, items: &[Detected]) {
    if items.is_empty() {
        let _ = writeln!(o, "- {title}: none detected");
        return;
    }
    let list: Vec<String> = items
        .iter()
        .take(12)
        .map(|d| if d.name == d.evidence { format!("`{}`", d.name) } else { format!("{} (`{}`)", d.name, d.evidence) })
        .collect();
    let more = if items.len() > 12 { format!(", +{} more", items.len() - 12) } else { String::new() };
    let _ = writeln!(o, "- {title}: {}{more}", list.join(", "));
}

fn index_md(c: &Connection) -> Result<String> {
    let p = profile(c)?;
    let m = manifest(c)?;
    let mut o = String::from("# Project index\n\nGenerated; do not edit. Freshness is not recorded here: check it with `engineering-intelligence status`.\n\n");
    let rev = m["git_revision"].as_str().map_or("none (not a Git repository or no commits)", |r| &r[..r.len().min(12)]);
    let _ = writeln!(o, "- Project: {}", p.name);
    let _ = writeln!(o, "- Indexed: {} at revision {rev}", m["last_indexed"].as_str().unwrap_or("never"));
    let _ = writeln!(o, "- Size: {} files, {} symbols", m["files"], m["symbols"]);
    let langs: Vec<String> = languages(c)?
        .iter()
        .map(|(l, n, lines)| format!("{l} {n} files/{lines} lines ({})", parse::level(l).as_str()))
        .collect();
    let _ = writeln!(o, "- Languages: {}", if langs.is_empty() { "none detected".into() } else { langs.join(", ") });
    o.push_str("\n## Detected from manifests\n\n");
    section(&mut o, "Build", &p.build);
    section(&mut o, "Frameworks", &p.frameworks);
    section(&mut o, "Databases", &p.databases);
    section(&mut o, "Integrations", &p.integrations);
    section(&mut o, "Entry points", &p.entry_points);
    section(&mut o, "Test commands (detected, NOT_TESTED)", &p.test_commands);
    o.push_str("\n## Main modules\n\n");
    let mods: Vec<(String, i64, i64)> = c
        .prepare(
            "SELECT m.path,count(*),sum(f.lines) FROM modules m JOIN files f ON f.module_id=m.id
             WHERE f.kind='source' GROUP BY 1 ORDER BY 3 DESC,1 LIMIT 15",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    for (path, n, lines) in mods {
        let _ = writeln!(o, "- `{path}`: {n} files, {lines} lines");
    }
    o.push_str("\n## Details\n\n[Modules](MODULE_MAP.md) | [Tests](TEST_MAP.md) | [Architecture](ARCHITECTURE.md) | [Decisions](DECISIONS.md)\n");
    Ok(o)
}

/// module -> modules it imports from.
pub fn module_edges(c: &Connection, path: &str, reverse: bool) -> Result<Vec<String>> {
    let (a, b) = if reverse { ("t", "s") } else { ("s", "t") };
    store::strings(
        c,
        &format!(
            "SELECT DISTINCT m{b}.path FROM edges e JOIN imports i ON i.id=e.import_id
             JOIN files s ON s.id=i.file_id JOIN files t ON t.id=e.target_id
             JOIN modules ms ON ms.id=s.module_id JOIN modules mt ON mt.id=t.module_id
             WHERE m{a}.path=? AND ms.id<>mt.id ORDER BY 1"
        ),
        &[&path],
    )
}

fn ticks(v: &[String], cap: usize) -> String {
    let mut s = v.iter().take(cap).map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
    if v.len() > cap {
        let _ = write!(s, ", +{} more", v.len() - cap);
    }
    s
}

fn module_md(c: &Connection, ov: &Overview) -> Result<String> {
    let mods = store::strings(
        c,
        "SELECT m.path FROM modules m JOIN files f ON f.module_id=m.id WHERE f.kind='source'
         GROUP BY 1 ORDER BY sum(f.lines) DESC,1",
        &[],
    )?;
    let syms = groups(
        c,
        "WITH uses AS (SELECT name,count(*) n FROM refs GROUP BY name),
              tops AS (SELECT DISTINCT m.path module,s.name name FROM symbols s JOIN files f ON f.id=s.file_id
                       JOIN modules m ON m.id=f.module_id WHERE f.kind='source' AND s.parent_id IS NULL
                       AND s.kind NOT IN('impl','module') AND s.is_test=0),
              ranked AS (SELECT module,tops.name name,row_number() OVER (PARTITION BY module ORDER BY COALESCE(n,0) DESC,tops.name) k
                         FROM tops LEFT JOIN uses ON uses.name=tops.name)
         SELECT module,name FROM ranked WHERE k<=12 ORDER BY module,k",
    )?;
    let mut o = String::from(
        "# Module map\n\nGenerated; do not edit. A module is a directory-level grouping. Dependencies come from resolved\nimports only. Responsibilities are not inferred; record them as facts.\n",
    );
    for m in mods.iter().take(MAX_MODULES) {
        let _ = writeln!(o, "\n## {m}\n");
        let none = Vec::new();
        for (label, v) in [
            ("Most referenced symbols", syms.get(m)),
            ("Depends on", ov.depends.get(m)),
            ("Used by", ov.used_by.get(m)),
            ("Tests", ov.tests.get(m)),
        ] {
            let v = v.unwrap_or(&none);
            if !v.is_empty() {
                let _ = writeln!(o, "- {label}: {}", ticks(v, 12));
            }
        }
    }
    if mods.len() > MAX_MODULES {
        let _ = writeln!(o, "\n{} smaller modules omitted; use `engineering-intelligence map`.", mods.len() - MAX_MODULES);
    }
    Ok(o)
}

fn test_md(c: &Connection, ov: &Overview) -> Result<String> {
    let p = profile(c)?;
    let mut o = String::from("# Test map\n\nGenerated; do not edit. Links come from imports and in-file tests. Coverage is UNKNOWN: no coverage tool\nis run by the engine. Pass/fail status is not recorded here.\n\n");
    section(&mut o, "Test commands (detected, NOT_TESTED)", &p.test_commands);
    let n = store::count(c, "SELECT count(*) FROM symbols WHERE is_test=1")?;
    let files = store::strings(c, "SELECT path FROM files WHERE kind='test' ORDER BY 1", &[])?;
    let _ = writeln!(o, "- Test files: {}, test cases found by the parser: {n}", files.len());
    o.push_str("\n## Module to tests\n\n");
    let mods = store::strings(
        c,
        "SELECT m.path FROM modules m JOIN files f ON f.module_id=m.id
         WHERE f.kind='source' AND f.level IN('PARTIAL_AST','SYMBOL_SEARCH') GROUP BY 1 ORDER BY sum(f.lines) DESC,1",
        &[],
    )?;
    let mut none = Vec::new();
    for m in mods.iter().take(MAX_MODULES) {
        match ov.tests.get(m) {
            Some(t) => {
                let _ = writeln!(o, "- `{m}`: {}", ticks(t, 8));
            }
            None => none.push(m.clone()),
        }
    }
    if !none.is_empty() {
        let _ = writeln!(o, "\nNo directly linked tests (INFERRED, tests may reach them indirectly): {}", ticks(&none, 40));
    }
    Ok(o)
}

fn architecture_block(c: &Connection, ov: &Overview) -> Result<String> {
    let mut o = String::from("## Module dependencies (from resolved imports)\n\n");
    for (m, d) in ov.depends.iter().take(MAX_MODULES) {
        let _ = writeln!(o, "- `{m}` -> {}", ticks(d, 12));
    }
    if ov.depends.is_empty() {
        o.push_str("None resolved.\n");
    } else if ov.depends.len() > MAX_MODULES {
        let _ = writeln!(o, "\n{} more modules; use `engineering-intelligence map`.", ov.depends.len() - MAX_MODULES);
    }
    o.push_str("\n## Recorded facts\n\n");
    let facts = facts::list(c, "%")?;
    if facts.is_empty() {
        let _ = writeln!(o, "None yet. Add with `engineering-intelligence fact add`. See {DIR}/DECISIONS.md for decisions.");
    }
    for f in facts {
        let at = match (&f.path, f.lines) {
            (Some(p), Some((a, b))) => format!(" (`{p}:{a}-{b}`)"),
            (Some(p), None) => format!(" (`{p}`)"),
            _ => String::new(),
        };
        let _ = writeln!(o, "- {} #{}: {}{at}", f.state, f.id, f.statement);
    }
    Ok(o)
}
