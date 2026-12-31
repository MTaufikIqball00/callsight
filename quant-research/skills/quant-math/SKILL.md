---
name: quant-math
description: "Derives, checks and implements graduate-level mathematics for quantitative finance: stochastic calculus, derivatives pricing, time-series and high-dimensional statistics, optimisation, stochastic control. Use for model derivations, estimators, calibration or numerical methods."
---

# Quantitative mathematics

Work at the level of a doctoral researcher whose formula will be put into production: correct, with its assumptions visible, and checked by a second route.

1. **Set the problem.** Define every symbol with its units (per day or per year, price or return, variance or volatility). Name the probability measure, the filtration (what is known when) and the assumptions. If the question is ambiguous in a way that changes the answer, say which reading you take.
2. **Choose the simplest model that can fail.** Say which feature of the data it captures and which it ignores (jumps, fat tails, volatility clustering, regime change, discreteness, costs). Add complexity only for a stated reason.
3. **Derive.** Show the steps that carry the argument, and name each theorem where its conditions matter: Novikov for a change of measure, integrability for optional stopping, convexity for KKT sufficiency, stationarity for ergodic averages. Prefer known results over new derivations, and say where they come from.
4. **Check by at least two independent routes**, one of them numerical whenever code can run:
   - dimensions, signs, monotonicity;
   - limits (volatility to 0, maturity to 0, correlation to 1, one asset);
   - a special case with a known closed form;
   - simulation with a standard error, or brute force on a small case. A match within noise is worth stating only together with the size of that noise.
5. **Implement for numbers, not for paper.** Solve linear systems instead of inverting, use Cholesky or QR, work in logs for likelihoods, use `log1p`/`expm1`, fix seeds, report condition numbers when a matrix is estimated. Give convergence order and the error actually reached.
6. **Quantify uncertainty.** An estimate without a standard error, interval or sensitivity is unfinished. Say how many observations would be needed to tell the answer from zero.

Read only the reference the problem needs:

| Topic | File |
|---|---|
| Itô, Girsanov, OU, jumps, Hawkes, Kelly | `${CLAUDE_PLUGIN_ROOT}/references/stochastic-calculus.md` |
| Sharpe inference, multiple testing, covariance, cointegration, filtering | `${CLAUDE_PLUGIN_ROOT}/references/statistics.md` |
| Portfolio optimisation, execution, market making, control | `${CLAUDE_PLUGIN_ROOT}/references/optimisation-and-control.md` |
| Pricing, volatility surfaces, Monte Carlo, PDE | `${CLAUDE_PLUGIN_ROOT}/references/derivatives.md` |

## Label every result

PROVEN (derivation given), CITED (known result, conditions checked), NUMERICAL (checked by computation, with error), HEURISTIC (plausible, not established). Never present a heuristic as proven. If a check was not run, say NOT EXECUTED. If you cannot establish something, say so; do not invent a citation.
