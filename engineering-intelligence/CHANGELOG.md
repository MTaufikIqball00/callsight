# Changelog

## 0.4.0

- Removed the twelve agents, the `engineering`, `architecture`, `code-review`, `security-audit` and `performance` skills, and the references only they used.
- The `codebase-index` description and the session-start line now name caller lookup, the task where the index measurably helped.

## 0.3.0

- Imports through tsconfig/jsconfig `paths` and `baseUrl` are resolved.
- `query callers` and `query refs` show 100 rows by default.

## 0.2.0

- `query callers|refs|callees --in <path>` answers for one declaration, following imports, re-exports and import aliases.
- `query find <words>`, also the default when no kind is given.
- `query trace --tail N` keeps the test output visible, with or without an index.
- `debug` skill: index steps are part of the test commands. The next refresh re-parses everything once.

## 0.1.0

First version.

- Rust engine: discovery, BLAKE3 fingerprints, incremental refresh, rename tracking, import resolution, facts with evidence, crash and corruption recovery.
- Tree-sitter extraction for Rust, Python, JavaScript, TypeScript, Go, Java and Solidity; line patterns for nine more languages.
- Seven skills, twelve agents, thirteen on-demand references, one session-start hook.
