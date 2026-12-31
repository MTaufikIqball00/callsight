use crate::error::{Error, Result};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Unix seconds to `YYYY-MM-DDTHH:MM:SSZ` (Hinnant's civil-from-days).
pub fn iso(ts: i64) -> String {
    let (days, secs) = (ts.div_euclid(86_400), ts.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// Repository-relative path with forward slashes; `None` if outside the root
/// or not valid Unicode.
pub fn rel(root: &Path, abs: &Path) -> Option<String> {
    Some(abs.strip_prefix(root).ok()?.to_str()?.replace('\\', "/"))
}

/// Turn a user-supplied path into a repository-relative one, rejecting anything
/// that escapes the root (including through symlinks).
pub fn contained(root: &Path, input: &str) -> Result<String> {
    let outside = || Error::Usage(format!("path is outside the repository: {input}"));
    let given = Path::new(input);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        root.join(given)
    };
    let mut clean = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                if !clean.pop() {
                    return Err(outside());
                }
            }
            Component::CurDir => {}
            other => clean.push(other),
        }
    }
    if let Ok(real) = canonical(&clean)
        && !real.starts_with(canonical(root)?)
    {
        return Err(outside());
    }
    if let Some(r) = rel(root, &clean) {
        return Ok(r);
    }
    // Same location spelled differently (drive-letter case, 8.3 names).
    canonical(&clean)
        .ok()
        .and_then(|p| rel(&canonical(root).ok()?, &p))
        .ok_or_else(outside)
}

/// `fs::canonicalize` without the Windows `\\?\` prefix.
pub fn canonical(p: &Path) -> Result<PathBuf> {
    let c = std::fs::canonicalize(p)?;
    if let Some(s) = c.to_str()
        && let Some(stripped) = s.strip_prefix(r"\\?\")
        && !stripped.starts_with("UNC\\")
    {
        return Ok(PathBuf::from(stripped));
    }
    Ok(c)
}

pub fn dir_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

pub fn name_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |i| &path[i + 1..])
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Resolve `.` and `..` in a relative path; `None` if it climbs above the root.
pub fn normalize(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_timestamps() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_798_675_199), "2026-12-30T23:59:59Z");
    }

    #[test]
    fn normalizes_and_blocks_escape() {
        assert_eq!(normalize("a/./b/../c").as_deref(), Some("a/c"));
        assert_eq!(normalize("a/../../c"), None);
    }

    #[test]
    fn contained_rejects_traversal() {
        let root = canonical(&std::env::temp_dir()).unwrap();
        assert!(contained(&root, "../x").is_err());
        assert!(contained(&root, "a/../../x").is_err());
        assert_eq!(contained(&root, "a/../b.rs").unwrap(), "b.rs");
    }
}
