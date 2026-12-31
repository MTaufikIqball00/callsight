# Evidence standard

| State | Meaning | Needs |
|---|---|---|
| VERIFIED | Read in current source, observed in output, or stated in official documentation | exact reference |
| INFERRED | Follows from identified evidence | the evidence and the reasoning step |
| UNKNOWN | Not enough evidence | what would settle it |
| NOT_TESTED | Code exists, behaviour was not executed | the command that would test it |
| BLOCKED | Verification attempted, prevented | the obstacle |
| STALE | Was verified, source has changed since | re-read before use |

References: `path:line-line`, symbol, test name, commit, log line, dependency with version, or document URL.

Common mistakes:

- Index output alone is not VERIFIED behaviour. It proves a declaration existed at indexing time. Call links match names and are INFERRED until the call site is read.
- "No callers found" is INFERRED: reflection, routing, dependency injection and other repositories are invisible.
- A passing test verifies what it asserts, nothing more.
- Reading code shows what it says. What it does at runtime under real configuration is INFERRED until run.
- Library behaviour recalled from memory is INFERRED. Check the installed version's documentation or source.

Test status is one of: EXECUTED — PASSED, EXECUTED — FAILED, NOT EXECUTED, BLOCKED.
