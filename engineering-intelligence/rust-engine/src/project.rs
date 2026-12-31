//! Module boundaries and stack detection from manifests. Every detection names
//! the file it came from.

use crate::util::{dir_of, join, name_of};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MANIFESTS: &[&str] = &[
    "Cargo.toml", "package.json", "pyproject.toml", "setup.py", "requirements.txt", "go.mod", "pom.xml",
    "build.gradle", "build.gradle.kts", "foundry.toml", "Gemfile", "composer.json",
];

/// Containers whose children are the interesting units.
const CONTAINERS: &[&str] = &["src", "lib", "app", "internal", "pkg", "cmd", "contracts", "packages", "services", "apps", "crates", "source"];

/// Module = nearest manifest directory plus its first meaningful subdirectory.
pub fn module_of(path: &str, manifest_dirs: &BTreeSet<String>) -> String {
    let dir = dir_of(path);
    if path.ends_with(".java") {
        return if dir.is_empty() { ".".into() } else { dir.into() }; // packages are the unit
    }
    let mut base = dir;
    while !manifest_dirs.contains(base) && !base.is_empty() {
        base = dir_of(base);
    }
    let rest: Vec<&str> = dir[base.len()..].split('/').filter(|p| !p.is_empty()).collect();
    let take = match rest.first() {
        None => 0,
        Some(f) if CONTAINERS.contains(f) => rest.len().min(2),
        Some(_) => 1,
    };
    let m = rest[..take].iter().fold(base.to_string(), |a, p| join(&a, p));
    if m.is_empty() { ".".into() } else { m }
}

pub fn manifest_dirs<'a>(files: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    files.filter(|f| MANIFESTS.contains(&name_of(f))).map(|f| dir_of(f).to_string()).collect()
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Detected {
    pub name: String,
    pub evidence: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub frameworks: Vec<Detected>,
    pub build: Vec<Detected>,
    pub databases: Vec<Detected>,
    pub integrations: Vec<Detected>,
    pub test_commands: Vec<Detected>,
    pub entry_points: Vec<Detected>,
}

/// dependency name -> (category, label)
const KNOWN: &[(&str, char, &str)] = &[
    ("react", 'f', "React"), ("next", 'f', "Next.js"), ("vue", 'f', "Vue"), ("@angular/core", 'f', "Angular"),
    ("svelte", 'f', "Svelte"), ("express", 'f', "Express"), ("fastify", 'f', "Fastify"), ("@nestjs/core", 'f', "NestJS"),
    ("django", 'f', "Django"), ("flask", 'f', "Flask"), ("fastapi", 'f', "FastAPI"), ("torch", 'f', "PyTorch"),
    ("tensorflow", 'f', "TensorFlow"), ("scikit-learn", 'f', "scikit-learn"), ("transformers", 'f', "Transformers"),
    ("pandas", 'f', "pandas"), ("axum", 'f', "Axum"), ("actix-web", 'f', "Actix Web"), ("tokio", 'f', "Tokio"),
    ("rocket", 'f', "Rocket"), ("github.com/gin-gonic/gin", 'f', "Gin"), ("github.com/labstack/echo/v4", 'f', "Echo"),
    ("spring-boot-starter", 'f', "Spring Boot"), ("spring-boot-starter-web", 'f', "Spring Boot"), ("rails", 'f', "Rails"),
    ("hardhat", 'f', "Hardhat"), ("ethers", 'f', "ethers"), ("viem", 'f', "viem"),
    ("pg", 'd', "PostgreSQL"), ("psycopg2", 'd', "PostgreSQL"), ("psycopg2-binary", 'd', "PostgreSQL"), ("psycopg", 'd', "PostgreSQL"),
    ("asyncpg", 'd', "PostgreSQL"), ("tokio-postgres", 'd', "PostgreSQL"), ("github.com/lib/pq", 'd', "PostgreSQL"),
    ("mysql2", 'd', "MySQL"), ("pymysql", 'd', "MySQL"), ("mongoose", 'd', "MongoDB"), ("mongodb", 'd', "MongoDB"),
    ("pymongo", 'd', "MongoDB"), ("redis", 'd', "Redis"), ("ioredis", 'd', "Redis"), ("rusqlite", 'd', "SQLite"),
    ("better-sqlite3", 'd', "SQLite"), ("sqlite3", 'd', "SQLite"), ("prisma", 'd', "Prisma (engine not identified)"),
    ("sqlalchemy", 'd', "SQLAlchemy (engine not identified)"), ("sqlx", 'd', "SQLx (engine not identified)"),
    ("diesel", 'd', "Diesel (engine not identified)"), ("typeorm", 'd', "TypeORM (engine not identified)"),
    ("stripe", 'i', "Stripe"), ("openai", 'i', "OpenAI API"), ("anthropic", 'i', "Anthropic API"),
    ("@anthropic-ai/sdk", 'i', "Anthropic API"), ("boto3", 'i', "AWS"), ("@aws-sdk/client-s3", 'i', "AWS S3"),
    ("firebase", 'i', "Firebase"), ("kafkajs", 'i', "Kafka"), ("rdkafka", 'i', "Kafka"), ("sentry-sdk", 'i', "Sentry"),
];

fn json_deps(v: &serde_json::Value) -> BTreeSet<String> {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .filter_map(|k| v[*k].as_object())
        .flat_map(|o| o.keys().cloned())
        .collect()
}

/// Dependency names in line-oriented manifests: the first token of each line, or
/// of each quoted item in an inline list, plus Maven artifact ids.
fn line_deps(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let token = |s: &str| {
        s.chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@'))
            .collect::<String>()
            .to_lowercase()
    };
    for l in text.lines().map(str::trim) {
        if l.starts_with('#') || l.starts_with("//") {
            continue;
        }
        if let Some(a) = l.split("<artifactId>").nth(1) {
            out.insert(token(a));
            continue;
        }
        out.insert(token(l.trim_start_matches(['"', '\'', '[']).trim_start_matches("require ").trim_start_matches("gem '")));
        out.extend(l.split(['"', '\'']).skip(1).step_by(2).map(token));
    }
    out.remove("");
    out
}

pub fn detect(root: &Path, files: &BTreeSet<String>, main_symbols: &[String]) -> Profile {
    let mut p = Profile {
        name: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        ..Profile::default()
    };
    let mut found: BTreeMap<(char, &str), String> = BTreeMap::new();
    let add = |list: &mut Vec<Detected>, name: &str, ev: &str| {
        if !list.iter().any(|d| d.name == name) {
            list.push(Detected { name: name.into(), evidence: ev.into() });
        }
    };
    let has_py_tests = files.iter().any(|f| f.ends_with(".py") && crate::parse::file_kind(f) == "test");
    for f in files {
        let (dir, name) = (dir_of(f), name_of(f));
        if !MANIFESTS.contains(&name) && !name.starts_with("hardhat.config") && !matches!(name, "Makefile" | "CMakeLists.txt" | "Dockerfile") {
            continue;
        }
        let text = std::fs::read_to_string(root.join(f)).unwrap_or_default();
        let at = |cmd: &str| if dir.is_empty() { cmd.to_string() } else { format!("(cd {dir} && {cmd})") };
        let mut deps = BTreeSet::new();
        match name {
            "package.json" => {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                deps = json_deps(&v);
                let has = |n: &str| files.contains(&join(dir, n)) || files.contains(n);
                let pm = if has("pnpm-lock.yaml") { "pnpm" } else if has("yarn.lock") { "yarn" } else { "npm" };
                add(&mut p.build, pm, f);
                for (k, script) in v["scripts"].as_object().into_iter().flatten() {
                    let stub = script.as_str().is_some_and(|s| s.contains("no test specified"));
                    if (k == "test" || k.starts_with("test:") || k == "e2e") && !stub {
                        add(&mut p.test_commands, &at(&format!("{pm} run {k}")), f);
                    }
                }
                if let Some(m) = v["main"].as_str() {
                    add(&mut p.entry_points, &join(dir, m.trim_start_matches("./")), f);
                }
            }
            "Cargo.toml" => {
                deps = line_deps(&text);
                add(&mut p.build, "Cargo", f);
                if text.contains("[package]") || text.contains("[workspace]") {
                    add(&mut p.test_commands, &at("cargo test"), f);
                }
            }
            "pyproject.toml" | "requirements.txt" | "setup.py" => {
                deps = line_deps(&text);
                add(&mut p.build, "Python packaging", f);
                if has_py_tests {
                    let cmd = if text.contains("pytest") { "python -m pytest" } else { "python -m unittest" };
                    add(&mut p.test_commands, &at(cmd), f);
                }
            }
            "go.mod" => {
                deps = line_deps(&text);
                add(&mut p.build, "Go modules", f);
                add(&mut p.test_commands, &at("go test ./..."), f);
            }
            "pom.xml" => {
                deps = line_deps(&text);
                add(&mut p.build, "Maven", f);
                add(&mut p.test_commands, &at("mvn test"), f);
            }
            "build.gradle" | "build.gradle.kts" => {
                add(&mut p.build, "Gradle", f);
                add(&mut p.test_commands, &at("gradle test"), f);
            }
            "foundry.toml" => {
                add(&mut p.build, "Foundry", f);
                add(&mut p.test_commands, &at("forge test"), f);
            }
            "Gemfile" => {
                deps = line_deps(&text);
                add(&mut p.build, "Bundler", f);
            }
            "composer.json" => add(&mut p.build, "Composer", f),
            "Makefile" => add(&mut p.build, "Make", f),
            "CMakeLists.txt" => add(&mut p.build, "CMake", f),
            "Dockerfile" => add(&mut p.build, "Docker", f),
            _ => add(&mut p.test_commands, &at("npx hardhat test"), f),
        }
        for (dep, cat, label) in KNOWN {
            if deps.contains(*dep) {
                found.entry((*cat, label)).or_insert_with(|| f.clone());
            }
        }
    }
    for ((cat, label), ev) in found {
        let list = match cat {
            'f' => &mut p.frameworks,
            'd' => &mut p.databases,
            _ => &mut p.integrations,
        };
        add(list, label, &ev);
    }
    for f in files {
        if matches!(name_of(f), "__main__.py" | "manage.py") {
            add(&mut p.entry_points, f, f);
        }
    }
    for f in main_symbols {
        add(&mut p.entry_points, f, f);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules() {
        let m = manifest_dirs(["Cargo.toml", "packages/api/package.json"].into_iter());
        assert_eq!(module_of("src/main.rs", &m), "src");
        assert_eq!(module_of("src/auth/deep/x.rs", &m), "src/auth");
        assert_eq!(module_of("packages/api/src/db/x.ts", &m), "packages/api/src/db");
        assert_eq!(module_of("packages/api/index.ts", &m), "packages/api");
        assert_eq!(module_of("README.md", &m), ".");
        assert_eq!(module_of("docs/a/b.md", &m), "docs");
        assert_eq!(module_of("src/main/java/com/x/A.java", &m), "src/main/java/com/x");
    }

    #[test]
    fn dependency_lines() {
        let d = line_deps("flask==3.0\n# redis\ndependencies = [\"torch>=2\", 'pandas']\naxum = \"0.8\"\n\tgithub.com/lib/pq v1\n<artifactId>junit</artifactId>");
        for n in ["flask", "torch", "pandas", "axum", "github.com/lib/pq", "junit"] {
            assert!(d.contains(n), "{n}");
        }
        assert!(!d.contains("redis"));
    }
}
