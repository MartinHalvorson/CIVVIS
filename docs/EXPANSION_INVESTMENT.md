# Full-cost expansion investment

⚠ `expansion_investment` was removed in #7455 (2026-12-13) with the other closed experiment executables, which no workflow ran or tested. Every `expansion_investment` command in this document is kept as the record of how a result was measured — it does not run against this tree. The source is in the history at `4d4eb48c81` (`docs/closed/README.md`).

The free-Settler oracle has replicated large expansion headroom, but it cannot
say whether a production policy should build a Settler. It removes production
and population cost, and lets the unit appear immediately. Existing treatments
mostly moved the city target or an abstract price; none measured the complete
investment an agent would actually make.

`expansion_investment` is a counterfactual evaluator for that missing question.
At a live major-civilization turn it accepts a candidate only when all of these
are true:

- the empire is short of its current `assess()` city target and has no Settler
  walking;
- the expansion window is still open and `AdvancedAi` can see a viable site;
- the city is owned, population two or higher, has an empty queue, and can
  legally produce a Settler; and
- the candidate is one of the highest-current-production eligible cities.

The treatment applies the ordinary legal `Action::Produce` for a Settler before
the focal AI turn. The unmodified AI then controls every later turn. The engine
therefore charges production and population, and the AI must route, escort,
found, and exploit the city itself. A control branch begins from exactly the
same cloned game and agent memory. Opponent doctrines are rotated across
matched replicas; each branch runs through the normal terminal game result.

This is an evaluator, not a gameplay change. It is deliberately stricter than
the free-unit oracle, but it remains an oracle over the small set of sampled
city choices. Its best-candidate statistic is a mechanism ceiling, never a
license to install a policy.

## Invariants

Every written corpus must satisfy all of the following:

- each forced `Produce(settler)` is legal in the exact pre-turn game state;
- the forced queue survives the focal `AdvancedAi` turn, so it is a real
  production commitment rather than a one-line mutation the AI immediately
  overwrote;
- the repeated control replica is byte-identical in its terminal outcome;
- every continuation reaches an engine winner, including an ordinary score
  victory at the configured turn cap; and
- any rejected action, overwritten queue, repeat mismatch, or no-op corpus
  prevents output from being written.

The emitted CSV preserves every replica's terminal win, terminal score share,
maximum owned founded-city count, final founded-city count, and end turn. This
lets later work distinguish an extra city that pays back from one that merely
exists.

## Fixed screen

The following Standard screen is frozen before data collection. It tests the
two highest-production legal cities at dense, nonduplicating observation points
on 24 independent four-player 44x28 games, seeds `996000` through `996023`.
The output is a mechanism result only; no model, threshold, or gameplay arm is
selected from it.

```text
expansion_investment --games 24 --players 4 --width 44 --height 28 \
  --turns 200 --city-states 0 --warmup 1 --spacing 5 \
  --decisions-per-game 20 --alternatives 2 --replicas 4 \
  --seed 996000 --jobs 8 --out /tmp/expansion-investment-996000.csv
```

The screen is worth a deployment-profile evaluation only if it has at least 20
eligible decisions from at least 12 independent games, passes every integrity
check, and its game-macro **best forced city or control** terminal score-share
delta is positive. That gate is intentionally weak: it only says that the
full-cost mechanism is not already contradicted on the Standard profile. An
external pass would still require a new six-player 74x46 Online corpus, a
positive terminal-score delta, and no terminal-win regression before any
separate policy design could be considered.

## Result

The frozen screen completed with 15 eligible decisions from 11 games, 15 paid
Settler alternatives, and 120 terminal continuations. All 461 other scheduled
observations correctly declined to manufacture a treatment because no legal
live expansion opportunity existed. There were zero rejected branches and zero
repeated-control mismatches.

Across every forced city alternative, terminal score share changed by
`-0.0100 ± 0.0113` (standard error), terminal win rate by `-0.0333 ± 0.0538`,
and peak owned founded cities by `+0.117 ± 0.091`. Three of 15 treatments ever
produced an extra founded city, while two improved terminal score share. The
control-retaining, game-macro best-choice ceiling was `+0.0018 ± 0.0013` score
share and `+0.0076 ± 0.0076` win rate; it is descriptive only, since it keeps
the control result whenever no forced city is better.

This cohort missed both minimum evidence counts (20 decisions and 12 games),
so it does **not** clear the deployment-profile gate. In particular, it does
not justify a production policy change. The artifact and corpus establish that
the full-cost mechanism is measurable without an oracle shortcut; a separately
predeclared, larger cohort is needed before acting on it.

## 2026-09-01: the live opening, settler by settler

The oracle above asks whether a Settler should be *built*. The latest live
runs were read to ask what happens after it is: the 08-31 King runs on this
machine and the 09-01 Emperor runs on the fleet (`tools/live_ledger.py`),
with `expansion-schedule` forced on and every host-only expansion gene
(`parallel-settlers`, `land-grab`, `host-settler-pop`,
`opening-settler-waits`, `fog-land-capacity`, `era-paced-expansion`,
`escort-patience-runs-out`, `live-move-refusal-break`) live in the seat.
Settlers counted are those built by turn 60, the first excluded; a walk is
built → founded.

| corpus | runs | cities@60 | built | founded | lost | mean walk | turns per tile | walker-turns still |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| King 08-31 | 7 | 4, 2, 4, 4, 5, 4, 5 | 35 | 33 | 2 | 14.9 | 1.60 | 32% |
| Emperor 09-01 | 9 | 2, 4, 3, 2, 3, 2, 7, 3, 4 | 41 | 27 | 13 | 12.7 | 2.83 | 48% |

Classified against the schedule's own pace, city-turn by city-turn to turn
60: on pace (cities plus walkers) 402 of 407 locally and 501 of 528 on
Emperor; behind with a Settler building 4 and 11; behind at the population
floor 0 and 0; behind with a Settler buildable and nothing building it 1 and
16. Every one of the sixteen runs stood at 4–7 by turn 60 counting walkers
and at 2–5 counting cities. The build side of the opening is answered; the
walk is not. Where a walker's still turns go, on the corpus with a journal:
the host's capture hold 31%, the planner's own "HELD short" and "holds …
every step is in a hostile's reach" 26%, a guard it waits for 6%, a refused
host move 5%.

What shipped for it is `settler-walk-deadline`
(`src/ai/advanced/settler_walk_deadline.rs`): an opening Settler that has
spent twelve Online turns out of a city (turns at home or embarked do not
count) founds the best legal site within two tiles, provided it is worth at
least half of the site it was walking to. The pipeline genes are not the
lever left in the opening; the walk is. To read it live, put the tag in
`~/.civvis-live-force-on` when the halt lifts and compare cities@60 and the
settler fates above on the next runs.

On its native 24-game fires probe the gene fires and **hurts** (win −14.5 ± 5.4 pp,
share −3.4 ± 1.0 pp, n_on 35): the native board has neither the host's capture
hold nor its refused moves, so a deadline founding is pure cost there. It is a
live-seat probe only; a native screen must never default it on.
