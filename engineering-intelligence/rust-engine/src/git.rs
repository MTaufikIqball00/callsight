//! Read-only Git access through the CLI. Every call degrades to `None` when Git
//! or the repository is absent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        // A repository's own config can name a program to run as fsmonitor.
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=off"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

fn line(dir: &Path, args: &[&str]) -> Option<String> {
    let s = String::from_utf8(git(dir, args)?).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub fn version() -> Option<String> {
    line(Path::new("."), &["--version"])
}

pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    line(dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

pub fn head(dir: &Path) -> Option<String> {
    line(dir, &["rev-parse", "--verify", "HEAD"])
}

pub fn branch(dir: &Path) -> Option<String> {
    line(dir, &["symbolic-ref", "--short", "-q", "HEAD"])
}

/// Number of uncommitted entries (staged, unstaged and untracked), leaving out
/// the index's own directory.
pub fn uncommitted(dir: &Path) -> Option<usize> {
    let out = git(dir, &["status", "--porcelain=v1", "--untracked-files=all", "--no-renames"])?;
    let text = String::from_utf8_lossy(&out);
    Some(text.lines().filter(|l| !l.contains(crate::DIR)).count())
}
