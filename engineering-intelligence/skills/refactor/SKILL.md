---
name: refactor
description: "Renames, moves or changes the signature of a function, class or module and updates everything that uses it, without changing behaviour. Use when a declaration with users in several files must change safely."
allowed-tools: Bash(engineering-intelligence *)
---

# Refactor with every user accounted for

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. **Pin the target.** The exact declaration (path and name), its new form, and what must stay the same. Ask only if two readings would give different code. Note uncommitted changes (`git status --short`) and leave them alone.
2. **List the users in one call:**

   `engineering-intelligence refresh; engineering-intelligence query callers <name> --in <path> --limit 500; engineering-intelligence map --impact <path> --depth 3 --limit 500`

   No index: run `index` first if the project is large, else use Grep. If the declaration is public API of a published package, users outside this repository exist: say so.
3. **Close the gaps.** `callers` lists calls only. Files that `map --impact` shows at distance 1 and `callers` does not are where re-exports, functions passed as values (`map(name)`), type uses and unused imports hide. Grep the name in those files, then once in tests, docs, configuration and strings (reflection, routes, mocks). Matches in files that neither import the target nor name it are other functions with the same name: do not touch them.
4. **Edit** the declaration, then re-exports, then users. Many identical edits: use one script over the explicit file list, never a repository-wide replace. Handle by hand: aliases (keep the local alias), namespace calls, values passed as callbacks (a changed signature needs a wrapper), and names that would now clash. Do not mix in other clean-up. Leave no compatibility alias unless asked.
5. **Verify in one call:**

   `engineering-intelligence refresh; engineering-intelligence query callers <new name> --in <new path> --limit 500; <type check or tests> 2>&1 | tail -30; git diff --stat`

   The number of callers must equal the earlier one, apart from changes you can explain. Grep the old name in the files from steps 2 and 3: nothing may be left. Dynamic languages fail only when a line runs, so passing tests do not prove that untested users were updated.

If the behaviour has no test, add a small one before the edit when it is cheap, and say so when it is not.

## Report

What changed and in how many files; users before and after; same-name declarations left alone; checks run with real results; what could not be checked (dynamic use, external users). A check that did not run is NOT EXECUTED, never passed.
