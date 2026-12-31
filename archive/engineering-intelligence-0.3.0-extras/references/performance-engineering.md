# Performance checklist

**Method.** Goal, baseline, profile, one change, re-measure, keep or revert. Hold hardware, build, data and concurrency constant. Report median and spread; for latency p50, p95, p99, not the mean. Load generators that wait for responses hide queueing (coordinated omission).

**Where to look**

| Observation | Likely area | Tool type |
|---|---|---|
| CPU at limit | algorithm, serialisation, regex, logging | sampling profiler, flame graph |
| CPU idle, slow | I/O, locks, pool exhaustion, remote calls | tracing, off-CPU profile, thread dump |
| Slower as data grows | missing index, N+1, quadratic loop | query plan, query count per request |
| Slower as concurrency grows | contention, pool or connection limits | lock profile, saturation metrics |
| Periodic pauses | garbage collection, compaction, cron | GC log, timeline |
| Slow first request | cold start, connection setup, empty cache | trace of first and second request |

**Remedies, usual order.** Stop doing unneeded work; batch; better algorithm or index; parallelise independent I/O with a bound; cache with defined invalidation; then low-level tuning.

**Amdahl.** Halving something that takes 5% gains 2.5%. Check the share before optimising.

**Memory.** Peak against steady state, allocation rate, retained objects, unbounded caches and queues, whole-file reads that could stream.

**Network.** Round trips before bandwidth. Connection reuse, compression, pagination, payload size.

**Inference.** Separate queueing, prefill or preprocessing, and generation. Measure at real batch size and sequence length. Batching trades latency for throughput. Check quality again after quantisation or a smaller model.

**Benchmark traps.** Debug builds, results optimised away, warm caches in only one variant, tiny data, thermal throttling, other load on the machine, comparing single runs.
