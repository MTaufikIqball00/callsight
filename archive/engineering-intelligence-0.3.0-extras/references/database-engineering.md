# Database checklist

**Modelling.** Constraints express invariants: primary, foreign, unique, check, not null. Money as decimal or integer minor units. Timestamps with time zone. Denormalise for a measured read problem and define who maintains the copy.

**Indexes.** Equality columns first, then range or sort. Partial and covering indexes where they fit the query. Functions and implicit casts on a column defeat its index. Each index slows writes; find unused ones from statistics.

**Reading a plan.** Large gap between estimated and actual rows: statistics or correlated predicates. Sequential scan on a selective filter: missing or unusable index. Nested loop with a big outer side. Sorts or hashes spilling to disk. Rows removed by filter far above rows returned.

**Query problems.** N+1, `OFFSET` on deep pages (use keyset), `NOT IN` with nulls, unbounded result sets, `SELECT *` over wide rows, `OR` across columns.

**Transactions.** Know the engine's default isolation. Lost update: atomic update, `SELECT ... FOR UPDATE` or version column. Write skew: serialisable, or lock a common row. Check-then-insert: unique constraint with upsert. Deadlock: fixed order, short transactions, retry.

**Migrations**
1. Expand: add nullable or defaulted structures. Check whether this version rewrites the table.
2. Deploy code that writes both.
3. Backfill in small batches, restartable, watching replication lag.
4. Validate, then switch reads.
5. Contract in a later release.

Create indexes online where supported. Set a lock timeout. Renaming or dropping a column breaks running old code. Rehearse on production-sized data.

**NoSQL.** Model by access pattern. Avoid hot partitions. State the consistency level per operation. Unbounded documents and arrays fail late.

**Operations.** Backups count once a restore has been timed. Know the recovery point and time objectives. Replicas lag: read-your-own-writes needs the primary. Pool size follows database capacity, not application threads.

Destructive statements need approval, a verified backup and a `SELECT` with the same predicate first.
