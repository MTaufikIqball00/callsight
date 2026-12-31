# Callsight

See every call site before you change the code.

Callsight is a Claude Code plugin with a local codebase index written in Rust and SQLite. It answers "who uses this?" and "what would this change affect?" without a server or network access. Inside Claude Code the plugin and its command are named `engineering-intelligence`.

| Path | Contents |
|---|---|
| [engineering-intelligence/](engineering-intelligence/README.md) | The plugin: engine, skills, hook, tests and documentation |
| [quant-research/](quant-research/README.md) | A separate plugin: quantitative mathematics and trading research. Works without the index |
| [archive/](archive/README.md) | Agents and skills removed in 0.4.0; not loaded |

Start with [INSTALL.md](engineering-intelligence/INSTALL.md). What was measured, including where the plugin did not help, is in [TOKEN-OPTIMIZATION.md](engineering-intelligence/TOKEN-OPTIMIZATION.md).

License: [MIT](engineering-intelligence/LICENSE).
