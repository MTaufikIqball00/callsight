# Callsight

See every call site before you change the code.

Callsight is a Claude Code plugin with a local codebase index written in Rust and SQLite. It answers "who uses this?" and "what would this change affect?" without a server or network access. Inside Claude Code the plugin and its command are named `engineering-intelligence`.

| Path | Contents |
|---|---|
| [engineering-intelligence/](engineering-intelligence/README.md) | The plugin: engine, skills, hook, tests and documentation |
| [quant-research/](quant-research/README.md) | A separate plugin: quantitative mathematics and trading research. Works without the index |
| [research-first/](research-first/README.md) | A separate plugin: plans based on verified papers, Scopus Q1 to Q3 journals first. Needs Python |
| [archive/](archive/README.md) | Agents and skills removed in 0.4.0; not loaded |

## Install

From a clone of the repository, one command builds the engine if needed, then installs or updates all plugins for your user:

```powershell
pwsh -File setup.ps1        # Windows; or: powershell -ExecutionPolicy Bypass -File setup.ps1
```

```bash
sh setup.sh                 # Linux, macOS (not tested there)
```

Start a new Claude Code session afterwards. Nothing else is needed: Claude picks the skills, and in Git projects with at least 50 source files the index is created and kept current in the background.

Manual steps and removal: [INSTALL.md](engineering-intelligence/INSTALL.md). What was measured, including where the plugin did not help, is in [TOKEN-OPTIMIZATION.md](engineering-intelligence/TOKEN-OPTIMIZATION.md).

License: [MIT](engineering-intelligence/LICENSE).
