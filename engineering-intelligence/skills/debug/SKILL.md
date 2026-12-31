---
name: debug
description: "Finds and fixes the root cause of an error, stack trace, failing test, wrong result or regression with targeted source reading. Use when something is broken or behaves unexpectedly in a codebase."
allowed-tools: Bash(engineering-intelligence *)
---

# Evidence-based debugging

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. **State the failure.** Expected, actual, and the exact message, from what the user already gave. Ask only for what cannot be observed here.
2. **Reproduce and locate in one call**, with the smallest failing test or command:

   `engineering-intelligence refresh; <test command> 2>&1 | engineering-intelligence query trace --tail 60`

   This prints the failure, then the function and line range of every repository frame. "not available" means there is no usable index: use Grep, and build one only if the search spreads across modules. If the failure cannot be reproduced, say why; the diagnosis then stays INFERRED.
3. **Fill gaps.** No useful frame: `query symbol` on names from the message or report, then `query callees <name> --in <path>` step by step. Worked before: `git log -n 5 --oneline`, then the diff of suspicious files only.
4. **Read narrowly.** Read the reported ranges, not whole files: the failing one first, then callers or callees only as the evidence leads there (`query callers`, `query callees`). Before opening another file, know which question it answers.
5. **Explain the cause.** What happens, where, why, and what proves it. Test the explanation: it should predict something you can check. Look for a rival explanation. A place where an exception surfaces is often not where the defect is.
6. **Fix minimally** at the cause. Keep interfaces, naming and unrelated code as they are. Use `map --impact <path>` if a shared contract changes. Do not weaken a test to make it pass.
7. **Validate and update in one call:**

   `<test command> 2>&1 | tail -30; engineering-intelligence refresh`

   Use the reproduction first, then the tests from `query tests <path>`; widen with risk. Add a regression test that fails without the fix unless an existing test already does. The refresh keeps the index true for the next task, so do not leave it out.

Stuck after two failed hypotheses: list what is ruled out, then instrument or bisect (`git bisect`) instead of reading more. More in `${CLAUDE_PLUGIN_ROOT}/references/debugging-methodology.md`.

## Report

Root cause with `path:line` and whether it is confirmed; the change; tests run and their real results; remaining risk; index state. A test that did not run is NOT EXECUTED, never passed.
