# Quant Research

A Claude Code plugin with two skills for quantitative finance. It does not need the index engine of the other plugin in this repository.

| Skill | For |
|---|---|
| `quant-math` | Derivations, estimators, calibration and numerical methods: stochastic calculus, statistics, optimisation, control, derivatives |
| `quant-trading` | Building and reviewing strategies and backtests: leakage, overfitting, costs, capacity, sizing, execution, risk |

```bash
claude --plugin-dir ./quant-research                                      # one session only
claude plugin install quant-research@engineering-intelligence-local       # after adding the marketplace
```

Examples: `/quant-research:quant-math derive the exact transition density of an OU process and check it by simulation`, `/quant-research:quant-trading review backtest.py`.

## Statistics tool

```bash
python scripts/quantstats.py returns.csv --periods 252 --trials 40
```

Sharpe ratio with standard error, Newey-West t-statistic, probabilistic and deflated Sharpe ratio, minimum track record, drawdown. `purged_folds` in the same file splits data for overlapping labels. Python 3 standard library, no network access.

## What has been checked

- `python -m unittest discover tests`: 10 tests. In simulation without skill, the probabilistic Sharpe ratio passes 95% about 5% of the time, and the deflated one still does after picking the best of 20 variants.
- The main formulas in the references were compared with simulation or brute force once, on 2026-12-31: OU, AR(1) bias, Hawkes, jump compensator, Kelly, Sharpe standard error, Marchenko-Pastur, Almgren-Chriss, Kyle, Roll, Dupire, Breeden-Litzenberger, delta-hedging error, capacity. The Avellaneda-Stoikov spread was checked only in its limit for small risk aversion.
- NOT EXECUTED: whether Claude gives better answers with these skills than without them.

## Limits

The methods are from public literature. The plugin does not contain, and does not claim to know, how any trading firm works. It is research support, not investment advice, and the skills tell Claude never to place live orders or handle broker keys. A strategy that passes every check here can still lose money.

License: [MIT](../engineering-intelligence/LICENSE).
