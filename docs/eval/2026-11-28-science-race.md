# The science seat against five Deity rivals: harness, calibration, first baselines (2026-11-28)

## What was asked

The live Deity science seat finishes about 30 turns behind the rival that wins
(`tools/clock_margin.py`), and no offline instrument could tell whether a gene
list makes that seat faster: `gene_screen` prices genes in Prince self-play.
This round builds one (`src/bin/science_race.rs`), calibrates its rival field
against the live Deity tables, and reads the four gene lists the live host has
played or could play.

## How it was measured

- **Our seat**: `AdvancedAi::targeting(Science)` + `enable_live_bridge_universe`
  + `apply_gene_ledger_with_forced_live(<list>)`, exactly `civvis_orders
  --victory science --with <list>` (`configure_live_bridge`); no handicap;
  first mover (seat 0).
- **Board**: 6 majors, Continents 74x46, 9 city-states, Online, 250 turns, Deity,
  barbarians at Deity, victories science, culture, domination and score (the
  Tournament 7 tables close Diplomatic and Religious).
- **Reading**: the first decided result (the live outcome), then the world is
  played on (`PlayOnMode::Indefinite`) and `finish` is the turn our Exoplanet
  Expedition lands; a seat still flying at t250 is censored (counted 251).
- **Live targets**: `results.jsonl` + run summaries through 2026-11-28T16:40Z,
  Deity, 6 players, science lane, Diplomatic-off tables, a game counted once
  (101 games; 83 before the 2026-11-28 cut of the host's forced list).
- One game is deterministic: a replay of seed 61128001 on the same binary
  wrote a byte-identical row.

## Calibration (12 seeds, 61128001-12, the pre-cut list, against the 83 pre-cut live games)

Rival fields tried. Cells are sim median / live median; "margin" is the first
rival expedition's landing turn minus our finish (censored 251).

| field | rival wins (sci / cult) | rival Science win | our finish | margin | rival best science t100 / t150 | rival cities t100 | s/game |
|---|---|---:|---:|---:|---:|---:|---:|
| live (83 games) | 73% / 14% | t188 | t228 (n 6) | −36 (n 6) | 173 / 417 | 9 | — |
| `faithful` (Immortal knobs) | 6 / 6 | t163.5 | t229 | −72 | 137 / 325 | 7 | 62 |
| `oldguard` bare | 9 / 1 (+2 ours) | t173 | t205.5 | −48.5 | 178 / 383 | 4.5 | 25 |
| oldguard + late science 85 | 7 / 3 (+2) | t180 | t208 | −54.5 | 154 / 303 | 4.5 | 36 |
| **oldguard + space floor 62 + projects 175% (`calibrated`)** | **8 / 2 (+2)** | **t183.5** | **t205** | **−35.5** | **178 / 386** | **4.5** | **37** |
| oldguard + late 85 + floor 62 | 5 / 3 (+4) | t185 | t201.5 | −56 | 154 / 282 | 4.5 | 33 |

(The best rival is the best MET rival, as the live marks read it. Live's
finish and margin are defined only where our seat had landed two launches.)

`calibrated` is the harness default. Against live, at t50 / t75 / t100 / t150:

| | t50 | t75 | t100 | t150 |
|---|---|---|---|---|
| our science (sim / live) | 15.4 / 11.5 | 48.4 / 33.2 | 92.8 / 71.5 | 239 / 165 |
| best rival science | 27.8 / 62.8 | 75.5 / 116 | 178 / 173 | 386 / 417 |
| our cities | 4 / 4 | 7.5 / 5 | 8.5 / 7 | 11.5 / 9 |
| best rival cities | 3 / 6 | 4 / 7 | 4.5 / 9 | 8 / 12 |
| our Campuses | 2 / 1 | 3 / 2 | 6.5 / 5 | 9.5 / 7 |
| our production | 42.5 / 30.5 | 80.7 / 49.1 | 125 / 87.5 | 284 / 185 |
| best rival production | 66.6 / 110 | 110 / 181 | 276 / 320 | 675 / 747 |
| our techs / best rival's | | | 25.5 / 44.5 (live 27.5 / 42) | 46 / 69.5 (live 44.5 / 64) |

Founding turns (cities 2..8): sim 18 / 27.5 / 41.5 / 55 / 60.5 / 69.5 / 76.5,
live 18 / 30 / 39.5 / 55 / 64 / 72.5 / 88. Spaceport: sim t160.5 (every game),
live t161.5 (63% of games reach one).

What this field gets right: the rival Science clock (t183.5 against t188, 67%
against 73% of games), the leader's science and techs at t100-t150 (within
10%), our founding cadence and techs, and the gap our seat runs behind (−35.5
against −36). What it gets wrong:

- **Our seat is stronger than live**: 1.3x the science and 1.4x the production
  at t100, a Campus or two more, finishing ~23 turns earlier (t205 against
  t228), and it WINS 2 of 12 (live 0 of 83 on these tables). The simulator has
  none of the live host's frictions (refused orders, host-only adapters inert,
  rules the engine models differently). Nothing in the field was tuned to hide
  this; a rival tuned to beat our seat by live's margin would be stronger than
  live's rivals everywhere else.
- **The rivals are narrow and slow early**: the `AdvancedAi::legacy` agent
  holds half the live rivals' cities and 0.44-0.65x their science before t75;
  it catches up by t100 on Deity's bonuses. Our seat therefore meets less land
  pressure than live, which flatters expansion.
- `faithful` (the deployment genome on lanes, Immortal knobs) is closer on
  rival width and early economy, but at Deity its Culture chairs win from t120
  and its Science lands 25 turns early: our seat ends 72 turns behind.
  `--rival-lanes` (a science-heavy mix) and `--rival-rung -3` are the knobs
  to try before preferring it.

## Baselines (20 seeds, 61129001-20, `calibrated` field)

Four lists on the same 20 seeds and one binary (`bin/science_race-97a6dbd1ac`).
No arm had a refused treatment.

- `before-cut` (618 tags, 738 treatments): the host's forced list before the 2026-11-28 cut.
- `after-cut` (422 tags, 544): the list the live host plays today. The cut removed 203 tags and added 7.
- `after-cut-plus-science` (440, 562): `after-cut` plus the 18 cut tags matching
  `campus*`, `research*`, `science*`, `lane-space-race`, `*pad*`, `launch*` and
  `chemistry-before-the-rocket` (`lists/cut-science-only.txt`).
- `ledger` (nothing forced, 241 treatments): the ledger's defaults only.

Per list. Turns are medians (finish censored at 251); the economy columns are means.

| list | our wins | first result: rival Science / Culture | finish | landed | spaceport | margin | science t100 | Campuses t100 | techs t150 | production t100 | pop t100 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `before-cut` | 4 | 12 / 4 | t208 | 19/20 | t151 | −36.5 | 116.7 | 6.90 | 49.1 | 153 | 53.6 |
| `after-cut` | 2 | 15 / 3 | t216 | 17/20 (1 eliminated) | t154 | −44 | 93.2 | 4.65 | 42.6 | 150 | 46.6 |
| `after-cut-plus-science` | 1 | 14 / 5 | t214 | 18/20 | t150 | −34.5 | 110.8 | 6.40 | 46.0 | 140 | 46.4 |
| `ledger` | 1 | 18 / 1 | t217 | 17/20 (1 eliminated) | t155 | −41 | 88.4 | 5.65 | 41.8 | 151 | 47.5 |

Paired on seed: mean Δ with 95% bootstrap CI. A pair with an eliminated seat is
left out of finish.

| pair | finish | spaceport | science t75 | science t100 | Campuses t75 | techs t150 | production t100 | pop t100 |
|---|---|---|---|---|---|---|---|---|
| the cut: `after-cut` − `before-cut` | **+6.9 [+0.4, +13.4]** | +5.8 [+1.6, +10.2] | −21.5 [−29.3, −14.2] | −23.5 [−38.0, −9.9] | −2.30 [−2.90, −1.70] | −6.5 [−11.1, −2.8] | −2.4 [−25.2, +17.9] | −7.0 [−13.2, −1.6] |
| the 18 back: `plus-science` − `after-cut` | −2.1 [−7.0, +3.3] | −3.1 [−6.7, +0.6] | +12.4 [+6.8, +18.7] | +17.6 [+6.6, +30.2] | +1.90 [+1.50, +2.35] | +3.4 [+0.4, +7.2] | −10.4 [−26.2, +6.6] | −0.3 [−4.8, +5.2] |
| the rest of the cut: `plus-science` − `before-cut` | +4.0 [−1.8, +9.7] | +2.6 [−1.2, +6.2] | −9.1 [−15.9, −2.3] | −5.9 [−15.1, +4.1] | −0.40 [−0.95, +0.15] | −3.2 [−6.0, −0.3] | −12.8 [−26.2, +1.2] | −7.3 [−11.2, −3.5] |
| nothing forced: `ledger` − `before-cut` | +10.2 [+0.6, +20.4] | +9.7 [+2.5, +16.6] | −24.6 [−32.9, −15.8] | −28.3 [−41.5, −13.6] | −1.35 [−2.00, −0.70] | −7.4 [−11.4, −3.3] | −2.0 [−22.2, +20.3] | −6.1 [−11.9, −0.5] |

The margin (first rival landing minus our finish) is too noisy to read at n 20,
because the rival clock moves with our list: paired CIs are 27-34 turns wide,
for example the cut gives −13.2 [−31.2, +3.4]. Finish is the reading to use.

**Live check (not paired):** the 18 Diplomatic-off live games after the cut
against the 83 before it. After the cut, Campuses at t100 fell from 5 to 2,
science at t100 from 71.5 to 63.7 and techs at t150 from 44.5 to 41.5. The
spaceport came later (t161.5 to t172) and in fewer games (63% to 39%). That is
the direction the sim shows. Live production at t100 rose from 87.5 to 121,
while the sim shows it flat, so part of the cut acts through something the sim
does not model. The live finish is defined in only 5-6 games per side.

## What the baselines say

1. **The cut slowed the sim seat.** It lands 6.9 turns later [+0.4, +13.4] and
   reaches the spaceport 5.8 turns later. It has 20% less science at t100 and
   2.3 fewer Campuses at t75 (fewer in 18 seeds, more in none). Wins fell from
   4 to 2 of 20, too few to read alone.
2. **The 18 science tags carry the Campus and science part of that loss.**
   Restoring them brings back 1.9 Campuses at t75 (19 seeds up, 0 down) and
   three quarters of the lost science at t100. They buy only about 2 turns of
   finish (the CI includes 0) and cost about 10 production at t100 (15 seeds
   down, 5 up). The extra science does not yet become an earlier landing in
   this field.
3. **The other tags the cut changed carry a population and production part.**
   These are 185 tags removed and 7 added. `after-cut-plus-science` still
   trails `before-cut` by 7.3 population, 12.8 production and about 4 turns of
   finish (the CI includes 0). This round does not separate them further.
4. **Forcing nothing is slowest**: 10.2 turns behind `before-cut`.
5. **Transfer:** the sim seat makes about 1.3x live's science (Calibration).
   Read these deltas as directions and relative sizes, not live turn counts.

## The pricing round (2026-11-28, evening)

What was priced after the baselines:
- the cut, bisected by what its genes act on (#6125);
- the genes the implementation lanes asked about.

Every A/B is paired against `science-base`: the post-cut list plus
`deploy/lane-force-on/science.txt`'s 13 tags, 435 tags in all. Each ran on 40
paired seeds (61130001-40) unless noted, with both arms on one binary. The
binary is the one on main that carries the gene. Finish is B − A in turns, so a
positive number is later. "Identical" counts games the gene never changed.

| priced | binary | finish | other readings whose interval excludes zero |
|---|---|---|---|
| `science-seat-writes-first` (CAMPUS) | 97a6dbd1 | +1.9 [−1.1, +5.0] | science t100 −5.0 [−10.2, −0.1] |
| the cut's housing genes: `food-focus-grows-the-small-city`, `growth-prices-the-farm-2`, `neighborhood-houses-the-capped-city` (GROWTH) | 97a6dbd1 | +2.4 [−1.3, +6.6] | none; science t150 −16.2, down in 26 of 38 seeds |
| `every-pad-holds-its-queue` (LASERS; taken out of the lane file, #6125) | d65a5dc5 | −0.2 [−0.9, +0.4] | none; flight length +0.0; 14 of 40 identical |
| CAMPUS's pair | 778f5918 | +2.4 [−2.7, +7.1] | production t100 −9.4 [−17.7, −1.8], population t100 −3.6 [−6.6, −0.8] |
| `science-campus-and-library-pass-the-claims` | 778f5918 | +3.9 [−1.1, +8.7] | science t100 −7.5, production t100 −9.7, population t100 −3.4 |
| `science-gold-buys-the-library`, 80 seeds | 778f5918 | −0.8 [−2.5, +0.9] | science t100 +2.7 [+0.5, +5.0] |
| EUREKA's pair | 140e6982 | +0.7 [−1.9, +3.3] | Eurekas by t75 +0.56 [+0.21, +0.95] |
| `science-road-earns-its-eurekas` | 140e6982 | −0.4 [−1.7, +0.6] | none; 21 of 40 identical |
| `science-road-builds-its-eurekas` | 140e6982 | −0.2 [−2.8, +2.3] | Eurekas by t75 +0.56 [+0.21, +0.95] |
| the cut's other 183 tags, in 12 groups of what they act on | 97a6dbd1 | no group excludes zero (−0.6 to +2.2) | population t100 +1.7 (trade), +1.5 (other); production t100 −1.2 (espionage) |
| `s7`, the 7 cut science tags the lane file left out | 97a6dbd1 | −0.1 [−0.4, +0.2] | none; 19 of 40 identical |
| control: 34 genes whose purpose names another lane's seat, 12 seeds | 97a6dbd1 | 0 | 12 of 12 identical, as designed |
| the 7 tags the cut added, withheld | 97a6dbd1 | +0.8 [−1.4, +3.2] | none |
| the whole pre-cut list | 97a6dbd1 | −2.3 [−7.1, +2.2] | population t100 +4.9 [+2.2, +7.9] |

**No gene priced tonight lands the science seat sooner.** Every finish interval
includes zero or leans later. That is a result, not a failure: as the simulator
reads them, these genes are not where the seat's 30 turns go. The AUDIT lane's
reading of the live games puts about 24 of those turns in research pace.

**The cut's cost is not reproduced by any one group.**
- On the 20-seed baselines the cut lands the seat 6.9 turns later [+0.4, +13.4].
- On 40 fresh seeds, against a base that already carries the lane file's 13
  science tags, undoing the whole cut gains only 2.3 turns [−2.2, +7.1].
- No single group, nor the 7 tags the cut added, moves the finish.
- The whole list's population gain, +4.9 at t100, is about the sum of the groups'
  small separate gains (about +5). So it is many small effects together, not
  one group.
- That extra population does not become an earlier landing at this precision.

## Known simulator gaps (2026-11-28)

- **The seat is stronger than live.** It makes about 1.3x live's science
  (Calibration), so every reading above is a direction, not a live turn count.
- **The Future research tree.** The simulator hung the first Future column from
  every Information-era leaf, Stealth Technology and Telecommunications included.
  Live hangs it from Nanotechnology, Nuclear Fusion and Robotics only. #6138 fixes
  the gateways.
- **The Future tree's links inside the era.** The generator gives every parent a
  child and makes Offworld Mission require the whole second column. Live does
  that in 10 and 8 of 14 trees. So even after #6138, reaching Offworld Mission
  costs about 11% (against live's median) to 25% (against live's mean) more
  research than live. Not yet fixed.
- **Gathering Storm's era cost rule is not modelled.** A tech or civic from an era
  before the world's current era costs 20% less, and one from a later era 20% more
  (`CIVIC_COST_PERCENT_CHANGE_BEFORE_GAME_ERA` −20 and `..._AFTER_GAME_ERA` +20
  in `Expansion2_GlobalParameters.xml`, and the matching `TECH_` pair in the
  Gathering Storm folder's `Expansion1_GlobalParameters.xml`). The
  simulator prices every node at its speed-scaled base cost. A PR of its own
  will fix it, then the baselines are re-run once with both fixes.
- **Two suspected gaps were checked and are not gaps.** The engine already pays
  Rationalism in two halves, at population 15 and at Campus adjacency 4
  (`src/game/city/yield_sources.rs`). The Enlightenment's 360 at Online is
  Gathering Storm's 720 halved.
