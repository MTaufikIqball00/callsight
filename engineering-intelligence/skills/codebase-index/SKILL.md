---
name: codebase-index
description: "Finds every caller or user of a function, what a change would affect, dependencies, symbols and linked tests from a local index, and keeps that index current. Use for who-uses-this and impact questions across a project, or when index data looks stale or damaged."
allowed-tools: Bash(engineering-intelligence *)
---

# Codebase index

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

## Keep it current

| State (`status`) | Do |
|---|---|
| no index, exit 3 | `index` |
| EMPTY | `index` |
| FRESH | nothing |
| STALE, INCOMPLETE | `refresh` (re-parses only changed files) |
| exit 4, damaged | `index --rebuild` (keeps the damaged file, salvages facts) |
| exit 4, newer schema | update the plugin; do not delete the index |

Never use `--rebuild` to be safe: a refresh gives the same result. `--quick` trusts size and modification time, so use it only for a glance.

## Ask narrow questions

```
query find words in a name or path
query symbol Name            query callers Name       query callees Name
query refs Name              query outline path       query file text
query deps path              query tests path         query trace trace.log
map [module]                 map --impact path        query facts [text]
```

Output is capped at 20 rows, 100 for callers and refs (`--limit`). Text is the compact form; add `--json` only when parsing it.

- Line ranges feed straight into Read's offset and limit. `12+` means the end is unknown.
- `callers`, `refs` and `callees` match names. Links go from strong to weak: `same-file`, `imported`, `same-dir`, `name-only`. If a name is declared in several files, add `--in <declaring path>`: it follows imports, re-exports and aliases to that one. Confirm before relying on a link. No result does not prove no caller.
- `[STALE]` rows changed after indexing: refresh first.

## Facts

Record something only if it was costly to learn, will be useful again and is not obvious from one file:

`engineering-intelligence fact add "Orders are locked before stock is reduced" --state VERIFIED --path src/orders.rs --lines 40-58`

VERIFIED needs evidence you have read. A fact becomes STALE when its cited lines change; re-read the source, then `fact verify <id>` or `fact remove <id>`. Never put secrets in facts.

## Coverage

`doctor` lists parser levels and gaps; `stats` lists skipped files, parse failures and unresolved imports. Mention gaps that affect the answer. Design details: `${CLAUDE_PLUGIN_ROOT}/references/indexing-architecture.md`.
