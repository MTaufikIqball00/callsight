# Testing checklist

**Level.** Unit for logic with branches, integration for queries, serialisation and framework wiring, end-to-end for a few critical journeys. Use the lowest level that can show the failure.

**Cases.** Empty, one, many, maximum, just beyond; null and missing; duplicates; unicode; time zones and daylight saving; permission denied; dependency slow, failing or returning rubbish; concurrent and repeated calls.

**Good tests.** One reason to fail, a name that states behaviour, no dependence on order, real time, network or randomness without a fixed seed. Assert outcomes, not call sequences. Mock what you do not own at its edge; mocking your own code hides integration faults.

**Prove it.** Break the code or revert the fix, watch the test fail, restore. A test that has never failed proves little.

**Regression tests** reproduce the reported case with the smallest input and mention the cause.

**Property-based tests** suit parsers, encoders, calculations and state machines: round trip, idempotence, comparison with a simple reference, invariants.

**Flakiness causes.** Fixed sleeps, shared databases or ports, test order, real clocks, unordered collections, leaked async work, resource limits in CI. Reproduce by looping or shuffling, then remove the cause.

**Coverage** shows what never ran, not what is correct. Quote a figure only from a tool run, with its command.

**Reporting.** Exact command, counts of passed, failed and skipped, pre-existing failures listed separately, anything not run and why.
