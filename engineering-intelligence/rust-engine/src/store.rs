//! SQLite storage: opening, schema versioning, integrity and recovery.

use crate::error::{Error, Result};
use crate::{DIR, util};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE metadata(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE modules(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE);
CREATE TABLE files(
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL UNIQUE,
  language TEXT NOT NULL,
  kind TEXT NOT NULL,
  module_id INTEGER NOT NULL REFERENCES modules(id),
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  hash TEXT NOT NULL,
  lines INTEGER NOT NULL,
  level TEXT NOT NULL,
  status TEXT NOT NULL,
  indexed_at INTEGER NOT NULL);
CREATE INDEX files_module ON files(module_id);
CREATE TABLE symbols(
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  parent_id INTEGER REFERENCES symbols(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  start_line INTEGER NOT NULL,
  end_line INTEGER,
  is_test INTEGER NOT NULL);
CREATE INDEX symbols_name ON symbols(name);
CREATE INDEX symbols_file ON symbols(file_id);
CREATE INDEX symbols_parent ON symbols(parent_id);
CREATE TABLE refs(
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  symbol_id INTEGER REFERENCES symbols(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  line INTEGER NOT NULL);
CREATE INDEX refs_name ON refs(name);
CREATE INDEX refs_file ON refs(file_id);
CREATE INDEX refs_symbol ON refs(symbol_id);
CREATE TABLE imports(
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  spec TEXT NOT NULL,
  kind TEXT NOT NULL,
  line INTEGER NOT NULL,
  status TEXT NOT NULL);
CREATE INDEX imports_file ON imports(file_id);
CREATE TABLE edges(
  import_id INTEGER NOT NULL REFERENCES imports(id) ON DELETE CASCADE,
  target_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  PRIMARY KEY(import_id, target_id)) WITHOUT ROWID;
CREATE INDEX edges_target ON edges(target_id);
CREATE TABLE facts(
  id INTEGER PRIMARY KEY,
  statement TEXT NOT NULL,
  state TEXT NOT NULL,
  path TEXT,
  start_line INTEGER,
  end_line INTEGER,
  source_hash TEXT,
  verified_at INTEGER NOT NULL);
CREATE TABLE skipped(path TEXT PRIMARY KEY, reason TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE index_runs(
  id INTEGER PRIMARY KEY,
  mode TEXT NOT NULL,
  state TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  duration_ms INTEGER,
  parsed INTEGER,
  bytes_read INTEGER);
";

pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

pub fn db_path(root: &Path) -> PathBuf {
    dir(root).join("index.db")
}

/// Refuse to write through a link that would place the index somewhere else.
pub fn check_dir(root: &Path) -> Result<()> {
    match std::fs::symlink_metadata(dir(root)) {
        Ok(m) if m.file_type().is_symlink() => {
            Err(Error::Other(format!("{DIR} is a symlink; refusing to use it")))
        }
        Ok(m) if !m.is_dir() => Err(Error::Other(format!("{DIR} exists but is not a directory"))),
        _ => Ok(()),
    }
}

fn configure(c: &Connection) -> Result<()> {
    c.busy_timeout(Duration::from_secs(5))?;
    c.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

pub fn exists(root: &Path) -> bool {
    db_path(root).is_file()
}

/// Open an existing index that this version can use.
pub fn open(root: &Path) -> Result<Connection> {
    let c = open_any(root)?;
    let v = version(&c)?;
    if v == SCHEMA_VERSION {
        return Ok(c);
    }
    Err(Error::Incompatible(if v > SCHEMA_VERSION {
        format!("index schema {v} is newer than this engine supports ({SCHEMA_VERSION}); update the plugin")
    } else {
        format!("index schema {v} is outdated (current {SCHEMA_VERSION}); run `engineering-intelligence index` to migrate it")
    }))
}

fn open_any(root: &Path) -> Result<Connection> {
    check_dir(root)?;
    if !exists(root) {
        return Err(Error::Missing);
    }
    let c = Connection::open_with_flags(db_path(root), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    configure(&c)?;
    Ok(c)
}

pub fn version(c: &Connection) -> Result<i64> {
    let has: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='metadata')",
        [],
        |r| r.get(0),
    )?;
    if !has {
        return Err(Error::Corrupt("not an engineering-intelligence database".into()));
    }
    Ok(meta(c, "schema_version")?.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Create an empty database. Fails if one is already there.
pub fn create(root: &Path) -> Result<Connection> {
    check_dir(root)?;
    std::fs::create_dir_all(dir(root))?;
    if exists(root) {
        return Err(Error::Other("an index already exists".into()));
    }
    let mut c = Connection::open(db_path(root))?;
    configure(&c)?;
    let tx = c.transaction()?;
    tx.execute_batch(SCHEMA)?;
    set_meta(&tx, "schema_version", &SCHEMA_VERSION.to_string())?;
    set_meta(&tx, "indexer_version", crate::VERSION)?;
    set_meta(&tx, "created_at", &util::now().to_string())?;
    tx.commit()?;
    Ok(c)
}

pub struct Opened {
    pub conn: Connection,
    /// Set when an old or damaged database was moved aside.
    pub note: Option<String>,
}

/// Open for indexing: create when missing, migrate when old and, only when the
/// caller asked for a rebuild, replace a damaged database.
///
/// Everything except facts can be derived from the repository, so migration and
/// recovery both keep the old file, copy its facts and let the caller re-index.
pub fn open_for_index(root: &Path, rebuild: bool) -> Result<Opened> {
    match open_any(root) {
        Err(Error::Missing) => Ok(Opened { conn: create(root)?, note: None }),
        Err(e @ Error::Corrupt(_)) if rebuild => replace(root, "corrupt", &e.to_string()),
        Err(e) => Err(e),
        Ok(c) => {
            let v = match version(&c) {
                Ok(v) => v,
                Err(e @ Error::Corrupt(_)) if rebuild => {
                    drop(c);
                    return replace(root, "corrupt", &e.to_string());
                }
                Err(e) => return Err(e),
            };
            if v > SCHEMA_VERSION {
                return Err(open(root).err().unwrap_or(Error::Missing));
            }
            if v < SCHEMA_VERSION {
                drop(c);
                return replace(root, &format!("schema{v}"), "outdated schema");
            }
            if rebuild && !integrity(&c)?.is_empty() {
                drop(c);
                return replace(root, "corrupt", "integrity check failed");
            }
            Ok(Opened { conn: c, note: None })
        }
    }
}

type FactRow = (String, String, Option<String>, Option<i64>, Option<i64>, Option<String>, i64);

fn read_facts(path: &Path) -> Result<Vec<FactRow>> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut s = c.prepare(
        "SELECT statement,state,path,start_line,end_line,source_hash,verified_at FROM facts ORDER BY id",
    )?;
    let rows = s.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
    })?;
    // Keep whatever is readable from a damaged table.
    Ok(rows.map_while(std::result::Result::ok).collect())
}

fn replace(root: &Path, tag: &str, why: &str) -> Result<Opened> {
    let old = db_path(root);
    let mut kept = dir(root).join(format!("index.db.{tag}-{}", util::now()));
    let mut n = 1;
    while kept.exists() {
        kept = dir(root).join(format!("index.db.{tag}-{}-{n}", util::now()));
        n += 1;
    }
    std::fs::rename(&old, &kept)?;
    let facts = read_facts(&kept);
    let conn = create(root)?;
    let saved = match &facts {
        Ok(f) => {
            for x in f {
                conn.execute(
                    "INSERT INTO facts(statement,state,path,start_line,end_line,source_hash,verified_at)
                     VALUES(?,?,?,?,?,?,?)",
                    params![x.0, x.1, x.2, x.3, x.4, x.5, x.6],
                )?;
            }
            format!("{} facts carried over", f.len())
        }
        Err(_) => "facts could not be read".to_string(),
    };
    let name = kept.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Opened {
        conn,
        note: Some(format!("previous database kept as {DIR}/{name} ({why}); {saved}")),
    })
}

pub fn meta(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.prepare_cached("SELECT value FROM metadata WHERE key=?")?
        .query_row([key], |r| r.get(0))
        .optional()?)
}

pub fn set_meta(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.prepare_cached("INSERT INTO metadata VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value")?
        .execute([key, value])?;
    Ok(())
}

/// Problems found by SQLite itself; empty means healthy.
pub fn integrity(c: &Connection) -> Result<Vec<String>> {
    let mut out: Vec<String> = c
        .prepare("PRAGMA integrity_check(20)")?
        .query_map([], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    out.retain(|l| l != "ok");
    let broken = c.prepare("PRAGMA foreign_key_check")?.query_map([], |_| Ok(()))?.count();
    if broken > 0 {
        out.push(format!("{broken} broken foreign keys"));
    }
    Ok(out)
}

pub fn count(c: &Connection, sql: &str) -> Result<i64> {
    Ok(c.query_row(sql, [], |r| r.get(0))?)
}

/// Run a query whose rows are all text columns.
pub fn strings(c: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<String>> {
    let mut s = c.prepare_cached(sql)?;
    let v = s.query_map(args, |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    Ok(v)
}
