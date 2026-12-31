//! Conservative rules for files that must never be read into the index.

use crate::util::name_of;
use regex::Regex;
use std::sync::LazyLock;

/// Extensions of programming languages. A source file called `secrets.py` is
/// code about secrets, and the index keeps only identifiers, so it is allowed.
const CODE: &[&str] = &[
    "rs", "py", "js", "jsx", "mjs", "cjs", "ts", "tsx", "go", "java", "sol", "c", "h", "cc", "cpp",
    "hpp", "cs", "php", "rb", "kt", "swift", "vue", "svelte", "scala",
];

const EXTENSIONS: &[&str] = &[
    "pem", "key", "p12", "pfx", "jks", "keystore", "kdbx", "kdb", "ppk", "der", "crt", "cer", "p8",
    "asc", "gpg", "tfstate", "tfvars", "ovpn", "agekey", "mobileprovision",
];

const NAMES: &[&str] = &[
    ".npmrc", ".pypirc", ".netrc", "_netrc", ".git-credentials", ".htpasswd", ".pgpass", ".my.cnf",
    ".envrc", ".dockercfg", ".vault-token", "wallet.dat", "kubeconfig", "master.key",
    "terraform.tfstate.backup", "service-account.json", "application_default_credentials.json",
];

const WORDS: &[&str] = &[
    "secret", "credential", "password", "passwd", "mnemonic", "seedphrase", "seed-phrase",
    "seed_phrase", "private-key", "private_key", "privatekey", "apikey", "api-key", "api_key",
    "access-token", "access_token", "auth-token", "auth_token",
];

const DIRS: &[&str] = &[".ssh", ".gnupg", ".aws", ".azure", ".gcloud", ".kube", "keystore", "secrets", ".secrets"];

pub fn path_is_secret(rel: &str) -> bool {
    let lower = rel.to_lowercase();
    let name = name_of(&lower);
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    let code = CODE.contains(&ext);
    if name == ".env" || name.starts_with(".env.") || (name.ends_with(".env") && !code) {
        return true;
    }
    if NAMES.contains(&name) || EXTENSIONS.contains(&ext) || name.starts_with("utc--") {
        return true;
    }
    if name.starts_with("id_") && ["rsa", "dsa", "ecdsa", "ed25519"].iter().any(|k| name[3..].starts_with(k)) {
        return true;
    }
    if code || ext == "md" {
        return false;
    }
    WORDS.iter().any(|w| name.contains(w))
        || lower.split('/').rev().skip(1).any(|d| DIRS.contains(&d))
}

static MATERIAL: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(concat!(
        r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY(?: BLOCK)?-----\s+[A-Za-z0-9+/=]{20}",
        r"|-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----\\n[A-Za-z0-9+/=]{20}",
    ))
    .expect("valid regex")
});

/// Real key material inside an innocently named file.
pub fn content_is_secret(bytes: &[u8]) -> bool {
    MATERIAL.is_match(bytes)
}

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)-----BEGIN [A-Z ]*PRIVATE KEY",
        r"|\bAKIA[0-9A-Z]{16}\b|\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_\w{30,}",
        r"|\bsk-[A-Za-z0-9_-]{20,}|\bxox[abprs]-[A-Za-z0-9-]{10,}|\bAIza[0-9A-Za-z_-]{35}",
        r"|\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.",
        r"|\b(?:password|passwd|secret|token|api[_-]?key|private[_-]?key)\s*[:=]\s*\S{6,}",
        r"|://[^/\s:@]+:[^/\s@]+@|\b(?:0x)?[0-9a-f]{64}\b",
    ))
    .expect("valid regex")
});

/// Free text that is about to be stored (facts, import specifiers).
pub fn text_has_secret(text: &str) -> bool {
    TOKEN.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_secret_paths() {
        for p in [
            ".env", "app/.env.production", "prod.env", "certs/server.pem", "id_ed25519", "k/ID_RSA",
            "config/credentials.json", "db-password.txt", "wallet/mnemonic.txt", ".npmrc",
            "infra/terraform.tfstate", "secrets/prod.yaml", "keystore/UTC--2024-01-01T00", ".aws/config",
        ] {
            assert!(path_is_secret(p), "{p} should be excluded");
        }
    }

    #[test]
    fn keeps_ordinary_code() {
        for p in ["src/secrets.rs", "auth/password.py", "src/env.ts", "README.md", "keys.go", "src/environment.json"] {
            assert!(!path_is_secret(p), "{p} should be indexed");
        }
    }

    #[test]
    fn detects_material() {
        let body = "A".repeat(40);
        let pem = format!("x\n-----BEGIN RSA {} KEY-----\n{body}\n", "PRIVATE");
        assert!(content_is_secret(pem.as_bytes()));
        assert!(!content_is_secret(b"check for '-----BEGIN PRIVATE KEY-----' header"));
        assert!(text_has_secret("password = hunter2hunter2"));
        assert!(text_has_secret("postgres://bob:pw123@db/x"));
        assert!(!text_has_secret("Login validates the password before issuing a token"));
    }
}
