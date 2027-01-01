# Installation

## Requirements

- Claude Code. Loaded with 2.1.220 and 2.1.358; older versions have not been tried.
- Git is optional and adds revision information.
- To build: a stable Rust toolchain and a C compiler (SQLite and the grammars are C). Built with Rust 1.99.1.

The executable is not in the repository. After cloning, build the engine once before using or installing the plugin.

## Quick setup

From a clone of the repository, one command builds the engine if needed, then installs or updates all plugins for your user:

```powershell
pwsh -File setup.ps1        # Windows; or: powershell -ExecutionPolicy Bypass -File setup.ps1
```

```bash
sh setup.sh                 # Linux, macOS (not tested there)
```

Without a Rust toolchain it skips `engineering-intelligence` and says so. The sections below are the same steps by hand.

## Build the engine

Windows (PowerShell):

```powershell
./engineering-intelligence/scripts/build.ps1
```

Linux or macOS (script not tested there):

```bash
sh engineering-intelligence/scripts/build.sh
```

Both compile with the committed `Cargo.lock` and copy the result to `bin/`. `bin/` holds one executable per operating system name, so do not share one plugin folder between Linux and macOS.

## Try it without installing

From the folder that contains `engineering-intelligence/`:

```bash
claude --plugin-dir ./engineering-intelligence
```

This affects only that session.

## Install for your user

The parent folder contains `.claude-plugin/marketplace.json`, which makes it a local marketplace:

```bash
claude plugin marketplace add "<absolute path of the parent folder>"
claude plugin install engineering-intelligence@engineering-intelligence-local
claude plugin list
```

These commands were tested with a separate configuration directory. They record the marketplace and plugin in your user settings and make the plugin available in every repository. Start a new session afterwards.

## First use in a repository

Nothing to do in a Git repository with at least 50 source files: the index is built in the background when a session starts (see [CONFIGURATION.md](CONFIGURATION.md#hooks)). Elsewhere, or to do it at once:

```bash
engineering-intelligence doctor
engineering-intelligence index
```

Inside Claude Code the command is on the Bash tool's PATH. In your own terminal, use the full path to the executable in `bin/`.

The engine never edits `CLAUDE.md`. To add guidance yourself, copy [templates/CLAUDE.md.snippet](templates/CLAUDE.md.snippet).

## Update

Rebuild if the engine changed, increase `version` in `.claude-plugin/plugin.json`, then:

```bash
claude plugin marketplace update engineering-intelligence-local
claude plugin update engineering-intelligence@engineering-intelligence-local
```

After an engine version change the next `refresh` parses everything once.

## Remove

```bash
claude plugin uninstall engineering-intelligence@engineering-intelligence-local
claude plugin marketplace remove engineering-intelligence-local
```

Indexes stay in each repository. Delete a `.engineering-intelligence/` folder when you no longer want it, but look first: it may hold your `DECISIONS.md`, `ARCHITECTURE.md` notes and facts.

## Troubleshooting

| Symptom | Cause and action |
|---|---|
| Hook error at startup, or command not found | No executable for this platform in `bin/`: build it. Skills continue without the index |
| Exit code 3 | No index: run `index` |
| Exit code 4, unreadable | Run `index --rebuild`; the damaged file is kept beside the new one |
| Exit code 4, newer schema | The index was written by a newer engine: update the plugin |
| "database is locked" | Another run is writing: retry |
| A file is missing | `stats` shows skip reasons; check `.gitignore` and `.engineering-intelligence/exclude` |
| Build fails in `libsqlite3-sys` or a `tree-sitter-*` crate | No working C compiler for the active Rust target |
