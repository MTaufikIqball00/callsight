# Debugging methodology

**Pick the approach by symptom**

| Symptom | Start with |
|---|---|
| Exception with trace | Deepest frame in the repository, then where its bad input came from |
| Wrong result, no error | Compare a good and a bad input; find the first differing intermediate value |
| Worked before | `git log` on the affected files; `git bisect` with a scripted check |
| Intermittent | Shared state, time, ordering, resource limits. Loop it to get a failure rate first |
| Only in one environment | Differences in version, configuration, data, locale, time zone, file-system case, permissions |
| Hangs | Stack dump of all threads or tasks; look for lock order, missing timeout, exhausted pool |
| Test passes alone, fails in the suite | Leaked state; bisect the test order |
| Memory grows | Two heap snapshots, compare retained objects |

**Test a hypothesis.** Write: "If X is the cause, then Y will happen when I do Z." Choose the Z that would separate it from the next most likely cause. A fix that works without explaining the symptom is not a diagnosis.

**Instrument** at the boundary where good becomes bad, halving the distance each time. Remove temporary logging afterwards, and never log secrets.

**Traps**

- Fixing the place that crashed when the invalid value was created earlier.
- Trusting line numbers from another build, a source map or generated code.
- Stale artefacts: caches, compiled output, an old container, the wrong virtual environment.
- Swallowed errors that hide the first failure. Read the log from its start.
- Two defects at once. If the evidence contradicts itself, consider it.

**The fix is done when** the original reproduction passes, a regression test fails without the fix, related tests pass, and every observed symptom is explained.
