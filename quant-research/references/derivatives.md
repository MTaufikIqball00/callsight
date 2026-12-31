# Derivatives and numerical methods

## Pricing identities

- No arbitrage (in the precise sense, NFLVR) is equivalent to an equivalent martingale measure for discounted prices; it is unique only in complete markets.
- **Black–Scholes PDE:** V_t + ½σ²S²V_SS + (r − q)SV_S − rV = 0.
- **Hedging error:** delta-hedging at implied volatility σ_i while σ_r is realised earns ½Γ S²(σ_r² − σ_i²) dt. A trader long gamma is paid for realised above implied volatility, weighted by gamma along the path.
- **Breeden–Litzenberger:** risk-neutral density = e^{rT} ∂²C/∂K².
- **Dupire:** σ²(K,T) = [C_T + (r − q)K C_K + qC]/(½K²C_KK).
- **Heston:** Feller condition 2κθ > ξ² keeps variance positive; calibrated parameters often violate it. Use the characteristic-function form without branch-cut jumps ("little trap").

## Volatility surfaces

Total implied variance w(k,T) = σ²T, k = log(K/F). Without static arbitrage: w does not decrease in T at fixed k; the density in k is non-negative (butterfly condition); |∂w/∂k| ≤ 2 asymptotically (Lee). Fit in w, check these on a grid, and weight by vega or bid–ask width. A good fit with arbitrage is a bad fit.

## Monte Carlo

- Error falls as 1/√n: always print the standard error. Variance reduction: antithetic, control variate (coefficient cov/var), stratification, importance sampling, randomised quasi-Monte Carlo.
- Euler has strong order ½ and weak order 1; Milstein has strong order 1. Barriers need a Brownian-bridge correction.
- Greeks: pathwise for continuous payoffs, likelihood ratio for discontinuous ones, bumping with common random numbers. Pathwise delta of a digital is wrong (zero).
- American options: regression methods give a low bound when the policy is applied to fresh paths; a dual martingale gives the high bound.

## PDE and transforms

- Explicit schemes need Δt ≲ Δx²/σ² in log-price. Crank–Nicolson is second order but oscillates near kinks: start with a few implicit steps (Rannacher).
- Early exercise is a linear complementarity problem (PSOR or penalty).
- COS or FFT methods are fast given a characteristic function; check truncation range and put–call parity.

## Calibration

Ill-posed: several parameter sets fit equally well. Use several starts, regularise towards the previous day, look at the Jacobian's singular values, and judge by stability and hedging error out of sample, not by fit alone.
