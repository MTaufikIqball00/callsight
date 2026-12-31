# Data science checklist

**Before analysis.** Grain of each table; key uniqueness; row counts before and after every join; time zones, units and encodings; sentinel values such as -1, 0 or 1970-01-01; definitions that changed over time.

**Missing data.** Quantify by column and by group. Ask why: at random, dependent on observed values, or on the missing value itself. State the consequence of dropping or imputing.

**Choosing a test**

| Question | Usual start | Watch for |
|---|---|---|
| Two means | Welch's t-test | strong skew with small samples |
| Two proportions | difference with interval | small expected counts: exact test |
| Paired | paired test | treating pairs as independent |
| Several groups | ANOVA or regression, then corrected comparisons | uncorrected pairwise tests |
| Association | correlation plus scatter plot | outliers, nonlinearity, Simpson's paradox |
| Counts, rates | Poisson or negative binomial | overdispersion |

Repeated measures and clustered data are not independent: use a mixed model or cluster-robust errors.

**Experiments.** Set metric, minimum effect, power and stopping rule in advance. Check the sample ratio. Do not stop at the first significant look unless the design allows it. Unit of randomisation equals unit of analysis.

**Causation.** Needs randomisation or an explicit identification argument with its assumptions. List plausible confounders. Do not adjust for variables affected by the treatment.

**Forecasting.** Rolling-origin validation, comparison with naive and seasonal-naive, prediction intervals, only features known at prediction time.

**Anomalies.** Decide what counts as one and what happens next. Check known events and pipeline faults before calling it real.

**Reporting.** Effect with interval, sample size, exclusions and why, exploratory or confirmed. Axes labelled, bar charts start at zero. Results reproducible from raw data by script. Aggregate or mask personal data.
