# Architecture checklist

**Boundaries.** Each module has one reason to change and one owner for its data. Dependencies point towards stable, domain-level code. No cycles between modules. Callers need no knowledge of internals.

**Coupling signals, measurable here**
- Files that always change together: `git log --format= --name-only`, counting pairs.
- High fan-in and frequently changed: `map --impact` with `git log --oneline -- <path> | wc -l`.
- Tables written by more than one service.
- Shared libraries that force joint releases.

**Contracts.** Explicit schema, versioning and compatibility policy. Additive changes first. Known consumers. Defined errors, pagination, limits and idempotency.

**Distributed systems.** For every remote call: timeout, retry policy, idempotency key, behaviour when the other side is down. No dual writes without an outbox or reconciliation. State the consistency each user-visible action needs. Prefer one deployable until a concrete need (scaling, isolation, ownership) argues otherwise.

**Scalability.** Find the first bottleneck with numbers. Ask what grows with users, data and tenants. Stateless compute, bounded queues, backpressure.

**Patterns** earn their place by removing a present problem. An interface with one implementation, or a layer that only forwards, is a cost.

**Migration.** Strangler approach, parallel run with comparison, feature flags, expand and contract. Define how to detect a wrong result and how to return.

**Decision record.** Decision, date, context, reason, alternatives with why not, impact, evidence. Record it when it is made; do not reconstruct reasons later.
