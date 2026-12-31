---
name: performance
description: "Investigates slow responses, high CPU or memory, slow queries, I/O or inference bottlenecks by measuring first. Use when something is slow or resource-hungry, or to check a claimed speed-up."
allowed-tools: Bash(engineering-intelligence *)
---

# Performance

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. **Define it.** Which operation, which metric (p95 latency, throughput, peak memory), current value, target, data size.
2. **Baseline.** Measure before changing anything: same machine, build type and data; warm up; several runs; record the median and the spread. Optimised builds only. If it cannot be measured here, say so and present results as INFERRED.
3. **Profile.** Use the stack's profiler or the database's query plan. Do not pick a hotspot by reading code.
4. **Explain it.** Use `query symbol` and `query callers` to reach the hot path and read it. Name the mechanism: N+1 queries, missing index, quadratic loop, lock contention, serial I/O, needless copies, cold cache.
5. **Change one thing** and measure it the same way.
6. **Keep it only if** the gain is clearly larger than the spread and the tests still pass. Otherwise revert and say so.

Report baseline, result, conditions, number of runs, and what got worse (memory, complexity, staleness). A microbenchmark gain is not a production gain. Techniques: `${CLAUDE_PLUGIN_ROOT}/references/performance-engineering.md`.
