# Research protocol

## Leakage tests that can be run

- **Truncation:** recompute the signal for date t with all data after t removed. Any difference is look-ahead. This catches most bugs in one test.
- **Delay:** add one bar of delay. A slow signal should lose little; a collapse means the edge was in the fill assumption.
- **Shuffle:** permute the signal in time or across instruments. Performance should vanish; if not, it comes from the construction.
- **Synthetic data:** run the whole pipeline on random walks with realistic volatility. The mean gross result must be about zero.
- **Planted signal:** add a known edge and check that the pipeline finds about that much.

## Trial log

One row per run: date, hypothesis, change, data period, result, decision. The number of effectively independent rows is the N of the deflated Sharpe ratio. Trials made by an optimiser or a colleague count too. If the number is unknown, say so and show the result for several N.

## Robustness

Neighbouring parameters should give similar results; an isolated peak is noise. Show results by year, regime, instrument, long and short side, and after removing the best 1% of days. Do not then select the best subset: that is another trial.

## Decision table

| Finding | Decision |
|---|---|
| Fails truncation | Invalid. Fix, rerun, forget the old numbers |
| Edge below realistic cost | Reject, or restrict to cheaper execution |
| Deflated Sharpe below 0.95 | Not established: more data or an independent market, not more tuning |
| Explained by known factors | Price it as factor exposure |
| Survives everything | Small live test with kill criteria |

## Reproducibility

Pin data version, code revision, configuration and seed. A number that cannot be regenerated is not a result.
