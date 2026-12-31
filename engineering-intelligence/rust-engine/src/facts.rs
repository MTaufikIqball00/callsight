//! Facts: short statements tied to evidence in the source. A fact goes stale as
//! soon as the text it cites changes.

use crate::error::{Error, Result};
use crate::{discover, secrets, util};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::path::Path;

pub const STATES: &[&str] = &["VERIFIED", "INFERRED", "UNKNOWN", "NOT_TESTED", "BLOCKED", "STALE"];

#[derive(Serialize, Debug)]
pub struct Fact {
    pub id: i64,
    pub state: String,
    pub statement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<(i64, i64)>,
    pub verified_at: String,
}

fn hash_lines(lines: &[&str]) -> String {
    blake3::hash(lines.join("\n").as_bytes()).to_hex().to_string()
}

fn read(root: &Path, path: &str) -> Option<String> {
    match discover::read(&root.join(path)) {
        discover::Content::Text(b, _) => Some(String::from_utf8_lossy(&b).into_owned()),
        _ => None,
    }
}

fn evidence_hash(root: &Path, path: &str, range: Option<(i64, i64)>) -> Result<String> {
    let text = read(root, path).ok_or_else(|| Error::Other(format!("cannot read evidence file {path}")))?;
    let lines: Vec<&str> = text.lines().collect();
    match range {
        None => Ok(hash_lines(&lines)),
        Some((a, b)) if a >= 1 && a <= b && b as usize <= lines.len() => {
            Ok(hash_lines(&lines[a as usize - 1..b as usize]))
        }
        Some((a, b)) => Err(Error::Usage(format!("lines {a}-{b} are outside {path} ({} lines)", lines.len()))),
    }
}

pub fn add(
    c: &Connection,
    root: &Path,
    statement: &str,
    state: &str,
    path: Option<&str>,
    range: Option<(i64, i64)>,
) -> Result<i64> {
    let statement = statement.split_whitespace().collect::<Vec<_>>().join(" ");
    if statement.is_empty() || statement.chars().count() > 500 {
        return Err(Error::Usage("a fact must be 1 to 500 characters".into()));
    }
    if !STATES.contains(&state) || state == "STALE" {
        return Err(Error::Usage(format!("state must be one of {}", STATES[..5].join(", "))));
    }
    if secrets::text_has_secret(&statement) {
        return Err(Error::Other("refused: the statement looks like it contains a secret".into()));
    }
    if state == "VERIFIED" && path.is_none() {
        return Err(Error::Usage("a VERIFIED fact needs --path (and ideally --lines) as evidence".into()));
    }
    let (path, hash) = match path {
        None => (None, None),
        Some(p) => {
            let p = util::contained(root, p)?;
            let indexed: bool =
                c.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE path=?)", [&p], |r| r.get(0))?;
            if !indexed {
                return Err(Error::Other(format!("{p} is not an indexed file; run refresh, or cite another file")));
            }
            let h = evidence_hash(root, &p, range)?;
            (Some(p), Some(h))
        }
    };
    c.execute(
        "INSERT INTO facts(statement,state,path,start_line,end_line,source_hash,verified_at) VALUES(?,?,?,?,?,?,?)",
        params![statement, state, path, range.map(|r| r.0), range.map(|r| r.1), hash, util::now()],
    )?;
    Ok(c.last_insert_rowid())
}

/// Re-confirm a fact after someone has looked at the source again.
pub fn verify(c: &Connection, root: &Path, id: i64, range: Option<(i64, i64)>) -> Result<()> {
    let row: Option<(Option<String>, Option<i64>, Option<i64>)> = c
        .query_row("SELECT path,start_line,end_line FROM facts WHERE id=?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let Some((Some(path), a, b)) = row else {
        return Err(Error::Usage(format!("no fact {id} with an evidence path")));
    };
    let range = range.or(a.zip(b));
    let hash = evidence_hash(root, &path, range)?;
    c.execute(
        "UPDATE facts SET state='VERIFIED',start_line=?,end_line=?,source_hash=?,verified_at=? WHERE id=?",
        params![range.map(|r| r.0), range.map(|r| r.1), hash, util::now(), id],
    )?;
    Ok(())
}

pub fn remove(c: &Connection, id: i64) -> Result<bool> {
    Ok(c.execute("DELETE FROM facts WHERE id=?", [id])? > 0)
}

pub fn list(c: &Connection, like: &str) -> Result<Vec<Fact>> {
    let mut s = c.prepare(
        "SELECT id,state,statement,path,start_line,end_line,verified_at FROM facts
         WHERE statement LIKE ?1 ESCAPE '\\' OR path LIKE ?1 ESCAPE '\\' ORDER BY state='STALE', id",
    )?;
    let v = s
        .query_map([like], |r| {
            Ok(Fact {
                id: r.get(0)?,
                state: r.get(1)?,
                statement: r.get(2)?,
                path: r.get(3)?,
                lines: r.get::<_, Option<i64>>(4)?.zip(r.get(5)?),
                verified_at: util::iso(r.get(6)?),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

/// Re-check facts that cite `path`. Cited text that merely moved is followed
/// when it still occurs exactly once; otherwise the fact becomes STALE.
pub fn recheck(c: &Connection, root: &Path, path: &str) -> Result<usize> {
    let mut s = c.prepare_cached(
        "SELECT id,start_line,end_line,source_hash FROM facts WHERE path=? AND state<>'STALE'",
    )?;
    let rows: Vec<(i64, Option<i64>, Option<i64>, Option<String>)> = s
        .query_map([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<std::result::Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(0);
    }
    let text = read(root, path);
    let lines: Vec<&str> = text.as_deref().map(|t| t.lines().collect()).unwrap_or_default();
    let mut stale = 0;
    for (id, a, b, hash) in rows {
        let hash = hash.unwrap_or_default();
        let ok = match a.zip(b) {
            None => text.is_some() && hash_lines(&lines) == hash,
            Some((a, b)) => {
                let n = (b - a + 1) as usize;
                let at = a as usize - 1;
                if lines.get(at..at + n).is_some_and(|w| hash_lines(w) == hash) {
                    true
                } else {
                    let hits: Vec<usize> =
                        lines.windows(n).enumerate().filter(|(_, w)| hash_lines(w) == hash).map(|(i, _)| i).collect();
                    if let [i] = hits[..] {
                        c.execute(
                            "UPDATE facts SET start_line=?,end_line=? WHERE id=?",
                            params![i as i64 + 1, (i + n) as i64, id],
                        )?;
                        true
                    } else {
                        false
                    }
                }
            }
        };
        if !ok {
            c.execute("UPDATE facts SET state='STALE' WHERE id=?", [id])?;
            stale += 1;
        }
    }
    Ok(stale)
}
