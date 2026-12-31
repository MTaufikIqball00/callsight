# Configuration

There is no settings file. Behaviour is controlled by the exclusion file, command options and one environment variable (see [Hooks](#hooks)).

## Exclusions

Always applied: `.gitignore`, `.ignore`, `.git/info/exclude`, your global Git ignore file, dependency and tool directories (`node_modules`, `vendor`, `.venv` and similar), binary files, links, and the secret rules in [SECURITY.md](SECURITY.md). Without a Git repository, `target`, `dist`, `build`, `out`, `obj` and `coverage` are skipped too.

Add your own in `.engineering-intelligence/exclude`, in `.gitignore` syntax:

```gitignore
legacy/
*.snapshot.json
```

Run `refresh` afterwards. Built-in rules cannot be switched off.

## Location

State is in `.engineering-intelligence/` at the repository root: Git's top level, or the nearest parent that already has an index, or the current directory. `--root <dir>` starts the search elsewhere. Home directories and drive roots are refused.

| File | Written by | In Git |
|---|---|---|
| `index.db` | engine | no |
| `INDEX.md`, `MODULE_MAP.md`, `TEST_MAP.md`, `manifest.json` | engine, overwritten | no |
| `ARCHITECTURE.md` | engine between its markers, you elsewhere | no |
| `DECISIONS.md` | you | yes |
| `exclude`, `.gitignore` | created once, then yours | yes |

Generated files stay out of Git because they change on every refresh and would block branch switches. Edit the inner `.gitignore` to change that, for example to share `ARCHITECTURE.md`.

There is no `STATE.json`, because `manifest.json` and the database already hold that state. There is no `reports/` folder: skills report in the conversation.

## Options

| Option | Effect |
|---|---|
| `--json` | One JSON document instead of text |
| `--limit N` | Rows returned, default 20 (100 for `refs` and `callers`); the total is always reported |
| `--quick` | Compare size and modification time only. Misses an edit that keeps both |
| `--tail N` | For `query trace`: first repeat the last N input lines, even without an index |
| `--depth N` | Distance for `map --impact`, default 3 |

Exit codes: 0 success, 1 error, 2 usage, 3 no index, 4 index unusable, 5 validation failed.

## Limits

Files above 1 MiB are fingerprinted but not parsed. Summaries list at most 40 modules.

## Hooks

Two run when a session starts. Both always exit with 0.

- `hook session-start` (10-second timeout) prints one line about the index and changes nothing.
- `hook sync` runs in the background and does what fits the project:

| Project | Action |
|---|---|
| Has an index | Refresh it if files changed (by size and time) |
| Git repository, 50 to 20,000 source files | Create an index |
| Fewer than 50 source files | Nothing, and no line in the session: reading directly was as cheap in tests |
| More than 20,000, not a Git repository, home directory or drive root | Nothing |
| Damaged index, or one from a newer version | Nothing; the status line says what to run |

An index created this way ignores its whole folder in Git, so `git status` stays clean. To share `DECISIONS.md` or `exclude`, change `.engineering-intelligence/.gitignore`. A session that ends before the work is done leaves the previous state intact, and the next session tries again.

To switch the automatic part off, set `ENGINEERING_INTELLIGENCE_AUTO=0`, for one project under `env` in its `.claude/settings.json`.

There is no hook after edits or at the end of a turn. Freshness comes from fingerprints, so marking files dirty would start a process for every edit and add no information.
