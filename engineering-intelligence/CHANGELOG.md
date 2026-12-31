# Changelog

## 0.6.0

- The index is created and refreshed in the background at session start, in Git repositories with 50 to 20,000 source files. `ENGINEERING_INTELLIGENCE_AUTO=0` turns this off. Small projects get no index and no status line.
- `setup.ps1` and `setup.sh` build and install everything with one command.
- Existing indexes are parsed once in full after this update.

## 0.5.0

- New skill `refactor`: renames, moves and signature changes with every user accounted for. In a first live test it was as correct as plain Claude Code and cost about the same.
- New live task `live.mjs refactor`; `EI_LIVE_AT_ONCE` sets how many sessions run together.
- The engine is unchanged and stays at 0.4.0, so existing indexes are not parsed again.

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
