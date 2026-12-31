# Statistics for returns

## Sharpe ratio

Per-period SR = mean/sd, skewness g, raw kurtosis k (normal: 3), T observations:

- Standard error ≈ √[(1 − g·SR + (k − 1)/4·SR²)/(T − 1)]; for independent normal returns √[(1 + SR²/2)/T].
- **Time needed:** the t-statistic is about the annual Sharpe ratio times √years. A true Sharpe of 1 needs about 4 years for t = 2; a Sharpe of 0.5 needs 16.
- Annualise by √q only without autocorrelation. Otherwise use q/√(q + 2Σ_{j<q}(q − j)ρ_j) (Lo). Positive autocorrelation, as with smoothed or illiquid prices, makes √q too large.
- Autocorrelated or overlapping returns: Newey–West with at least horizon − 1 lags, or a block bootstrap.
- **Probabilistic SR:** Φ((SR − SR*)/SE), with SE from the first line.
- **Deflated SR:** the same with SR* = the expected best of N unskilled trials, sd(SR)·[(1 − γ)Φ⁻¹(1 − 1/N) + γΦ⁻¹(1 − 1/(Ne))], γ ≈ 0.5772. N is the number of effectively independent trials; correlated variants count for less.

## Multiple testing

Bonferroni/Holm control any false positive, Benjamini–Hochberg the false discovery rate (independent or positively dependent tests). Searching a literature or a large feature set calls for thresholds above t = 2; t ≈ 3 has been proposed for new factors. White's reality check or Hansen's SPA use the joint distribution of the variants.

## Cross-validation

A label over [t, t+h] shares information with neighbours. Purge training samples whose label window overlaps the test window and add an embargo after it. Scaling, imputation, feature selection and tuning belong inside the fold.

## Covariance

- With N assets and T observations of pure noise, eigenvalues of the sample covariance fill the band from σ²(1 − √(N/T))² to σ²(1 + √(N/T))² (Marchenko–Pastur, a large-matrix limit for N < T). An eigenvalue inside it cannot be told from noise.
- Sample covariance is singular if N ≥ T, and unusable for optimisation well before. Use shrinkage (Ledoit–Wolf), a factor model or eigenvalue clipping. Check out-of-sample risk of the resulting portfolio.
- Asynchronous prices bias correlations towards zero (Epps effect).

## Time series

- Regressing one random walk on another gives large t-statistics from nothing. Test for a unit root; regress levels only if cointegrated.
- Engle–Granger residual tests need their own critical values, not ordinary Dickey–Fuller ones, and depend on which variable is on the left. Johansen handles several relations. Choosing the pair from thousands is multiple testing.
- Volatility: GARCH(1,1) is stationary if α + β < 1; realised variance from very fine sampling is dominated by microstructure noise.
- Persistent predictors correlated with returns bias predictive regressions (Stambaugh).
- Kalman filter: use *filtered* values for trading; *smoothed* ones see the future.

## Signals

Information ratio ≈ IC·√breadth, for independent bets and no constraints; real breadth is far below the number of trades. With weak signals, regularise strongly and prefer simple combinations; an R² that looks impressive for short-horizon returns usually means leakage.
