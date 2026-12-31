---
name: architecture
description: "Analyses an existing system's structure and weighs design options, coupling, technical debt or migrations, with evidence from the code. Use for design decisions and structural questions, not for implementing a settled design."
allowed-tools: Bash(engineering-intelligence *)
---

# Architecture

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. Pin down the decision and what drives it: load, team, deadline, compatibility, cost. Mark drivers nobody has stated as UNKNOWN, and ask only if one would change the answer.
2. Get the real structure: `refresh`, `INDEX.md`, `map`, `map --impact` for central files. Read `DECISIONS.md` and existing design documents for intent. The import map does not show runtime links (HTTP, queues, shared tables); look for those in configuration and clients.
3. Read the few files that define the boundaries in question.
4. Describe the current state, then its problems, each with evidence: a cycle, a change that touched many modules (`git log --stat`), a duplicated rule, a measured limit. "Not how I would do it" is not a problem.
5. Compare options, always including the smallest change and doing nothing. For each: what it fixes, what it costs, what gets worse, how to back out.
6. Recommend one. A rewrite needs evidence that incremental steps cannot work.
7. For migrations: steps that each leave the system working, a check after each, and the point of no return.

When the user accepts a decision, offer to add it to `.engineering-intelligence/DECISIONS.md`. Record only what was decided, never intent guessed from code.

Checklists: `${CLAUDE_PLUGIN_ROOT}/references/software-architecture.md`.
