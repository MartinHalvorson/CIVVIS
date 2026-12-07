# Victory clocks fitted to how recorded games ended, 2026-12-06

The operator asked that the game length estimates be made as accurate as the
recorded games allow, and that they count future growth: if science is set to
double, a Science win may be closer than it looks.

The estimates are the per-road clocks in the standings' Closest victory column
(`victory_eta`, from `AdvancedAi::victory_clocks`) and the page's fallback for a
road the server has not priced (`victoryRoadTurns` in `web/assets/app.js`). The
Victory Tracker orders its roads by the soonest of them, which is the estimate
of when, and by which road, the game ends.

## Data

Every finished host game whose event log was still on disk: 157 runs, 151
distinct games once 6 copies of the same game under different folders are
dropped (2026-11-03 to 2026-12-06, Online speed). 86 six-player Deity, 40
two-player Deity, 16 six-player Immortal, 9 others. Science won 59, Score 34,
Domination 27, Diplomatic 20, Culture 8, Religious 3. 67 games had every victory
on, 46 only Domination and Score, 38 had Diplomatic (and in 19, Religious) off.

Two readings of each game:

- `odds_export --replay` rebuilds the board every 5 turns, as our seat saw it,
  and prices every seat's every road over a grid of growth exponents: 5179
  sampled turns. The replayed published clocks match the live code to 0.01 of a
  turn in all 12798 cases.
- The host's own per-turn `state` records give every seat's science, culture,
  production, tourism, Diplomatic Victory Points and expedition progress each
  turn (from first contact for rivals).

## How fast empires really grow

From each seat and turn, the exponent `k` for which `today × (turn / now)^k`
predicts what the seat really earned over the next H turns (all seats, median
log error and mean |log error|):

| Yield | Unbiased k, H = 25 to 75 | Error at the old k = 1.25, next 50 turns |
|---|---|---|
| Science | 1.5 | 10% short (next 75 turns: 16% short) |
| Production | 1.5 | 9% short |
| Culture | 1.75 | — |
| Tourism | 2.5 | 32% short |

Growth slows as the game ages: forecasts made before turn 75 fit 1.75, from turn
150 about 1.0 to 1.5. An exponent that falls with the game's age (1.75, 1.5,
1.25) still did not beat one exponent of 1.5 with the science bend below (mean
miss 23.6 turns against 23.3, and no better held out), so the clock keeps one.

A seat's own recent growth does not predict its future growth any better.
Blending its exponent over the last 10, 20 or 30 turns into the population value
made every horizon worse, at every weight (science, next 50 turns: mean |log|
0.176 with the population value alone, 0.182 to 0.325 with any blend). Hot
streaks revert to the mean, so one exponent for everyone is the better forecast.

Flights: in 59 Science wins an expedition not yet launched took a median 0.48
of its base trip (quartiles 0.32 to 0.96), and a flight in progress took 0.88 of
distance over its current speed (quartiles 0.56 to 0.94). The old single share
was 0.7 for both.

## What changed

Published clocks only. The planner keeps today's pace and its own clocks, so
play does not move: `YieldGrowth::FLAT` is a no-op on every new term.

| Road | Before | After |
|---|---|---|
| Science | growth 1.25, flight 0.7 | growth 1.5 (measured); flight 0.5 before launch, 0.85 in flight (measured); a clock past 75 turns (0.3 of the speed's clock) is bent to `75 × √(clock / 75)` |
| Culture | tourism growth 1.25 | 2.5 (measured) |
| Diplomatic | no published clock without an observed pace | points read as the square of the turn: `turn × (√(20 / points) − 1)` |
| Domination | travel plus 10 turns a capital (Online) | × 3 |
| Religious | as priced | × 1.3 |
| Page fallback | any road's meter from 50%, straight line | from 75%; Diplomatic on the same square curve |

The science bend, the Domination and Religious multipliers and the Diplomatic
power were fitted to the soonest clock's error against the real end of the game.
The growth exponents and flight shares were not fitted to clock error at all:
they are the measured values above, so the clock counts future growth as the
games really grew.

Why the bend: the raw Science clock prices one launch city and steady growth.
The further out it reaches, the more it overstates what is left (a 300-turn
clock now reads 150). A version that also stretched short clocks made late
Science games read long (median actual over clock 0.68), so a clock inside the
pivot is left alone.

Why 75% for the page: from halfway, a 2-player game's Domination meter (each
capital is half of it) called the end of the game from turn one.

## Results

The game-end estimate is the soonest clock any living seat has on any road,
capped at the turn limit (the game cannot run past it; without the cap the old
soonest clock missed by 81 turns on average). "Road right" is the share of
sampled turns where that soonest road is the one the game ended by.

All 151 games:

| Phase | Mean miss, turns, before → after | Median miss | Actual / estimate | Road right |
|---|---|---|---|---|
| t0–100 | 63.6 → 29.2 | 57.8 → 14.8 | 0.84 → 1.01 | 0.46 → 0.62 |
| t100–150 | 31.5 → 21.8 | 22.5 → 11.3 | 0.83 → 0.97 | 0.60 → 0.67 |
| t150–200 | 17.3 → 12.8 | 8.3 → 6.0 | 0.93 → 1.00 | 0.69 → 0.71 |
| t200–end | 6.1 → 2.0 | 1.0 → 1.0 | 1.08 → 1.04 | 0.74 → 0.96 |
| all | 44.9 → 23.3 | 33.2 → 10.6 | 0.87 → 1.01 | 0.55 → 0.66 |

The eventual winner's own clock on the road it won by: mean miss 35.4 → 11.5
turns, median 12.2 → 3.9. For Science winners alone, median actual over clock
0.78 → 0.98 and mean miss 34.4 → 13.1 turns.

### Held out

Fitted on the 90 games before 2026-12-06 04:28Z with growth and flights held at
their measured values, then scored on the 61 newer games the fit never saw:

| | Mean miss | Median miss | Road right | Winner's clock, mean miss |
|---|---|---|---|---|
| Before | 55.3 | 44.0 | 0.52 | 31.1 |
| Fitted on the older games | 24.9 | 12.5 | 0.69 | 8.8 |
| Shipped constants (fitted on all) | 23.3 | 10.5 | 0.69 | 8.4 |

## Limits

- **Host games only.** These are Civ VI games at Online speed. civvis.ai's own
  engine games publish the same clocks but were not scored here; their growth
  may differ.
- **Domination is the weak road.** The Domination clock needs a capture unit,
  siege for walls and a 1.15 military edge, so it existed in only 14% of
  conquest winners' readings. Games won by conquest are still read as running to
  the turn limit (median actual over estimate 0.35 to 0.54). The multiplier 3
  sits between the value that makes the winner's own clock unbiased (2) and the
  one that best serves the game-end estimate (6, by keeping losing seats' clocks
  late). The two disagree because seats that never conquer have clocks too.
- **Culture is barely measured.** In host games a seat that has not met
  everybody has no Culture clock, so the 8 Culture wins scored almost nothing.
  The tourism exponent is the measured growth, not a validated clock.
- **Religious rests on 3 wins.** Host data cannot tell 1 from 2. The 1.3 follows
  the earlier simulated audit, where Religious clocks read short by 20 to 40%
  (`2026-11-09-victory-clock-acceleration.md`).
- **A clock is a race, not a promise.** Several seats can be racing on one
  road and only one finishes. A losing seat's clock still often lands before the
  game ends, because the clock prices its own pace, not who stops it first.
- **Fitted knobs** (bend, pivot, Domination, Religious, Diplomatic power, page
  threshold) were chosen on all 151 games; the held-out row above refits them on
  the older 90 only, with similar results.

## Reproduce

Scripts and data are in `2026-12-06-victory-clock-fit.evidence.tar.xz`:
`trajectories.jsonl` (per-turn host state per seat, 151 games), `replays.jsonl`
(odds_export output on the old build, growth grid 0 to 4), and the analysis
(`growth.py`, `seat_growth.py`, `diplo_fit.py`, `joint.py`, `search.py`,
`final.py`, `validate.py`). The scripts read the data as
`out/trajectories.dedup.jsonl` and `out/host.0.jsonl`.

```
cargo build --profile ci --locked --features developer-tools --bin odds_export
target/ci/odds_export --replay <run dir> --every 5 --clock-growth 0,0.5,1,1.25,1.5,1.75,2,2.25,2.5,3,3.5,4
python3 trajectories.py && python3 growth.py science production tourism culture
python3 final.py        # before and after, by phase and by winning road
python3 validate.py     # the time split
```

To refit on newer games, replay them with the developer build: each seat's
`clocks` holds one uncalibrated entry per exponent (`YieldGrowth::uniform`), and
`published` holds what the standings show.
