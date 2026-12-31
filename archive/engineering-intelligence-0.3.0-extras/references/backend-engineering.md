# Backend checklist

**Input.** Validate type, range, length and unknown fields at the boundary. Limit body size and page size. Parse into typed values once.

**Authorisation.** Checked on the server, per object, for every operation including lists, exports and background jobs. Tenant filter in the query, not after it.

**Transactions.** One business invariant per transaction. No network calls or user waits inside. Read-modify-write needs an atomic statement, a lock, or a version check. Consistent lock order. Handle serialisation failures by retrying the whole transaction.

**Concurrency.** Name the shared state and what protects it. Bound pools, queues and fan-out. Propagate cancellation. In async code, no blocking calls on the event loop and no lock held across an await unless intended.

**Idempotency and retries.** Creation and payment endpoints accept a key. Retry only idempotent work, with backoff, jitter and a cap. Consumers tolerate duplicates and reordering. Failed messages go somewhere visible.

**Errors.** Stable codes for clients, details in logs with a request identifier. Do not turn unknown failures into success or a generic 200.

**Caching.** Key includes everything the value depends on, tenant included. Define invalidation, TTL and stampede behaviour.

**By runtime**
- Rust: `unwrap` on external input, blocking in async tasks, guards held across `.await`, cancellation at await points.
- Python: mutable defaults, blocking calls in async code, GIL-bound CPU work, session scope of the ORM.
- Go: ignored errors, goroutine leaks, missing context, nil maps, data races (`go test -race`).
- Java: transactions bypassed by self-invocation, lazy loading outside the session, unbounded executors.
- Node.js: unhandled rejections, event-loop blocking, floating promises, prototype pollution.
