---
name: code-review
description: "Reviews a diff, branch or file for real defects in correctness, security, concurrency, data integrity, compatibility and tests, using impact data from the index. Use when asked to review code or check a change before merging."
allowed-tools: Bash(engineering-intelligence *)
---

# Code review

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. Set the scope: the diff the user named, else uncommitted changes, else the branch against its base. `git diff --stat` first.
2. Learn the intent from the commit message, issue or tests.
3. `engineering-intelligence refresh` reports changed declarations and dependents. For changed contracts, check callers with `query callers` and `map --impact`: many defects are in code the diff does not show.
4. Read the diff with enough surrounding code to judge it. Look for, in order:
   - wrong results, unhandled cases, broken error paths
   - missing authorisation, injection, leaked secrets
   - races, partial writes, lost updates, unsafe retries
   - incompatible changes to APIs, schemas, stored data
   - work that grows with data size
   - behaviour that changed without a test
5. Try to refute each finding: find the guard, caller or type that makes it impossible. Drop it if you succeed. If you cannot decide, mark it INFERRED and say what would settle it.

Leave out style that a formatter handles, preferences, and praise.

## Report

Most severe first: `path:line`, the defect in one sentence, a concrete input or state that triggers it, and the fix. Note problems that predate the change separately. Finish with what was not reviewed and which tests ran. No findings is a valid result.
