# Science and Culture with Diplomatic and Religious victories disabled

## What was asked

How strong are the two strategies at levels 4–8? Which settings help them
beat five opponents before the first rival finishes the space race?

## How it was measured

All tables have six players on Continents, Online speed, with Science,
Culture, Domination and Score enabled. Three different populations answer
different questions.

* **Roster Elo.** The [strategy ladder](../ELO.md) at `c9f24bbfb8` played
  150 Prince tables and 75 each at King through Deity. Each higher table
  has one handicapped reference and five roster agents. MoonshotMaven
  and CultureShock play with the deployment genome. The reference at
  Prince won zero of 239 appearances. Its anchor is weak, so use differences
  within this run. The reported 95% margins are from the regularized fit.
* **Assigned strategies.** On the same revision `science_race` gave one
  seat a fixed target against five calibrated opponents. The first victory
  stops play. Each strategy saw the same 32 seeds starting at 613585001
  at each level. An additional 16 seeds starting at 613585401 were reserved
  for the deployment comparison. We checked the configurations and the
  civilization list in every pair. Each level has equal weight. Win
  differences use 95% percentile intervals resampling whole map seeds
  10,000 times, keeping all five levels together. These exploratory
  comparisons share a control. A change in one package measures the
  package as a whole.
* **Recorded games.** The ledger at `cd5870fd85` through 2026-12-13
  18:02 UTC contains 424 matching six-player games over the preceding
  30 days. The six victory switches were read from the seat. Only 95
  explicitly reported no rival mods, 70 reported mods and 259 did not
  report the setting. Live games span multiple controller revisions.
  Their record is separate from both simulations.

## What it measured

### Roster Elo

| Seat | Elo | 95% margin | Wins / appearances |
| --- | ---: | ---: | ---: |
| Deity | 2020 | 75 | 46 / 75 |
| Immortal | 1817 | 83 | 25 / 75 |
| CultureShock | 1808 | 45 | 75 / 236 |
| MoonshotMaven | 1793 | 52 | 70 / 236 |
| Emperor | 1453 | 160 | 4 / 75 |
| King | 1282 | 175 | 1 / 75 |
| Prince | 1000 | fixed | 0 / 239 |

The two specialists were the highest-rated roster agents. All 75 of
CultureShock's wins and all 70 of MoonshotMaven's were on target. They
were close to the Immortal reference and about 220 points below Deity.

### Assigned strategies

The baseline resolves [the live list](../../deploy/live-force-on.txt)
and the [lane additions](../../deploy/lane-force-on) with
`tools/lane_force.py`. This is the repository configuration. A machine
can have its own list. The comparison uses the same binary with its
deployment defaults. The starting hashes are `22cc29064460c371`
(Science), `60d20a72eec40457` (Culture) and `32cc9891f5098f10`
(deployment for either target). All 135 losses on levels 6–8 in the first
control sample came from rival Science victories.

The smaller package starts from deployment. It adds the 14 [Science
rules](../../deploy/race/science.txt) for the space race or the 25
[Culture rules](../../deploy/race/culture.txt) for faith, concerts,
museums, route access and civic timing. Resolved hashes were
`aa5e8ac93f43ceb0` and `38125d66b6d868f3`. These are alternatives to
the shared list, never appended to it.

| Target | Maps per level | Repository live | Deployment | Smaller package |
| --- | ---: | ---: | ---: | ---: |
| Science | 32 | 102 / 160 | **118 / 160** | 113 / 160 |
| Culture | 32 | 82 / 160 | 93 / 160 | **101 / 160** |
| Science, additional maps | 16 | 47 / 80 | **58 / 80** | 58 / 80 |
| Culture, additional maps | 16 | 43 / 80 | 44 / 80 | **49 / 80** |

The recommendation uses the highest win count on the first 32 maps for
each target. In the additional sample, Science gained 12 maps and lost
one relative to the repository list, a gain of 13.8 percentage points
(95% interval +6.2 to +22.5). Culture gained nine and lost three,
+7.5 points (−1.3 to +16.3). Two-sided exact paired tests give
p-values of 0.0034 and 0.146 respectively when treating each map-level
pair as independent. The intervals instead group the five results from one map.

All 48 maps per level together give the following descriptive counts.
The first two pairs of columns include every win. The final columns
count only victories by the recommended strategy's assigned route.

| Level | Science live list | Recommended | Culture live list | Recommended | Science victories | Culture victories |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Prince | 47 | 48 | 48 | 48 | 48 | 48 |
| King | 47 | 48 | 45 | 47 | 48 | 46 |
| Emperor | 32 | 39 | 25 | 35 | 39 | 34 |
| Immortal | 19 | 29 | 7 | 15 | 29 | 14 |
| Deity | 4 | 12 | 0 | 5 | 12 | 5 |
| Total | 149 | 176 | 125 | 150 | 176 | 147 |

The two controls and two recommended seats were also rated together
against the five fields with `elo_page.fit_tables`, weighting the field
as five seats. That separate simulation fit gives Science 1861 → 2031 and
Culture 1710 → 1867. The agents won 191 of 192 games at Prince.
This leaves the anchor very weak. Use these differences only inside the matched experiment.

The biggest measurable change was an earlier economy. Relative to the
control on the 48 maps, mean turn-100 Production rose 36.6 on Science
(95% interval 27.9 to 45.3) and 18.7 on Culture (13.2 to 24.2). Culture
made 18.3 more Science and 13.8 less Culture per turn. On maps where
both strategies won by the assigned route, Science finished a median
seven turns earlier (141 pairs) and Culture ten turns earlier (113).
The timing comparison excludes every reversal.

Science eliminations stayed at two. Culture eliminations rose from
zero to five. Two of those were on the additional maps.

### Additional Deity and survival checks

Another 64 maps starting at seed 613586001 tested just Deity, with
the same opponents, binary, first-victory rule and settings as above.
These 384 games are separate from the balanced ladder.

| Target | Repository live | Deployment | Smaller package |
| --- | ---: | ---: | ---: |
| Science | 10 / 64 | 10 / 64 | 15 / 64 |
| Culture | 0 / 64 | 5 / 64 | 7 / 64 |

All wins were on target. Against the repository list, the smaller
Science package gained ten maps and lost five (+7.8 points, 95%
interval −3.1 to +18.8). The smaller Culture package gained seven
and lost none (+10.9, +4.7 to +18.8). The smaller Science list is
worth another Deity test. Its lead on these maps is too uncertain to
choose a different default by difficulty.

Restoring 11 defense and peace rules to the smaller Culture list
(hash `cdd9c4ffc1ed1ade`) on the original 48 maps per level left
eliminations at five and lowered wins from 150 to 145 (−2.1 points,
95% interval −6.2 to +2.5). It stayed out of the selected strategy.

### Recheck after the research cost and boost changes

At `eececfe638` the recommended pair replayed the 16 additional maps
per level against the repository list. The resolved treatment hashes
were unchanged. These 320 games reuse the earlier map seeds and are
excluded from the ratings and counts above.

| Target | Repository live | Recommended | On target with recommendation | Win change, 95% map interval |
| --- | ---: | ---: | ---: | ---: |
| Science | 51 / 80 | 57 / 80 | 57 / 80 | +7.5 points (−1.3 to +16.3) |
| Culture | 40 / 80 | 48 / 80 | 46 / 80 | +10.0 points (+2.5 to +17.5) |

Each count below covers 16 games. Both recommended seats won two
games at Deity. The Culture seat won by Science on seed 613585401
and by Culture on seed 613585411. Its other off-target win was by
Score on King.

| Level | Science live list | Science recommended | Culture live list | Culture recommended | Culture victories with recommendation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Prince | 16 | 16 | 16 | 16 | 16 |
| King | 16 | 16 | 14 | 16 | 15 |
| Emperor | 11 | 14 | 8 | 12 | 12 |
| Immortal | 6 | 9 | 2 | 2 | 2 |
| Deity | 2 | 2 | 0 | 2 | 1 |

### Other changes tested

* Removing the three early Science preferences for a Campus over a
  Settler, ending expansion at the core and pushing Campus and Library
  work through other claims gave 100 wins. The control had 102.
  Relaxing only `campus-claims-the-free-slot-2` gave 110.
* Culture with `culture-seat-drama-first` in place of
  `culture-seat-drama-before-government` won 81, including 78 Culture
  victories. Also switching to `culture-seat-theater-first-2` gave 81
  wins, including 74 Culture victories. The control won 82, including
  80 Culture victories.
* In a separate pair of code trials a short Government Plaza in a
  city with the target district changed the 102 and 82 wins to 102
  and 78. Also letting routine unpaid work yield in Culture and holding
  slow starts without a Campus in Science gave 102 and 78 again.
  Replaying 30,864 recorded frames through turn 90 found three new
  Culture starts in 26 games. Two displaced Traders while no route
  was active. A proposed order is only evidence of a decision.

None of these trials justified replacing the existing queue rules.

### Civilization VI

| Level | Science vs stock | Culture vs stock |
| --- | ---: | ---: |
| Prince | 1 / 1 | — |
| King | 9 / 10 | — |
| Emperor | 2 / 7 | 0 / 2 |
| Immortal | 2 / 10 | — |
| Deity | 0 / 40 | 0 / 15 |

A dash means no observations. The other ten confirmed stock games had
different assignments. The sample cannot establish a five-level Culture
ladder against Firaxis. With no Culture wins in this subset, a fitted
Culture Elo has only an upper bound.

### Reproduction

Build the developer tools at the pinned revision. Supply an empty output
directory in `OUT`. The original binaries were built from an archive.
The source, data and configuration were verified against the revision
before assigning the revision to the analysis copies of the game logs.

```sh
export CIVVIS_COMMIT=$(git rev-parse HEAD)
cargo build --profile ci --locked --features developer-tools --bin strategy_elo --bin science_race
target/ci/strategy_elo --setup continents6-no-diplo-religion \
  --run 2026-12-13-c9f24bb-baseline --seed 613580001 --add-games 150 \
  --rungs king,emperor,immortal,deity --add-rung-games 75 --jobs 5 \
  --log "$OUT/roster.jsonl" --out "$OUT/elo.json"
```

The [matched runner](../../tools/race_ladder.py) builds and runs
`science_race` from its checkout. For an exact rerun, use the pinned
source with the runner and both race lists from this change. Run from a
clean checkout so the recorded HEAD identifies the simulated code.
Use a fresh directory per experiment. The second command re-rates
the same logs without playing another game.

```sh
python3 tools/race_ladder.py --out "$OUT/main" --start-seed 613585001 --games 32 --jobs 5
python3 tools/race_ladder.py --read "$OUT/main"
python3 tools/race_ladder.py --out "$OUT/additional" --start-seed 613585401 --games 16 --jobs 5
```

The default trial pairs deployment Science with the smaller Culture
list. Pass `--trial deployment` or `--trial focused` for either column
on both targets. These commands replay the same comparison with the
same opponents. The study reused the control across comparisons and
the relevant per-lane results for the default trial.

## What was decided

Use deployment Science and focused Culture in the matched runner.
Only the offline trial changes. Existing live games, host policy, the
shared forced list and the roster Elo history are untouched. Before
adopting either strategy fleet-wide, test against actual Firaxis
opponents with the same switches and track the assigned victory,
turn-100 Production, survival and time to the first victory. The
calibrated field still wins most Deity races.
