# Execution and risk

## Cost model

Per trade: fees + half spread (when crossing) + impact + delay, plus financing, borrow and funding per holding period. Start conservative and replace assumptions by measured fills. Implementation shortfall = paper return at the decision price minus realised return; split it into delay, spread, impact and unfilled orders.

**Break-even cost** = gross profit/traded notional. If it is not a comfortable multiple of the realistic cost, stop.

**Capacity.** With square-root impact, cost per unit rises as √size while edge per unit is constant. If cost is impact only, c√Q against edge e, profit is greatest at Q = (2e/3c)², where impact takes two thirds of the edge.

**Passive orders.** Being filled is information: fills are more likely when the price is about to move against you. Measure the mark-out after 1 s, 10 s, 1 min and 5 min. A simulation that fills whenever the price touches the limit overstates profit; require trading through, or model the queue.

## Sizing

Scale to forecast volatility, then apply a fraction of Kelly and hard caps. Uncertainty about the edge argues for less. Averaging down needs a reason that was in the plan before the loss.

## Limits, enforced outside the strategy code

- per order: size, price band, rate of messages;
- per book: position, gross, net, factor and sector exposure, share of daily volume;
- loss: daily and peak-to-trough, with the action defined in advance;
- technical: stale data, clock drift, rejected orders, position mismatch with the broker → stop and reconcile. Restarting must not resend orders.

## Risk measures

VaR ignores the size of losses beyond it and is not subadditive; expected shortfall is coherent. Both rest on a history that may lack the event that matters, so add scenarios: 2008, March 2020, a correlation jump, a liquidity gap, an exchange outage. A Sharpe ratio of a short-volatility strategy looks excellent until the loss it was paid for arrives.

## Monitoring

Compare live results with the *distribution* expected from the backtest, not with its mean. Decide beforehand how large a shortfall stops trading and how long detection takes: with a true Sharpe of 1, a losing year has a probability of about 16%.
