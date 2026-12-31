# Token use: design and measurements

The aim is to stop re-reading irrelevant or unchanged code, never to skip source that must be checked.

## How context is kept small

- **On demand.** Only names and descriptions of skills are always listed. Skill bodies load when used, references only when a skill opens one.
- **Locations, not content.** Queries return `path:lines`, 20 rows by default (100 for callers) with the full count. Claude then reads those lines.
- **Freshness is cheap.** A refresh runs locally and prints a few lines. Queries flag results from files that changed.
- **Few components.** Three skills and no agents, because every description is paid for in each session.
- **One line at session start** from the hook.

## Measured

Windows 11 x64, 8 logical processors, 2026-12-31, engine 0.1.0 unless noted. Single runs, so read the times as orders of magnitude.

### Fixed cost

`claude plugin details` estimates about 192 tokens in every session for 0.5.0 (132 for 0.4.0), and 580 to 630 tokens each time a skill is used. The session-start hook adds one more line, which that estimate leaves out. Version 0.3.0, with twelve agents and seven skills, was estimated at 1,063 tokens.

Except for the refactoring task, all live measurements below were made with the larger versions. They have not been repeated since.

### Retrieval benchmark (no model)

`node tests/scenario/retrieval.mjs`: a test fails in one module because of a defect in another, among 40 unrelated modules. Fixed procedures collect what is needed to see the cause.

| Relevant files | Procedure | Files | Lines | Source bytes | Index output bytes |
|---|---|---|---|---|---|
| Small (5 to 14 lines) | Read everything | 85 | 3,003 | 83,577 | 0 |
| | Follow imports, whole files | 4 | 39 | 1,171 | 0 |
| | Index | 4 | 19 | 659 | 896 |
| With 60 unrelated helpers each | Read everything | 85 | 4,083 | 109,743 | 0 |
| | Follow imports, whole files | 4 | 1,119 | 27,337 | 0 |
| | Index | 4 | 19 | 659 | 896 |

All three reach the cause. What this shows:

- With **small files and a clear trace, the index does not help**: 1,555 bytes in total against 1,171 for simply following the imports.
- With **larger files it helps**, because it returns line ranges.
- "Read everything" is an upper bound, not how Claude Code normally works. Claude also searches and reads partial files, so the middle row is pessimistic for large files.

After the known fix, the linked test passes and the refresh parses one file.

### Engine speed

172 published Rust crates in one folder: 5,956 files, 1.54 million lines, 96,898 symbols, 54 MB database.

| Operation | Time |
|---|---|
| Full index | 26 to 39 s |
| Refresh, nothing changed, all files hashed | 1.8 to 1.9 s |
| Refresh, one file changed, all files hashed | 2.4 s |
| Quick status, as in the hook | 1.3 s |
| Symbol or caller query | 0.4 s |

### Claude fixing the bug (live)

`node tests/scenario/live.mjs easy 2 sonnet`: the second scenario above, with claude-sonnet-5-6 and engine 0.1.0. Two runs per arm, both shown.

| Arm | Fixed, tests pass | Unrelated modules seen | Index used | Index afterwards | Tool output, characters | Input tokens, cached included | Output tokens |
|---|---|---|---|---|---|---|---|
| Without plugin | 2 of 2 | 0 | n/a | n/a | 31,642 / 9,525 | 341,226 / 331,114 | 1,056 / 1,402 |
| Plugin installed, not mentioned | 2 of 2 | 0 | 0 of 2 | STALE | 33,830 / 24,444 | 232,033 / 324,821 | 1,923 / 1,072 |
| `debug` skill called | 2 of 2 | 0 | 2 of 2 | FRESH | 22,181 / 34,179 | 329,554 / 392,298 | 1,290 / 1,778 |

What this shows:

- **No token saving was demonstrated.** With the skill, input was higher on average than without the plugin (361,000 against 336,000). Two runs per arm that vary this much cannot settle a difference either way.
- **Accuracy was equal.** Every completed run found the cause. The bug is easy: a clear stack trace and a short import chain, which Claude follows well unaided.
- **Installing the plugin did not make Claude use it** on this task. Call the skill when you want the index workflow.
- Claude often still reads whole files after getting line ranges.

An earlier version of the `debug` skill listed the index commands as separate steps, and Claude skipped them. They are now part of the commands that run the tests.

### Harder tasks (live)

About 1,200 synthetic files with hundreds of functions that share names with the relevant ones; claude-sonnet-5-6; three runs per arm; means. Engine 0.2.0.

**Wrong number in a report**, no useful stack trace, cause five files away (`live.mjs report 3 sonnet`):

| Arm | Correct minimal fix | Index commands per run | Tool output, characters | Input tokens | Output tokens | USD |
|---|---|---|---|---|---|---|
| Without plugin | 3 of 3 | n/a | 24,695 | 404,228 | 2,106 | 0.167 |
| Plugin installed | 3 of 3 | 1, 1, 1 | 17,980 | 443,083 | 2,158 | 0.164 |
| `debug` skill called | 3 of 3 | 7, 5, 4 | 20,124 | 425,956 | 2,334 | 0.170 |

**Every caller of one `normalize` among hundreds**, including re-exports and aliases (`live.mjs callers 3 sonnet`):

| Arm | Callers found | Wrong | Index commands tried per run | Tool output, characters | Input tokens | Output tokens | USD |
|---|---|---|---|---|---|---|---|
| Without plugin | 23 of 23, three times | 0 | n/a | 20,286 | 338,289 | 2,068 | 0.148 |
| Plugin installed | 23 of 23, three times | 0 | 1, 0, 1 | 31,926 | 370,125 | 2,168 | 0.179 |
| `codebase-index` skill called | 23 of 23, three times | 0 | 2, 1, 2 | 33,348 | 367,289 | 2,702 | 0.192 |

What this shows:

- **No benefit from the plugin was found on these synthetic tasks.** Accuracy was equal everywhere. Input tokens were 5 to 10% higher with it, and the caller task cost 21 to 30% more.
- On the report task tool output fell by about a fifth to a quarter, but fixed plugin context and extra turns used that up.
- On the caller task only two of the six plugin sessions got an answer from the index, both with the skill. In each, the first answer listed all 23 callers. Claude then checked everything again with Grep. That is sensible, since the index calls its own links unconfirmed, but it means paying twice: these were two of the most expensive sessions (0.221 and 0.190 USD).
- The other four did not test the index: one never called it, one only asked for help text, and **in two the shell reported `command not found`** although the plugin was loaded. Both failures came within about a minute while six sessions ran at once. The cause is UNKNOWN; load on the machine is a guess. Claude completed the task with Grep.
- On the report task the "plugin installed" sessions got only a usage error from their single index command.
- Three runs per arm are too few to call small differences real.

`--in` was added after a dry run without a model showed that the caller question was otherwise unanswerable (822 rows), so that task is not an independent test of it. `query find` was added after these runs, because Claude tried free-text queries that were then rejected; its effect has not been measured.

### A real project (live)

A private Next.js application: 320 indexed files, 62,000 lines, no test suite. claude-sonnet-5-6, two runs per arm, means, engine 0.2.0 unchanged during the runs. The harness is not included because it contains that project's code.

**All callers of one function used in 56 files.** The answer key (90 functions) came from the TypeScript compiler, not from the index.

| Arm | Found | Wrong | Tool calls | Input tokens | Output tokens | USD |
|---|---|---|---|---|---|---|
| Without plugin | 90 of 90, twice | 0 | 6, 8 | 256,883 | 4,999 | 0.200 |
| Plugin installed | 90 of 90, twice | 0 | 9, 9 | 356,237 | 6,294 | 0.241 |
| `codebase-index` skill called | 90 of 90, twice | 0 | 3, 4 | 150,003 | 4,453 | 0.175 |

**A real past bug** (an export showed "undefined"), history removed:

| Arm | Fixed | Tool output, characters | Input tokens | Output tokens | USD |
|---|---|---|---|---|---|
| Without plugin | 2 of 2 | 41,473 | 330,092 | 2,868 | 0.196 |
| Plugin installed | 2 of 2 | 16,948 | 275,459 | 3,105 | 0.162 |
| `debug` skill called | 2 of 2 | 21,207 | 419,897 | 5,540 | 0.221 |

What this shows:

- **First clear gain: the wide caller lookup with the skill.** 42% fewer input tokens and 13% lower cost than without the plugin, in both runs.
- The same lookup without the skill was the most expensive arm. Claude left out `--in` and got 20 of 93 rows. Caller lists now show 100 rows by default; the effect of that has not been measured.
- For the small bug, a free-word search was enough (17% cheaper). The full `debug` procedure cost 13% more than no plugin.
- The index had missed one caller, imported through a tsconfig alias. Claude's Grep check found it. Aliases are supported since 0.3.0.
- Two runs per arm: only the first result is large and consistent enough to act on.

### Index accuracy against the TypeScript compiler (no model)

Same project, engine 0.3.0, every exported function or component with at least one call: 105 declarations, 254 call sites. `query callers --in` returned 254 locations, all correct, none missing. This is one project in one language, and it covers static calls only.

### Refactoring (live, synthetic)

`live.mjs refactor 2 sonnet` with two sessions at a time, claude-sonnet-5-6, plugin 0.5.0, two runs per arm, means. One of hundreds of functions named `normalize` is renamed and gets a new signature. It has 23 callers, some through a re-export, a namespace or an alias, plus one use as a callback, one test and one document. The visible test covers only the declaration; a hidden check runs every user.

| Arm | Users correct | Callback, docs, tests | Wrong files changed | Tool output, characters | Input tokens | Output tokens | USD |
|---|---|---|---|---|---|---|---|
| Without plugin | 23 of 23, twice | all correct | 0 | 49,994 | 669,699 | 15,594 | 0.426 |
| Plugin installed | 23 of 23, twice | all correct | 0 | 44,849 | 635,456 | 15,085 | 0.408 |
| `refactor` skill called | 23 of 23, twice | all correct | 0 | 54,626 | 588,020 | 16,361 | 0.439 |

**No clear benefit.** Input was 12% lower with the skill and cost 3% higher. About 50 edits dominate the cost, and finding the users is a small part. In the transcripts read, Claude first wrote one script for all edits, which this unattended test did not permit, and then edited file by file. With permission to run scripts the numbers would differ in every arm.

### Automatic index (live, one run)

Plugin 0.6.0, claude-sonnet-5-6, the synthetic project with 1,227 indexed files and no index at the start. Asked in plain words who uses `normalize`, without naming a skill, Claude used the index that had been built meanwhile, checked with Grep, and answered 23 correctly (165,094 input tokens, 0.09 USD). In a second session a changed file was picked up without a command. This shows that the mechanism works, not that it saves tokens.

## When it is worth using

- Yes: "who uses this", impact of changing a shared function, in a project with many call sites. Call the `codebase-index` skill.
- Probably not: small repositories, or bugs with a clear trace.

## Not measured

Very large real repositories; languages other than JavaScript; long sessions with several tasks; smaller models or restricted search tools. Synthetic code is regular and easy to grep, which favours working without an index.

The live script uses your plan or API credit. The runs in the tables above were reported as 1.03, 1.50, 1.56, 2.39 and 2.55 USD.

`stats` shows files parsed, run counts and durations for your own repository. Bytes and lines are not tokens.
