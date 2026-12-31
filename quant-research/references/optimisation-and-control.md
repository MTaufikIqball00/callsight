# Optimisation and stochastic control

## Convex problems

KKT conditions are sufficient for convex problems, and necessary under a constraint qualification such as Slater. Write portfolio problems as QP or SOCP and use a solver that returns a dual certificate. Report the duality gap.

**Mean–variance.** max w'μ − (γ/2)w'Σw gives w = Σ⁻¹μ/γ. It magnifies errors in μ along low-variance directions. Remedies: shrink μ and Σ, constrain, penalise turnover, or use robust or Bayesian forms (Black–Litterman). Always compare with equal weight and inverse volatility.

**Costs.** Linear costs create a no-trade region. With quadratic costs and mean-reverting signals the optimum is to trade partly towards an aim portfolio that favours slowly decaying signals (Gârleanu–Pedersen).

## Execution: Almgren–Chriss

Sell X over [0,T], temporary impact η per unit rate, price volatility σ (price units), risk aversion λ. Minimise ∫(ηẋ² + λσ²x²) dt:

x(t) = X·sinh(κ(T − t))/sinh(κT), κ = √(λσ²/η).

λ → 0 gives a constant rate (TWAP). Linear permanent impact adds a cost that does not depend on the path. Empirically the impact of a whole order is close to Y·σ·√(Q/V), with σ and volume V over the same period and Y of order one: concave, not linear.

## Market making: Avellaneda–Stoikov

Mid-price volatility σ, inventory q, fill intensity A·e^{−kδ}, risk aversion γ, horizon T:

- reservation price r = s − qγσ²(T − t);
- total spread δᵃ + δᵇ = γσ²(T − t) + (2/γ)ln(1 + γ/k). (Approximation of the exact solution; as γ → 0 the spread tends to 2/k.)

It ignores adverse selection, queue position and tick size, which often dominate in practice.

## Microstructure

- **Kyle:** one period, value standard deviation s_v, noise volume s_u: λ = s_v/(2s_u).
- **Glosten–Milgrom:** ask = E[V | buy], bid = E[V | sell]; a spread exists without costs, purely from informed flow.
- **Roll:** spread = 2√(−cov(Δp_t, Δp_{t−1})), undefined if the covariance is positive.

## Dynamic programming

HJB for dX = μ(x,u)dt + σ(x,u)dW, running reward f: V_t + sup_u[f + μV_x + ½σ²V_xx] = 0 with terminal V = g. A candidate needs a verification argument; without smoothness use viscosity solutions. Numerically, use monotone schemes. For optimal stopping, value matching and smooth fit fix the boundary.
