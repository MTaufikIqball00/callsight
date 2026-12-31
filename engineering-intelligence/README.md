# Engineering Intelligence

A Claude Code plugin that keeps a local, incremental index of a repository, so Claude can find the right lines instead of re-reading files. It is most useful for questions such as "who uses this?" in projects with many call sites.

- **Engine**: a Rust executable with embedded SQLite. No server, network access, Python or Node.js needed to use it.
- **Index**: declarations, references, imports, modules, tests and recorded facts, in `.engineering-intelligence/` inside each repository.
- **Incremental**: files are compared by BLAKE3 hash and only changed ones are parsed. Tests check that a refresh gives the same data as a full rebuild.

Setup: [INSTALL.md](INSTALL.md). Settings: [CONFIGURATION.md](CONFIGURATION.md). Data handling: [SECURITY.md](SECURITY.md). Measurements: [TOKEN-OPTIMIZATION.md](TOKEN-OPTIMIZATION.md).

## Use

```bash
engineering-intelligence index                      # automatic in larger Git projects
engineering-intelligence refresh                    # after changes
engineering-intelligence query find invoice total
engineering-intelligence query symbol renderInvoice
engineering-intelligence query callers quote --in src/pricing/quote.js
npm test 2>&1 | engineering-intelligence query trace --tail 60   # failure -> functions
engineering-intelligence map --impact src/tax.ts    # who depends on this file
```

In Claude Code the skills run these commands. Ask normally, or call one by name, for example `/engineering-intelligence:debug`.

| Skill | For |
|---|---|
| `codebase-index` | Callers, impact, dependencies, symbols; keeping the index current |
| `debug` | Root cause, minimal fix, regression test |
| `refactor` | Rename, move or change a signature, and update every user |

There are no agents. Versions up to 0.3.0 had twelve, and five more skills. They were removed because their descriptions cost context in every session and no test showed a benefit from them.

Two hooks run at session start: one adds a single line about the index, the other creates or refreshes it in the background where that is worthwhile. See [CONFIGURATION.md](CONFIGURATION.md#hooks).

## Language support

| Level | Languages | What you get |
|---|---|---|
| PARTIAL_AST | Rust, Python, JavaScript, TypeScript, Go, Java, Solidity | Declarations with line ranges, calls, imports, dependency links |
| SYMBOL_SEARCH | C, C++, C#, PHP, Ruby, Kotlin, Swift, SQL, shell | Common declarations by line pattern; no ends, calls or imports |
| FILE_ONLY / UNSUPPORTED | everything else | Path, size, fingerprint |

No language is rated FULL_AST. Import resolution per language is in [references/indexing-architecture.md](references/indexing-architecture.md).

## Platforms

| Platform | Status |
|---|---|
| Windows 11 x64 | Built and tested (`x86_64-pc-windows-gnullvm`) |
| Linux, macOS, other architectures | NOT TESTED. The code has no Windows-only parts by design; build from source |

## Known limitations

- Benefits are narrow. In 42 live runs accuracy never differed from plain Claude Code. Token use fell clearly only for a wide caller lookup in a real project with the `codebase-index` skill (42% less input); elsewhere it was usually similar or higher. See [TOKEN-OPTIMIZATION.md](TOKEN-OPTIMIZATION.md).
- Claude Code occasionally did not find the command on the Bash PATH (2 of 12 plugin sessions in the hard tests, cause unknown). The skills name the full path as a fallback and otherwise continue without the index.
- Call and reference links match names. Overloads, dynamic dispatch, dependency injection and reflection are not resolved. Each result shows how strong its link is.
- A file that is renamed and edited between two refreshes is treated as deleted and added; facts about it become STALE.
- JSX text containing a bare ` & ` is a syntax error to the bundled grammar. The file is reported, and symbols near that spot may be missing.
- tsconfig `extends`, package exports, workspaces, Solidity remappings and Go `replace` directives are not followed.
- Module boundaries come from directories. The engine does not infer responsibilities, data flow or runtime coupling.
- Database schema version 1 is the only one released, so migration has been tested only against a simulated older version.
- Plugins with a `bin/` directory cannot be installed on claude.ai or Cowork.

## Develop

```bash
cd rust-engine && cargo test          # needs Git
node tests/check-plugin.mjs           # manifests, links, command names
node tests/scenario/retrieval.mjs     # deterministic retrieval benchmark
node tests/scenario/live.mjs          # with and without the plugin; calls the model
claude plugin validate . --strict
```

Node.js is used only by these development scripts. License: [MIT](LICENSE).
