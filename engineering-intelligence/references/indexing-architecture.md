# Index design

State lives in `<repository>/.engineering-intelligence/`. `index.db` (SQLite) holds structure; Markdown files are summaries generated from it; `manifest.json` is the portable metadata. Only `DECISIONS.md`, `exclude` and `.gitignore` are meant for Git: generated files change on every refresh and would block branch switches.

**Freshness.** Each file's BLAKE3 hash is compared with the stored one. Git state is shown but never used as proof that nothing changed. `--quick` compares size and modification time instead. Queries re-hash the files they return and mark mismatches STALE.

**Refresh.** Only new and modified files are parsed, in one transaction; a crash leaves the previous index intact. Identical content under a new path is a rename: records and facts move without parsing. When the set of files or a `Cargo.toml`, `go.mod` or tsconfig changes, stored imports are linked again from the database, because a new file can satisfy another file's import. The test suite checks that a refresh equals a full rebuild.

**What is stored.** Paths, hashes, sizes, declared names with line ranges, names referenced and called, import specifiers, and facts. No source text, comments or literal values, except titles of JavaScript tests and import specifiers.

**Modules** are directory groupings: nearest manifest directory plus its first meaningful subdirectory (two levels under `src`, `lib`, `packages` and similar; full package directory for Java).

**Import resolution**

| Language | Resolved | Not resolved |
|---|---|---|
| Rust | `mod`, `crate`/`super`/`self`, workspace crates | paths used without `use`, `#[path]`, macros |
| Python | relative and absolute, ancestor directories and their `src` | changed `sys.path`, dynamic imports |
| JS/TS | relative paths, index files, `.js` for `.ts`, `paths` and `baseUrl` of the nearest tsconfig or jsconfig | `extends`, package exports, workspaces |
| Go | packages of modules in the repository | `replace` to elsewhere, build tags |
| Java | imports by package path | same-package use without import |
| Solidity | relative and root-relative | remappings |

`stats` counts imports as `resolved`, `unresolved` (looks local, not found) and `external`.

**Parser levels.** PARTIAL_AST: a Tree-sitter syntax tree gives declarations, calls and imports, without types. SYMBOL_SEARCH: line patterns, common declarations only, no end lines or references. FILE_ONLY: hash and metadata. UNSUPPORTED: a known language without extraction. No language is rated FULL_AST. Files above 1 MiB are fingerprinted, not parsed.

**Recovery.** A damaged or outdated database is renamed, never deleted. Everything except facts can be rebuilt from source, so recovery copies readable facts and indexes again. Damage needs an explicit `index --rebuild`.
