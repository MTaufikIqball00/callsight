#!/usr/bin/env python3
"""Sharpe-ratio inference for a series of per-period net returns.

    python quantstats.py returns.csv [--column NAME] [--periods 252]
                         [--trials N] [--trial-sd SD] [--lags L] [--json]

Standard library only. The input has one return per line (0.01 = 1%), or a CSV
with a header and --column. "-" reads standard input. No data leaves the machine.
"""
import argparse
import csv
import json
import math
import sys
from statistics import NormalDist

N01 = NormalDist()
EULER = 0.5772156649015329


def moments(x):
    """Mean, sample sd, skewness, raw kurtosis."""
    n = len(x)
    if n < 3:
        raise ValueError("need at least 3 returns")
    m = math.fsum(x) / n
    d = [v - m for v in x]
    v = math.fsum(e * e for e in d) / n
    if v <= 1e-24 * max(1.0, m * m):
        raise ValueError("returns do not vary: the Sharpe ratio is undefined")
    g = math.fsum(e**3 for e in d) / n / v**1.5
    k = math.fsum(e**4 for e in d) / n / v**2
    return m, math.sqrt(v * n / (n - 1)), g, k


def sharpe_se(sr, n, skew=0.0, kurt=3.0):
    return math.sqrt(max(1 - skew * sr + (kurt - 1) / 4 * sr * sr, 1e-12) / (n - 1))


def psr(sr, n, skew=0.0, kurt=3.0, benchmark=0.0):
    """Probability that the true per-period Sharpe ratio exceeds the benchmark."""
    return N01.cdf((sr - benchmark) / sharpe_se(sr, n, skew, kurt))


def expected_best(trials, sd):
    """Expected largest Sharpe ratio among independent trials without skill."""
    if trials <= 1:
        return 0.0
    return sd * ((1 - EULER) * N01.inv_cdf(1 - 1 / trials) + EULER * N01.inv_cdf(1 - 1 / (trials * math.e)))


def min_track_record(sr, skew=0.0, kurt=3.0, benchmark=0.0, confidence=0.95):
    """Periods needed before PSR reaches the confidence; infinite without an edge."""
    if sr <= benchmark:
        return math.inf
    z = N01.inv_cdf(confidence)
    return 1 + (1 - skew * sr + (kurt - 1) / 4 * sr * sr) * (z / (sr - benchmark)) ** 2


def newey_west_t(x, lags):
    """t-statistic of the mean, robust to autocorrelation (Bartlett weights)."""
    n = len(x)
    m = math.fsum(x) / n
    d = [v - m for v in x]
    s = math.fsum(e * e for e in d)
    for j in range(1, min(lags, n - 1) + 1):
        s += 2 * (1 - j / (lags + 1)) * math.fsum(a * b for a, b in zip(d[j:], d))
    return m / math.sqrt(s / n / n)


def max_drawdown(x):
    """Largest peak-to-trough loss of compounded wealth, as a fraction."""
    wealth = peak = 1.0
    worst = 0.0
    for r in x:
        wealth *= 1 + r
        peak = max(peak, wealth)
        worst = max(worst, 1 - wealth / peak)
    return worst


def purged_folds(n, folds, horizon=1, embargo=0):
    """Yield (train, test) index lists. The label of sample i covers i..i+horizon-1."""
    if not 2 <= folds <= n or horizon < 1 or embargo < 0:
        raise ValueError("need 2 <= folds <= n, horizon >= 1, embargo >= 0")
    for f in range(folds):
        a, b = f * n // folds, (f + 1) * n // folds
        train = [i for i in range(n) if i + horizon <= a or i >= b + horizon - 1 + embargo]
        yield train, list(range(a, b))


def analyse(x, periods=252, trials=1, trial_sd=None, lags=None):
    n = len(x)
    m, sd, g, k = moments(x)
    sr = m / sd
    year = math.sqrt(periods)
    if lags is None:
        lags = int(4 * (n / 100) ** (2 / 9))
    # Without the spread of the trials' Sharpe ratios, use pure estimation noise.
    hurdle = expected_best(trials, trial_sd / year if trial_sd is not None else 1 / math.sqrt(n - 1))
    return {
        "observations": n,
        "years": n / periods,
        "mean_annual": m * periods,
        "volatility_annual": sd * year,
        "sharpe_annual": sr * year,
        "sharpe_se_annual": sharpe_se(sr, n, g, k) * year,
        "skewness": g,
        "kurtosis": k,
        "t_newey_west": newey_west_t(x, lags),
        "lags": lags,
        "psr": psr(sr, n, g, k),
        "trials": trials,
        "best_of_unskilled_trials_annual": hurdle * year,
        "deflated_sharpe": psr(sr, n, g, k, hurdle),
        "min_track_record_years": min_track_record(sr, g, k) / periods,
        "max_drawdown": max_drawdown(x),
    }


def read(path, column):
    with (sys.stdin if path == "-" else open(path, encoding="utf-8-sig", newline="")) as f:
        rows = [r for r in csv.reader(f) if any(c.strip() for c in r)]
    if not rows:
        raise ValueError("no data")
    i, first = 0, 1
    if column is not None:
        if column not in rows[0]:
            raise ValueError(f"no column {column!r}; found {rows[0]}")
        i, rows, first = rows[0].index(column), rows[1:], 2
    elif len(rows[0]) > 1:
        raise ValueError("several columns: choose one with --column")
    out = []
    for line, r in enumerate(rows, first):
        try:
            v = float(r[i])
        except (ValueError, IndexError):
            if line == 1:  # header of a single-column file
                continue
            raise ValueError(f"row {line}: not a number") from None
        if not math.isfinite(v) or v < -1:
            raise ValueError(f"row {line}: {v} is not a valid return")
        out.append(v)
    return out


def main():
    p = argparse.ArgumentParser(description="Sharpe-ratio inference for per-period net returns")
    p.add_argument("file")
    p.add_argument("--column")
    p.add_argument("--periods", type=float, default=252, help="periods per year (default 252)")
    p.add_argument("--trials", type=int, default=1, help="variants tried, including abandoned ones")
    p.add_argument("--trial-sd", type=float, help="standard deviation of the trials' annual Sharpe ratios")
    p.add_argument("--lags", type=int, help="Newey-West lags; at least the holding period minus 1")
    p.add_argument("--json", action="store_true")
    a = p.parse_args()
    if a.periods <= 0 or a.trials < 1 or (a.lags or 0) < 0 or (a.trial_sd or 0) < 0:
        p.error("periods > 0, trials >= 1, lags >= 0 and trial-sd >= 0 are required")
    try:
        r = analyse(read(a.file, a.column), a.periods, a.trials, a.trial_sd, a.lags)
    except (OSError, ValueError) as e:
        sys.exit(f"error: {e}")
    if a.json:
        print(json.dumps({k: None if isinstance(v, float) and math.isinf(v) else v for k, v in r.items()}, indent=1))
        return
    for k, v in r.items():
        print(f"{k:32} {v:.4f}" if isinstance(v, float) else f"{k:32} {v}")
    if a.trials == 1:
        print("note: --trials 1 assumes that no other variant was ever tried")
    elif a.trial_sd is None:
        print("note: trials treated as independent with pure estimation noise; pass --trial-sd if known")


if __name__ == "__main__":
    main()
