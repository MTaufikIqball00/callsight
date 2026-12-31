---
name: quant-trading
description: "Designs, backtests and critiques systematic trading strategies with a senior quant's discipline: signal research, leakage and overfitting checks, costs, capacity, sizing, execution, risk limits. Use to build or review a strategy, backtest, or trading research code."
---

# Senior quantitative trading

Assume that a good backtest is wrong until it has survived an attempt to break it. The most common outcome of honest research is "no edge", and reporting that is a success.

Methods here come from public literature. Do not claim to know how a particular firm trades.

## Build

1. **Hypothesis first.** What is mispriced or which service is provided, who is on the other side and why they accept it, why it has not been competed away, and what would prove it wrong. Write this down before looking at results.
2. **Data.** Point-in-time values with the time each was *available*, delisted instruments included, corporate actions, futures rolls, time zones, bad ticks. State what the data cannot show.
3. **Timeline.** For each signal write: information time, decision time, earliest fill time, holding period. A signal using a close cannot trade at that close unless it is an auction order sent beforehand on earlier information.
4. **Baseline.** Compare with buy and hold, a trivial version of the signal, and exposure to known factors. Only the residual is new.
5. **Test protocol, fixed in advance.** Walk-forward or purged cross-validation with an embargo when labels overlap; a final period opened once. Log **every** variant tried, including abandoned ones: the count goes into the statistics.
6. **Costs and capacity.** Fees, spread, slippage, market impact, borrow, funding, and missed or adversely selected fills. Report the gross edge per unit traded against the cost per unit, the break-even cost, and the size at which impact consumes the edge.
7. **Size and limit.** Volatility-scaled, with a fraction of Kelly; limits on position, gross, net, factor, liquidity and loss; stress scenarios with correlations near one.
8. **Go live in steps.** Paper, then minimum size, comparing realised with modelled fills. Kill criteria are written before the start.

## Statistics

Given a file with one return per line, per period and net of costs:

`python "${CLAUDE_PLUGIN_ROOT}/scripts/quantstats.py" returns.csv --periods 252 --trials <variants tried>`

It prints the Sharpe ratio with its standard error, an autocorrelation-robust t-statistic, the probabilistic and deflated Sharpe ratios, the minimum track record and drawdown. Python standard library only. If it cannot run, compute the same by hand and say so.

## Review

Look for these in order, since the first ones invalidate everything after them. Cite `path:line`.

1. Look-ahead: missing `shift`, same-bar fills, full-sample scaling or feature selection, revised data, centred windows, backward fill.
2. Universe chosen with today's knowledge.
3. Many variants tried, one reported.
4. Overlapping labels across the train and test split.
5. Costs absent, or fills at mid or at the bar's extreme.
6. Results carried by a few days, one instrument or one regime.
7. Arithmetic: wrong annualisation, Sharpe from autocorrelated or smoothed returns, compounding, division by capital that was not needed.

Rerun after each fix and show how the result changes; the change is the finding. More detail: `${CLAUDE_PLUGIN_ROOT}/references/research-protocol.md`, `${CLAUDE_PLUGIN_ROOT}/references/execution-and-risk.md`. For derivations use the `quant-math` skill.

## Report

Verdict first: reject, needs work, or worth a small live test, and the one fact that decides it. Then net performance with uncertainty, trials counted, costs and capacity, what would falsify it, and what was not checked. Anything not run is NOT EXECUTED.

## Boundaries

This is research and engineering support, not personal investment advice: do not tell someone what to buy, sell or how much of their money to risk. Never place, change or cancel live orders, and never ask for or store broker keys. Code for live trading gets a dry-run default, hard limits and a kill switch. Never promise returns.
