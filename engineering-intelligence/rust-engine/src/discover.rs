//! File discovery: gitignore-aware, confined to the root, never follows links.

use crate::error::{Error, Result};
use crate::{DIR, secrets, util};
use ignore::WalkBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

/// Files above this size are fingerprinted but not parsed.
pub const MAX_PARSE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Found {
    pub size: u64,
    pub mtime: i64,
}

#[derive(Default)]
pub struct Discovery {
    pub files: BTreeMap<String, Found>,
    /// path -> reason, for everything policy or the OS kept out.
    pub skipped: BTreeMap<String, String>,
}

/// Never source, in any repository.
const ALWAYS: &[&str] = &[
    ".git", ".hg", ".svn", DIR, "node_modules", "bower_components", "vendor", "__pycache__", ".venv",
    "venv", ".tox", ".mypy_cache", ".pytest_cache", ".ruff_cache", ".gradle", ".next", ".nuxt",
    ".terraform", ".idea", ".vs",
];

/// Usually build output. In a Git repository `.gitignore` already says so, and
/// a committed one is deliberate, so these apply only without Git.
const WITHOUT_GIT: &[&str] = &["target", "dist", "build", "out", "coverage", "obj"];

const BINARY: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "tiff", "psd", "pdf", "zip", "gz", "bz2", "xz",
    "7z", "rar", "tar", "jar", "war", "class", "exe", "dll", "so", "dylib", "a", "o", "lib", "obj",
    "pdb", "wasm", "pyc", "pyd", "whl", "woff", "woff2", "ttf", "otf", "eot", "mp3", "mp4", "mov",
    "avi", "wav", "ogg", "webm", "db", "sqlite", "sqlite3", "parquet", "npy", "npz", "pkl", "pt",
    "pth", "onnx", "safetensors", "h5", "bin", "dat", "docx", "xlsx", "pptx",
];

fn user_rules(root: &Path) -> Result<Gitignore> {
    let file = root.join(DIR).join("exclude");
    let mut b = GitignoreBuilder::new(root);
    if file.is_file()
        && let Some(e) = b.add(&file)
    {
        return Err(Error::Other(format!("bad pattern in {DIR}/exclude: {e}")));
    }
    b.build().map_err(|e| Error::Other(e.to_string()))
}

pub fn discover(root: &Path) -> Result<Discovery> {
    let rules = user_rules(root)?;
    let is_git = root.join(".git").exists();
    let skipped = Arc::new(Mutex::new(BTreeMap::new()));
    let (log, base) = (Arc::clone(&skipped), root.to_path_buf());

    let walker = WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(move |e| {
            if e.depth() == 0 {
                return true;
            }
            let Some(rel) = util::rel(&base, e.path()) else {
                return true; // reported by the main loop
            };
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            let name = util::name_of(&rel);
            let reason = if is_dir && ALWAYS.contains(&name) {
                "dependency-or-tool-dir"
            } else if is_dir && !is_git && WITHOUT_GIT.contains(&name) {
                "build-output-dir"
            } else if rules.matched(e.path(), is_dir).is_ignore() {
                "user-excluded"
            } else {
                return true;
            };
            if name != DIR && name != ".git" {
                log.lock().unwrap().insert(rel, reason.to_string());
            }
            false
        })
        .build();

    let mut out = Discovery::default();
    let mut lost = BTreeMap::new();
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                lost.insert(format!("<walk error: {e}>"), "unreadable".to_string());
                continue;
            }
        };
        let Some(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            continue;
        }
        let Some(rel) = util::rel(root, entry.path()) else {
            lost.insert(entry.path().to_string_lossy().into_owned(), "non-unicode-path".into());
            continue;
        };
        let ext = rel.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
        let reason = if kind.is_symlink() {
            "symlink"
        } else if !kind.is_file() {
            "special-file"
        } else if secrets::path_is_secret(&rel) {
            "secret"
        } else if BINARY.contains(&ext.as_str()) {
            "binary"
        } else {
            match entry.metadata() {
                Ok(m) => {
                    let mtime = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_nanos() as i64);
                    out.files.insert(rel, Found { size: m.len(), mtime });
                    continue;
                }
                Err(_) => "unreadable",
            }
        };
        lost.insert(rel, reason.to_string());
    }
    out.skipped = std::mem::take(&mut skipped.lock().unwrap());
    out.skipped.extend(lost);
    Ok(out)
}

pub enum Content {
    /// Text small enough to parse, with its fingerprint.
    Text(Vec<u8>, String),
    /// Text that is only fingerprinted.
    Large(String),
    Skip(&'static str),
}

/// Read and fingerprint one file, applying the content-based exclusions.
pub fn read(abs: &Path) -> Content {
    let Ok(mut f) = File::open(abs) else {
        return Content::Skip("unreadable");
    };
    let size = f.metadata().map_or(0, |m| m.len());
    let mut head = Vec::new();
    if (&mut f).take(MAX_PARSE_BYTES + 1).read_to_end(&mut head).is_err() {
        return Content::Skip("unreadable");
    }
    if head[..head.len().min(8192)].contains(&0) {
        return Content::Skip("binary");
    }
    if secrets::content_is_secret(&head) {
        return Content::Skip("secret");
    }
    let mut h = blake3::Hasher::new();
    h.update(&head);
    if head.len() as u64 <= MAX_PARSE_BYTES && size <= MAX_PARSE_BYTES {
        return Content::Text(head, h.finalize().to_hex().to_string());
    }
    match h.update_reader(f) {
        Ok(h) => Content::Large(h.finalize().to_hex().to_string()),
        Err(_) => Content::Skip("unreadable"),
    }
}

pub fn fingerprint(abs: &Path) -> std::result::Result<String, &'static str> {
    match read(abs) {
        Content::Text(_, h) | Content::Large(h) => Ok(h),
        Content::Skip(r) => Err(r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_follow_content() {
        let d = std::env::temp_dir().join(format!("ei-fp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "one").unwrap();
        assert_eq!(fingerprint(&a).unwrap(), blake3::hash(b"one").to_hex().to_string());
        assert_eq!(fingerprint(&a), fingerprint(&b));
        let big = vec![b'x'; MAX_PARSE_BYTES as usize + 10];
        std::fs::write(&a, &big).unwrap();
        assert!(matches!(read(&a), Content::Large(h) if h == blake3::hash(&big).to_hex().to_string()));
        std::fs::write(&b, [1, 0, 2]).unwrap();
        assert_eq!(fingerprint(&b), Err("binary"));
        assert_eq!(fingerprint(&d.join("missing")), Err("unreadable"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
