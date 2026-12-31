# Stochastic calculus and processes

**Itô.** dX = μ dt + σ dW gives df = (f_t + μ f_x + ½σ² f_xx) dt + σ f_x dW. Product rule: d(XY) = X dY + Y dX + d[X,Y]. Integrals are Itô (left point) unless said otherwise; Stratonovich differs by a drift of ½σσ_x.

**Geometric Brownian motion.** The mean of log S grows at μ − ½σ², the mean of S at μ. Confusing the two is a frequent error.

**Girsanov.** With dQ/dP = exp(−∫θ dW − ½∫θ² dt), W^Q = W + ∫θ dt is a Q-Brownian motion. Needs the density to be a true martingale; Novikov, E[exp(½∫θ² dt)] < ∞, is sufficient. Changes drift, never volatility. Historical estimates are under P, prices are under Q.

**Feynman–Kac.** u(t,x) = E[e^{−∫r} g(X_T) | X_t = x] solves u_t + μu_x + ½σ²u_xx − ru = 0, u(T,·) = g, under growth conditions.

**Optional stopping** needs a bounded stopping time, or uniform integrability, or bounded increments with E[τ] < ∞. Doubling strategies violate it.

**Ornstein–Uhlenbeck.** dX = κ(θ − X) dt + σ dW.
- X_{t+Δ} | X_t is normal with mean θ + (X_t − θ)e^{−κΔ} and variance σ²(1 − e^{−2κΔ})/(2κ).
- Stationary variance σ²/(2κ), half-life ln 2/κ. Fit as AR(1) with φ = e^{−κΔ}.
- With an estimated mean, the bias of φ̂ is about −(1 + 3φ)/T, so mean reversion looks faster than it is, badly so when the sample holds only a few half-lives.

**Jumps.** For compound Poisson jumps with intensity λ and log-size J, the compensator in the drift of S is −λ(E[e^J] − 1). Without it the discounted price is not a Q-martingale.

**Hawkes.** λ_t = μ + Σ α e^{−β(t−t_i)}. Stationary if n = α/β < 1; mean rate μ/(1 − n). Values of n near 1 are often non-stationary μ in disguise.

**Kelly.** For excess drift m and volatility σ, the log-optimal fraction is m/σ² (Σ⁻¹m for many assets). At c times Kelly, growth is (c − c²/2)S², with S the Sharpe ratio: half Kelly keeps 75% of the growth with half the volatility, twice Kelly has zero growth. Since m is estimated with large error, full Kelly on estimates is over-betting.
