# Victory clocks and the posture trace

> **Plain-English overview:** CIVVIS estimates how many turns away each victory
> path is and shifts its turn-by-turn plan ("posture") accordingly — visualized
> live on [Civ AI Interpretability](https://civvis.ai/charts/civ-ai-interpretability/#int-plans).
> To play against all 8 CIVVIS strategies inside *Civilization VI*, subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/#strategies))
> — normal Civ VI rules (no modded units or balance changes), 100% offline (not
> an LLM), proven beating Lv 8 Deity with zero AI bonuses.

`AdvancedAi::victory_forecasts` estimates when each enabled victory could
finish from the observed board. Three readers use it:

- the standings publish `AdvancedAi::victory_clocks`, the same roads read with
  the economy still growing (`YieldGrowth::EXPECTED`), calibrated against how
  recorded games ended;
- `StrategicAi` values a credible near-term finish at an unfinished rollout
  endpoint (`AdvancedAi::victory_finish_value`); distant or uncertain races
  keep the economic value;
- `odds_export` audits the growth a published clock should assume
  (`victory_forecasts_growing`, developer tools only).

## Forecasts

Each enabled victory has an absolute expected finish turn when observations
support one, an optimistic bound, confidence, preparation cost, readiness, a
bottleneck, and a durable-investment indicator. Confidence is an engineering
estimate, not calibrated win probabilities.

- Science sums missing prerequisites without double counting shared research,
  credits current study and queued production, and overlaps research with the
  sequential launch chain. Construction uses engine costs and multipliers. A
  launch requires a legal site. An expedition uses observed speed and required
  distance; future lasers are not free.
- Culture estimates visitors with per-rival tourism modifiers and solves
  against each known defender's growing domestic total. A growing defender
  can be the bottleneck even when it is not today's leader.
- Religion needs an actual religion, conversion targets, religious charges
  and purchase capacity. Funding and travel enter the estimate. Pressure and
  religious opposition make this a low-confidence estimate.
- Diplomacy reads the points earned so far. The planner's clock gives no
  finish without an observed pace; the published clock reads the points as a
  power of the turn. Favor alone does not predict a finish.
- Domination needs known original capitals, capture capacity, wall damage
  when needed, and military advantage. Travel and campaigning enter the
  estimate; occupation and opponent responses remain uncertain.
- Score needs a finite actual clock and a leading observed score. It cannot
  win early and is not the opening objective merely because its meter rises.

Unmet opponents prevent a central forecast for conditions requiring their
defeat or standing. Missing capacity produces an explicit bottleneck, not a
fabricated infinite or zero-turn result. Forecasts never override legality.
These initial approximations do not model every future action or terrain
obstacle; the telemetry is intended to guide their further improvement.

## The posture trace

Each seat keeps a bounded trace of its plan: posture, phase, its victory lane
(the assigned target, else its focus), cities, yields, military, banks and
victory milestones, with queue production split into the lane's work, other
work and idle cities (Settlers and Builders counted separately). These are
observed allocations before orders, not realized spending. The screen row
carries it as `victory_portfolio`, and live order replies as
`decision.victory_portfolio`; the interpretability page charts the postures.

## The removed `victory-portfolio` strategy

A `victory-portfolio` strategy once chose a persistent primary and secondary
victory from these clocks and steered research, policies, Great People,
production and Culture spending toward them. It was off in the default genome
and armed by no deployment list, and read −1.23 pp of wins over 45,101 seats
with it and 134,899 without (2026-12-17 ranking, 0% chance of a gain), so it
was removed. Its screens are in the git history, under
`docs/gene_screens/fires/2026-09-14-victory-portfolio-*.json`.
