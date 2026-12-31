---
name: engineering
description: "Coordinates engineering work that spans several files or domains in a repository. Use for features, cross-module changes, contract mismatches, or when it is unclear which specialist fits. Not for one-file edits or questions answerable directly."
allowed-tools: Bash(engineering-intelligence *)
---

# Engineering coordinator

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. **Orient.** Run `engineering-intelligence status`. FRESH: go on. STALE or INCOMPLETE: `refresh`. Exit code 3 (no index): run `index` if the task spans several files, otherwise skip the index. Read `.engineering-intelligence/INDEX.md` once per session, not per task.
2. **Narrow.** Turn the request into names and paths, then use `query symbol|callers|callees|deps|tests` and `map --impact`. Stop when you can name the files that matter.
3. **Verify.** Read those line ranges. The index finds code; only the source says what it does. When they disagree, the source wins.
4. **Choose who does it.** Do it yourself by default. Delegate one specialist when the work needs a separate long investigation; delegate several only when their scopes do not overlap.
5. **Change.** Make the smallest change that solves the problem, in the project's own style. Leave the user's uncommitted work alone.
6. **Validate.** `query tests <path>` for each changed file. Run the narrowest test first and widen with risk. Report only what ran.
7. **Update.** Run `refresh`. If it lists changed declarations, check the dependents it names.

## Which workflow

| Situation | Use |
|---|---|
| Error, failing test, regression | `debug` skill |
| Design choice, module boundaries, migration | `architecture` skill or `software-architect` |
| Review of a change | `code-review` skill |
| Vulnerabilities, auth, secrets | `security-audit` skill or `security-engineer` |
| Slow, memory, throughput | `performance` skill |
| Where is it / how does it flow, in a large repository | `codebase-analyst` |
| Client and server disagree | `fullstack-engineer` |
| One side only | `backend-engineer`, `frontend-engineer` |
| Models, training, inference, RAG | `ai-ml-engineer` |
| Statistics, data quality, experiments | `data-scientist` |
| Contracts, on-chain | `blockchain-engineer`, plus `security-engineer` before anything ships |
| Schema, queries, transactions | `database-engineer` |
| Test strategy, load tests | `qa-performance-engineer` |
| CI, deployment, incidents | `platform-devops-sre` |

## Delegation brief

Give the agent: the task; the files and symbols in scope; evidence so far (index output, not file dumps); what to find out; constraints (read-only or not, commands to avoid); and the deliverable. Check its findings against the source before acting on them.

## Report

Lead with the outcome. Then evidence (`path:line`), files changed, tests with their actual result, and what remains uncertain. Label conclusions as in `${CLAUDE_PLUGIN_ROOT}/references/evidence-standard.md` when they are not directly verified.
