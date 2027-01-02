# Deity and `rhai-5-live` Graded Gene Screen

> **Just want to play against CIVVIS AI in Civilization VI?** Get the free **CIVVIS AI fix** Steam Workshop mod via [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/) — no app or coding required. This developer reference documents the calibrated Deity and RomanHoliday's AI Rework (RHAI) simulator benchmark profiles used to evaluate candidate AI rules.

`tools/deity_gene_screen.py` prices candidate genes on calibrated Deity fields
using graded per-game metrics, instead of relying solely on six-seat Prince
self-play (`GENE_HEURISTIC_RANKING.md`).

This implements Objective #5 of [`docs/ROADMAP.md`](ROADMAP.md): price genes on
a screen whose opponents fight and scale like the live Deity AI
([`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md)), and read graded outcomes — survival
marks, cities lost, score ratio, turn margin to victory/elimination, captures,
turn-100 production, and combat K/D — so a gene's sign resolves in tens of
paired maps instead of the hundreds a binary win rate demands.

`tools/deity_gene_screen.py` wraps the compiled `gene_screen` binary using its
existing CLI (`--deployment-genome`, `--live-genome`, `--genes`, `--trace`,
`--rival-mod`, `--rival-host-tactics`, `--rival-war-pace`). It never modifies
the gene ledger (`docs/gene_ledger.json`) or `GENE_HEURISTIC_RANKING.md`, and
never launches Civilization VI.

**The measured seat plays what a live seat plays:** the default genes and
`deploy/live-force-on.txt`, about 630 in all. `--baseline-genome live-science`
(or another lane) adds that lane's list, and `defaults` leaves the live list out.
Until 2026-12-25 the default was `defaults`, 469 genes, so a snapshot below that
does not name its genome played those. A report now says which it was.

## Named Evaluation Profiles

Run `python3 tools/deity_gene_screen.py profiles` to print the current profile
definitions and flags.

| Profile | Board & Opponents | Key `gene_screen` Flags | Primary Graded Metrics |
|---|---|---|---|
| `rhai-5-live` | Deity 6P Continents (74×46, 9 CS, Online, 120 turns) vs 5 RHAI v5.222 live-combat chairs | `--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 560 --rival-luxury-sales 60 --rival-live-yields --rival-peace-rate 65 --turns 120 --trace` | `alive_t80_pp`, `alive_t100_pp`, `cities_lost_100`, `score_ratio`, `win_pp` |
| `rhai-5-live-whole` | The same board and rivals over whole games (250 turns, every victory open) | the flags of `rhai-5-live` with `--rival-victory-pace 280 --rival-statue 100:89-116 --assigned-lanes-stay --turns 250 --trace` | `win_pp`, `alive_t100_pp`, `cities_lost_100`, `score_ratio` |
| `rhai-5-live-science` | The same whole games with the Diplomatic victory off and our seat aiming for Science on Emperor's bonuses | the flags of `rhai-5-live-whole` without `--rival-statue` and `--assigned-lanes-stay`, with `--victories science,culture,religious,domination,score --target-mix science --seat-cheat-level 2` | `win_pp`, `turn_margin`, `score_ratio`, `alive_t100_pp` |
| `deity-no-diplo` | Deity 6P Continents (74×46, 9 CS, Online, 250 turns), only the Diplomatic victory closed, vs 5 calibrated Firaxis chairs; our seat in the Religious or the Science lane | the flags of `deity-no-diplo-religion` with `--victories domination,science,culture,religious,score --target-mix religion,science --assigned-lanes-stay` | `win_pp`, `turn_margin`, `score_ratio`, `t100_production` |
| `deity-no-diplo-religion` | Deity 6P Continents (74×46, 9 CS, Online, 250 turns), Diplomatic & Religious closed, vs 5 calibrated Firaxis chairs | `--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-rung -2 --rival-pace --rival-live-yields --rival-space-floor 57 --rival-victory-pace 700 --rival-lanes science:100 --rival-host-tactics --rival-war-pace 100 --victories domination,science,culture,score --target-mix science,culture,domination,civvis --turns 250 --trace` | `win_pp`, `turn_margin`, `score_ratio`, `cities_taken`, `t100_production` |
| `deity-duel-domination` | Deity 2P Pangaea Duel (44×26, 3 CS, Online, 250 turns, Domination/Score) vs 1 handicapped RHAI v5 chair | `--difficulty deity --players 2 --width 44 --height 26 --city-states 3 --map pangaea --rivals firaxis-faithful --handicap rivals --rival-chairs 1 --rival-pace --rival-mod rhai-5 --rival-host-tactics --rival-war-pace 1500 --victories domination,score --target-mix domination,civvis --turns 250 --trace` | `win_pp`, `cities_taken`, `kd_ratio`, `score_ratio` |
| `cpl-stressor-viable` | 10P CPL FFA (15 CS, CPL practice ruleset, simultaneous, visible unstacking, luxury+pact refusal, 3s/order clock, 250 turns) vs 8 competitive chairs (6 `ffa` + 2 `ffa-raid`); 2 measured CIVVIS seats on viable CPL lanes | `--table-mix cpl:100 --cpl-unstack --cpl-refuse both --cpl-seconds-per-order 3 --cpl-raiders 2 --cpl-ffa 6 --turns 250 --target-mix science,culture,domination,production,civvis` | `finish_pp`, `game_elo`, `win_pp`, `turn_margin`, `score_ratio` |
| `cpl-stressor-science` | The same 10P CPL FFA human-stressor table with both measured CIVVIS seats targeting Science | the flags of `cpl-stressor-whole` with `--target-mix science` | `finish_pp`, `game_elo`, `win_pp`, `turn_margin`, `score_ratio` |
| `cpl-stressor-whole` | The same 10P CPL FFA human-stressor table with both measured CIVVIS seats drawing from the full training target mix | `--table-mix cpl:100 --cpl-unstack --cpl-refuse both --cpl-seconds-per-order 3 --cpl-raiders 2 --cpl-ffa 6 --turns 250` | `finish_pp`, `game_elo`, `win_pp`, `turn_margin`, `score_ratio` |

Note on `rhai-5-live`: refitted on 2026-12-24 (war rate 800, then 560 in #9610,
and level — no opening rush) and aligned on 2026-12-26 with `rhai-5-live-whole`'s
calibrated rival yields and peace rate (`--rival-luxury-sales 60 --rival-live-yields
--rival-peace-rate 65`, fixing turn-61..100 early Cartography/ocean contact drift
from `4.23–4.31` rivals met by t100 down to `3.82`, vs live `3.72`). A report
says how its baseline compares with 36 live games under "Field v live games", and
warns when the two part. See [`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md), "rivals
that fight as hard as the live ones".

Since later on 2026-12-24 (PR #9542) its chairs vote on World Leader one by one,
as RHAI v5 does (`src/ai/advanced/diplomacy/host_world_leader.rs`). Before, they
turned on a seat with 15 points together, in nearly every session; live, RHAI v5
voted such a seat down in 1 of 15. The faithful chairs of the other profiles
turn in 62% to 80% of sessions, now drawn afresh in each game: until then the
draw was the same in all of them. Do not pool wins with the Diplomatic victory
on from before and after.

Note on `deity-no-diplo-religion`: refitted on 2026-12-23, and its rivals'
Culture race on 2026-12-24 (every chair plays Science and draws the visitors a
real rival does). Snapshots before 2026-12-23 played rivals that launched at a median turn 160 to 171, where real ones do
at 195. A measured seat won almost nothing there, so read their win and
turn-margin columns as unproven and replay a close call before acting on it.
See [`docs/GENE_SCREEN.md`](GENE_SCREEN.md), "Rivals on the real economy".

Note on `deity-no-diplo` (2026-12-29): the roadmap's 40% target has the
Diplomatic victory alone off, and no profile played that. This one is also the
first held to our own seat's growth at turn 100, because a rule for the first
hundred turns is priced wrong on a seat that grows unlike the live one. 96 games
a lane (seeds 991000000 on, main 812e4c38e5, each lane with its own live rules)
against 32 live games of 2026-12-06 to 12-28:

| At turn 100 | Religious | Science | Both | Live |
|---|---:|---:|---:|---:|
| our cities | 6.9 | 7.0 | 7.0 | 6.8 |
| our population | 42.6 | 46.3 | 44.4 | 42.4 |
| our Science a turn | 45 | 77 | 61 | 62 |
| our techs | 24.3 | 27.4 | 25.8 | 25.1 |
| **our Production a turn** | 116 | 150 | **133** | **92** |
| turn of a rival's Science win | 181 | 183 | 182 | 188 |
| games won | 40 of 96 | 2 of 96 | 42 of 192 | 3 of 11 and 3 of 18 |

⚠ Production is too high by almost half, in both lanes: read a rule whose gain
is Production with that in mind. The Science lane wins less than live, and at 2
wins in 96 games its win column shows only large effects: read `turn_margin`.

**Turn-100 Production source decomposition & live-scale calibration
(`production_curve --field deity-no-diplo --agents live-religion,live-science --games 48 --start-seed 991000000 --until 100`):**

| Turn-100 yield source (`deity-no-diplo`, 24 paired maps/lane) | `live-religion` | `live-science` | Pooled (`Both`) | Share of total |
|---|---:|---:|---:|---:|
| **Total city Production / turn** | **108.1 ± 6.4** | **147.1 ± 9.9** | **127.6** (live **91.7**) | **100.0%** |
| Worked tiles + city centers (`from_tiles`) | 85.5 ± 4.5 | 106.0 ± 6.5 | 95.8 | 75.0% |
| District base + adjacency (`from_districts`) | 4.6 ± 1.3 | 11.0 ± 1.8 | 7.8 | 6.1% |
| Buildings base (`from_buildings_base`: Workshops/Factories) | 3.6 ± 0.6 | 9.0 ± 1.1 | 6.3 | 4.9% |
| Domestic & international trade routes (`route_yields.production`) | 2.9 ± 0.4 | 6.5 ± 0.7 | 4.7 | 3.7% |
| Specialists (`from_specialists`) | 0.1 ± 0.1 | 0.1 ± 0.1 | 0.1 | 0.1% |
| Envoys, Amenity multipliers & policy/governor modifiers | 11.4 | 14.5 | 12.9 | 10.1% |
| Builders trained / charges worked / improved owned plots | 14.2 / 35.8 / 30.5 | 17.4 / 43.6 / 38.6 | 15.8 / 39.7 / 34.6 | — |

Three-quarters of Turn-100 Production (`95.8` of `127.6/turn`) comes from worked tiles (`30.5–38.6` improved plots, leaving only `2.7–3.2` bare worked hills and `0.6–0.7` bare worked woods across `7.0–7.6` cities) under uninterrupted native Builder waves and lower early war disruption than `rhai-5-live` (where `2.23` wars by Turn 100 hold baseline `t100_production` to `81.4/turn`). Whenever a profile's `live_reference` carries `production_100` (`deity-no-diplo`), `tools/deity_gene_screen.py` computes `production_calibration` (`sim_to_live_scale = live_mean / field_mean`, `~0.69x–0.72x`) and attaches `t100_production_calibrated` (`t100 Prod Δ (live-cal)`) alongside raw `t100_production` deltas.

⚠ **On 2026-12-30 the Firaxis chairs of every profile fought our Religion seat as a
table.** #12926 (10:40 UTC) taught our own seats to answer any founder together: they
hunt its spreaders, refuse it pacts and go to war as it comes close. Real players of
the game do not, and the RHAI chairs were let off three hours later (#12998), but not
the Firaxis ones. A seat dealt Religion with Diplomacy closed, the
same 300 maps (seeds 991200000 and 991300000):

| Program | Won | Against the row above |
|---|---:|---|
| `0d2dcc12bf`, 12-29 | 120 | |
| `9934b38185` and `471d337f38`, `main` of 12-30 23:45 UTC and 12-31 01:22 | 58 and 60 | lost 76, gained 16 (z -6.3) |
| that `main`, chairs that guard no faith (#13233) | **106** | gained 70, lost 24 (z 4.7) |

106 and 120 are level (z -1.5). Before that day a chair already did all this to a founder
with more bonuses than its own, the RHAI ones too, so an older Religion number for a seat
with a bonus is far too low: 27 of 96 then, 88 of 150 now, with Emperor's against RHAI. Do not compare a Religion seat's wins against Firaxis
chairs from in between with any others. Since #13233 no chair that stands for a
player of the game does this (`AdvancedAi::set_rival_guards_no_faith`). Any other rule
meant for our own seats still reaches the Firaxis chairs, which play the current
default rules: replay these maps after one that answers what a rival does.

Note on `--turns 120` in `rhai-5-live`: the 120-turn horizon matches the live
survival calibration window in [`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md) (turn-80
and turn-100 survival and cities lost) at roughly half the compute cost of full
250-turn games. ⚠ Do not add `--turns 250` to it to read wins: nothing in it
slows the rivals after turn 120. They win by Science at a median turn 130 (53 of
60 games), where live ones do at 173, and a seat on the live rules wins 12% there
against 38% on `rhai-5-live-whole`. The tool warns.

Note on `rhai-5-live-whole` (refitted 2026-12-25, #9791): this is the profile for
win rates. Its rivals are those of #9754 on the yields live ones have
(`--rival-live-yields`: Production 255 at turn 80 and 424 at turn 100, live 275
and 478). The first fit left that switch out and had them make about twice as
much, 583 and 814. Dearer space projects (`--rival-victory-pace`) then hold their
finish to that of 29 live Deity games RHAI v5 won by Science (2026-12-12 to 12-24:
mean turn 174, spread 15). On 2026-12-26 the chairs grew to the live city count
(#10695, #10752) and the live wonder count (#10772) and launched sooner, at a
mean turn 167 where the pass mark starts at 169, so the pace went from 480 to
620 (#10786) and, once both had been played on the same maps, to 700 (#10793).
**Since 2026-12-27 each rival pays its own price for each project and 280 is the
middle one**; the profile is held to every stage of the live space race and not to
the mean win, whose 174 mixed in an older RHAI (v5.222 wins at 166). See
`docs/CHEAT_SCALE.md`. Do not pair whole games across that change: our seat wins
fewer of the same maps because the rivals launch on time, not because it plays worse.
Seats on the live rules, every victory open:

| Settings | Games | Our wins | Our Diplomatic wins, median | Rivals' Science wins, mean | Rivals win by |
|---|---:|---:|---|---:|---|
| pace 300 | 100 | 68% | | turn 166 | Science 23, Diplomacy 8, Culture 1 |
| pace 600 | 100 | 74% | | turn 180 | Science 18, Diplomacy 5, Culture 3 |
| pace 1000 | 100 | 74% | | turn 186 | Science 11, Diplomacy 11, Culture 4 |
| pace 480, new maps | 150 | 72% | turn 146 | turn 174 | Science 35, Diplomacy 4, Culture 2, Religion 1 |
| pace 480, `--rival-statue 100:89-116`, same maps | 150 | 63% | turn 153 | turn 173 | Science 37, Diplomacy 16, Culture 2, Religion 1 |
| the same after #9804, same maps | 150 | 45% | turn 156 | turn 174 | Science 71, Diplomacy 8, Religion 3 |
| the same, new maps | 150 | 51% | turn 157 | turn 174 | Science 61, Diplomacy 6, Culture 4, Religion 3 |
| **with `--rival-peace-rate 65` (the profile since #9826), those new maps** | **150** | **38%** | **turn 161** | **turn 177** | **Science 79, Diplomacy 10, Culture 2, Religion 2** |
| the profile on main of 2026-12-25 04:00, the same maps | 150 | 26% | turn 160 | turn 173 | Science 92, Diplomacy 16, Religion 2, Culture 1 |
| **with the live Congress rules (#9854), the same maps** | **150** | **31%** | **turn 155** | **turn 173** | **Science 83, Diplomacy 17, Religion 2, Culture 1** |
| `8b76fdd595` of 2026-12-26 without the live era clock and Settler pace, maps 942000000+ | 200 | 46% | turn 157 | turn 172 | Science 95, Diplomacy 11, Religion 3 |
| **with them (#10695), the same build and maps** | **200** | **52%** | **turn 152** | **turn 169** | **Science 77, Diplomacy 15, Religion 2, Culture 1** |
| **with the pace walking a short chair's Settlers too (#10752), the same maps** | **200** | **44%** | **turn 153** | **turn 169** | **Science 96, Diplomacy 12, Religion 3** |
| with the rivals' wonder pace too (#10772), the same maps | 200 | 38% | turn 153 | turn 167 | Science 107, Diplomacy 14, Religion 2 |
| the same with `--rival-victory-pace 620` (#10786), the same maps | 200 | 48% | turn 153 | turn 171 | Science 84, Diplomacy 15, Religion 4 |
| **the same with `--rival-victory-pace 700` (the profile since #10793), the same maps** | **200** | **52%** | **turn 153** | **turn 173** | **Science 75, Diplomacy 16, Religion 4, Culture 1** |
| `2d315db103` of 2026-12-27, rivals that differ (#11689), maps 984000000+ | 300 | 59% | turn 152 | turn 177 | Science 75, Diplomacy 35, Culture 13, Religion 1 |
| **the same with a price of its own for each rival, 280 in the middle (the profile since), the same maps** | **300** | **48%** | **turn 152** | **turn 164** | **Science 137, Diplomacy 15, Culture 4, Religion 1** |
| live, Deity, 2026-12-24, Diplomatic on | 6 | 5 | turn 152 | | none |

The pass marks were written before each simulated row from "pace 480, new maps" to
"pace 700" was played:
Science wins at turn 169 to 179 and rivals' Diplomatic wins in at most 15% of
games. Without `--rival-statue` our seat finished the Statue of Liberty in 50 of
150 games; live it never has at Deity, and a rival did in all ten with every
victory on.

What it does not get right:

- **How often our seat survives** agrees with live as far as eleven games can show.
  Live Deity games against RHAI of 2026-12-24 had it alive at turn 100 in 9 of 11
  (82%, 95% range 52 to 95) and at turn 150 in 8 of 10; with `--rival-peace-rate 65`
  it is alive here in 89% and 60%. The 67% this guide gave before was of games of
  12-20 to 12-23, on older rules. Eleven games cannot tell 80% from 60%, so a rule
  that only helps us survive still needs live games.
- **Congress** is close since #9854. Our simulated seat had not learned four things
  the live one does: the Diplomatic Victory vote comes first, with the whole bank; a
  bought vote the result does not need comes back; a claim out of reach becomes a vote
  against the rival it would feed; and a result we would miss is bought when it is
  cheap. So it paid 25, 50 and 70 Favor in the sessions about turns 72, 92 and 112,
  where the live seat pays 10, 8 and 11, and most of its first claims cost more than
  it had. On the same 150 maps, before, after, and in 26 live sessions or 6 live games:

  | | Before | After | Live |
  |---|---:|---:|---:|
  | Our Favor at the vote about turn 112 / 132 / 152 (median) | 113 / 192 / 254 | 169 / 272 / 337 | 237 / 307 / 379 |
  | Diplomatic Victory votes that end with A on us | 45% of 249 | 73% of 239 | 13 of 14 |
  | Votes such a claim needs (median) | 8 | 8 | 7.5 |

  It won 47 of those maps in place of 39 (13 only with the rules, 5 only without).
  What is left is income: 5.4 Favor a turn at turn 111, live 6.8, mostly fewer
  city-states and a Diplomatic Quarter in half the games where all six live ones
  had it. Do not pool Diplomatic wins from before and after.
- **The Mahabodhi Temple is raced as it is live** (2026-12-26). A rival has
  finished it by turn 110 in 47% of 200 games and by turn 120 in 61%, live 51% and
  63% of 14 offers, and our seat wins 17 of 40 races where it founded a religion,
  live 6 of 13. No flag is needed. `python3 tools/mahabodhi_race.py --rows FILE`
  checks a batch; [`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md) has the table.
- **The world's eras turn on the live clock, and the rivals settle at the live
  pace** (2026-12-26). The eras ran three or four turns late, and the World
  Congress with them. Now the first Congress sits on turn 52 in 95% of 200
  games (live 42 of 45) and the vote for a leader opens in the fourth Congress in
  72% (live 21 of 31). Our seat wins on turn 152 or 153 in 56 of its 105 wins,
  as live (5 of 7 on turn 152); before, in 12 of 91. No flag is needed.
  Results from before are on another calendar: do not pool them.
  `python3 tools/rhai_rival_size.py --rows FILE` checks a batch;
  [`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md) has the table and what is still off.
- **One set of 150 maps can be off by a lot.** On maps 936000000 to 149 main of
  2026-12-25 04:00 won 39 where that of 01:30 had won 57 (32 only with the older, 14
  only with the newer, z 2.7). On the next 150 maps both won 35%, with our seat alive
  at turn 125 in 78% and 75% and 5.1 and 4.9 cities at turn 100: no sign of a loss.
  So the rows above that share those first maps differ partly by luck. Check a
  difference seen after the fact on maps neither arm has played before looking for
  its cause.
- **Peace** is about right since #9826. Before it a chair took nearly any offer: 303
  of 593 wars that ended in peace did so before their tenth turn, live none of 41.
  With `--rival-peace-rate 65` ([how it was fitted](gene_screens/rival_war_pace.md))
  18 of 404 do. On the same maps 33 games were won only without it and 14 only with
  it, and our seat is alive at turn 150 in 60% of games in place of 77%.
- **Aid Requests** are about right since #9804: 1.1 had passed by turn 130, live 0.95
  in 66 games. Before it 3.1 had, and 28 of our 94 Diplomatic wins came before turn
  150; now 4 of 68 do, live none of five. Six other changes of that night lie between
  the two rows, so the 18 points of wins between them are not all this one's. Do not
  pool Diplomatic wins from before and after.
- **World Games** (2026-12-29): a chair stays out of 45% of them at Immortal and Deity
  and of 83% below. Of 42 real ones against RHAI v5 the best rival had 100 points or
  less in 8 of 18 and in 20 of 24; every chair trained in every one, to a median 2,812
  points. On 200 Deity maps our seat's first places went from 1 to 17 of 104, its wins
  from 106 to 108 (3 gained, 1 lost).

Read a win effect here as a comparison of two seats on the same maps, never as a
forecast of the live rate.

Note on `rhai-5-live-science` (2026-12-25, #9791): for rules that matter when we
race for Science. With the Diplomatic victory off our seat won 0 of 150 such games
without bonuses, so no rule can win or lose one. On cheat level 2 of 6 it wins 60%
(level 1: 25%, level 3: 79%, 100 maps each at pace 600), at a median turn 164, and
rivals win by Science at turn 175 on average. (Since each rival pays its own price
for a space project, 2026-12-27: 79 of 150, median turn 158, rivals at 167.) Its
seat played the Science lane's list, so pass `--baseline-genome live-science`. Give both arms the same level. A seat
with a level reads another victory clock than one without, so do not compare this
profile's seat with a seat without bonuses, and check a rule that wins here once
more without them, on technologies and turn margin.

Note on `cpl-stressor-viable`, `cpl-stressor-science`, and `cpl-stressor-whole`:
these three profiles seat eight unmeasured competitive CPL adversaries (six `ffa`
and two `ffa-raid` chairs, rotating across the ten-player board by game index)
under the CPL practice ruleset, simultaneous turns, no barbarians, visible combat
unstacking (`--cpl-unstack`), luxury and pact refusal (`--cpl-refuse both`), and
a 3-second-per-order turn budget (`--cpl-seconds-per-order 3`), leaving two
measured CIVVIS seats per game ([`docs/CPL_FFA.md`](CPL_FFA.md)). `cpl-stressor-viable`
restricts the two measured seats to `--target-mix science,culture,domination,production,civvis`,
`cpl-stressor-science` isolates `--target-mix science`, and `cpl-stressor-whole`
draws across the full training target mix. Because random win rate on a ten-player
board is 10% per seat, all three profiles lead with `finish_pp` and `game_elo`
beside `win_pp`, `turn_margin`, and `score_ratio`.

## Screening Modes

1. **`--mode paired`** (one-at-a-time counterfactuals): runs the baseline genome
   once on seeds `S..S+N-1`, then runs one toggled arm per candidate gene on the
   exact same seeds. Every contrast is oriented **ON minus OFF**. When turning
   on a non-default version in a version family (e.g. `battle-planner` while
   `battle-planner-3` is default-on), the active sibling is swapped off and
   explicitly labelled `(vs <sibling>)`.
2. **`--mode bundle`**: compares a combined `--with TAG,... --without TAG,...`
   patch against the baseline on identical seeds.
3. **`--mode paired-random`** (paired-seed orthogonal foldover): partitions `N`
   maps across `B` equal-size blocks and runs each block with genome vector
   `+v_b` and its exact complement `-v_b` on the exact same map seeds. When `B`
   is a supported Hadamard / Plackett-Burman order (`4`, `8`, `12`, `16`, `32`)
   and the number of distinct gene families is at most `B - 1`, the block matrix
   is **Resolution IV orthogonal**: every gene receives `N` exact paired maps,
   every pair of candidate genes is strictly orthogonal (`sum x_i x_j = 0`), and
   main effects are unconfounded with all two-factor interactions — screening up
   to 11 genes on 48 paired maps in 96 total games instead of 576.
4. **`--mode random`**: runs a single `gene_screen --genes ...` randomized
   multi-gene batch (auto-expanding version families when a default-on sibling
   exists) and scores each gene with stratified bootstrap CIs and Welch z-scores.

## Graded Metrics & Prince-vs-Deity Cross-Reference

Every metric is defined on 100% of finished games (no missing-value conditioning
bias):

- **`win_pp`**: `100` if our measured seat won, else `0`.
- **`alive_t80_pp` / `alive_t100_pp`**: `100` if our seat was alive at turn 80 /
  turn 100 (read from `--trace`), else `0`.
- **`cities_lost_100` / `cities_lost`**: founded cities held by rivals at turn
  100 / game end (lower is better; sign-inverted when computing `signed_z` and
  `P(beneficial)`).
- **`score_ratio`**: our final score divided by the highest rival's final score.
- **`finish_pp`**: the share of rivals we finished ahead of: `100` for a win, else by how
  close to winning the last board had each player (`civvis::game_elo::finish`). Rows from
  before 2026-12-29 do not carry it, and the final score stands in.
- **`game_elo`**: `220` for a win and `160` times the finish, which is what the game adds
  to the seat's [Game Elo](ELO.md#in-self-play). Both stand beside every profile's primary
  metrics when not already among them (they are primary on `cpl-stressor-*` and supplementary
  elsewhere).
- **`turn_margin`**: unified signed clock margin in exact game turns relative to
  turn limit `L`: `+(L - win_turn)` when we win (earlier win is more positive),
  `-(L - death_turn)` when eliminated (later death is less negative), and
  `-(L - rival_win_turn)` on a rival victory (delaying a rival victory is less
  negative; reaching the clock is `0`).
- **`cities_taken`**: foreign cities captured during the game.
- **`t100_production`**: total city Production/turn at turn 100 (`0.0` if
  eliminated before turn 100).
- **`kd_ratio`**: `units_killed / max(1, units_lost)`.

For each metric, paired arms compute exact seed-paired differences `d_s = on_s - off_s`,
paired SE, z-score, deterministic paired bootstrap 95% CI (default 2,000
resamples), and `P(beneficial)`. Each candidate is cross-referenced against
`GENE_HEURISTIC_RANKING.md` (Prince self-play rank, default state, `Diff`,
`P(>0)`). A profile-level `composite_z` (mean `signed_z` over active primary
metrics) summarizes overall Deity direction, computes Spearman rank correlation
against Prince `Diff`, and classifies each gene as `AGREE`, `INVERSION`
(`strong` when `|composite_z| >= 1.5` or a primary metric reaches `|signed_z| >= 1.96`
opposite Prince; `leaning` for `0.75 <= |composite_z| < 1.5`), or `unresolved`.

On multi-measured-seat boards (such as `cpl-stressor-*`, which seats two measured
CIVVIS seats alongside eight unmeasured CPL chairs), `extract_game_records`
evaluates each measured seat against all nine other seats on the board (`rival`
chairs and co-measured CIVVIS seats alike) when deriving `score_ratio`,
`rival_victory`, `rival_win_turn`, and fallback `finish_pp`. Paired evaluations
(`--mode paired`, `--mode bundle`, `--mode paired-random`) and inter-block drift
checks aggregate measured seats on each `seed` into one game cluster
(`cluster_records_by_seed`) by taking the elementwise mean across the game's
measured seats, keeping independent map seeds (`pairs = len(common_seeds)`) as
the unit of paired difference, bootstrap resampling, and sign testing without
dropping seats or pseudo-replicating within-game outcomes. A paired seed counts
as `changed` when any measured seat on that seed diverges; `wins_gained` and
`wins_lost` compare total measured-seat wins on each seed; and arm summaries
(`on_summary`, `off_summary`, `baseline_summary`) aggregate across all measured
seat records.

## Multi-Block Independent Confirmation & Butterfly-Bias Detection

In shared-baseline screens (`--mode paired` and `--mode bundle`), deterministic
chaos can cause a single shared baseline to draw a lucky or unlucky trajectory
that biases every diverging arm in the same direction (butterfly regression to
the mean). `tools/deity_gene_screen.py` guards against this in two ways:

1. **Multi-block independent confirmation (`--confirm-blocks K --block-stride S`):**
   runs `K` disjoint seed blocks (`start_seed + b * block_stride`), each with
   its own independent baseline and candidate arm(s), validates zero seed
   overlap across blocks, and reports per-block `composite_z`, cross-block sign
   consistency (`confirmed-helps`, `confirmed-hurts`, `consistent-weak`,
   `sign-flip`, `partial-inert`, `inert`), per-block baseline summaries, and
   pooled paired metrics over all `K * N` maps.
   `confirmed-helps` and `confirmed-hurts` need a pooled `helps` or `hurts`
   with every block of that sign; a pooled lean with every block of one sign is
   `consistent-weak` (see "What the labels are worth", below).
2. **Shared-baseline butterfly-bias diagnostic (`butterfly_bias`):** evaluated
   automatically on shared-baseline runs in `arm - baseline` coordinates (so
   mixed drops and additions are oriented consistently against the shared
   baseline). Flags when:
   - `>= 80%` of active arms (with at least 3 active arms) shift in the same
     direction relative to the shared baseline in any block or pooled;
   - any arm flips `composite_z` sign between confirmation blocks, or flips a
     primary metric that reached `|signed_z| >= 1.5` in one block; or
   - independent block baselines drift apart by `|Welch z| >= 2.5` on a primary
     metric.
3. **Paired map-change concordance, active-pair efficiency & discordant win sign
   test (`--mode paired` and `--mode bundle`, single-block and multi-block):**
   - Every paired or bundle arm records `changed_pairs`, `active_share`
     (`changed_pairs / pairs`), `inert` (`changed_pairs == 0`), and
     `paired_efficiency_x` (`1.0 / active_share` when `active_share > 0`, `null`
     when `0`) in the JSON report, the main Markdown summary table (`Changed`
     column), and each arm's detail section. `changed_pairs == 0` identifies a
     rule that never altered a tracked outcome, metric, or turn on that baseline
     genome; for conditional or late-game rules active on only a fraction of
     maps, `1.0 - active_share` of map pairs cancel identically (`ON == OFF`,
     `d_s = 0`), yielding `paired_efficiency_x` variance reduction over
     multi-gene foldover screens where co-toggled rules perturb every map.
   - Every paired or bundle arm also records `wins_gained` (`ON` won and `OFF`
     lost), `wins_lost` (`OFF` won and `ON` lost), `wins_tied` (`ON` and `OFF`
     had the same win outcome), and `win_sign_p` — the exact two-sided
     `Binomial(wins_gained + wins_lost, 0.5)` p-value over discordant win pairs
     (`1.0` when `wins_gained + wins_lost == 0`) — in both JSON and Markdown
     (`Wins +/− (sign p)` column and arm concordance summary).
4. **Foldover butterfly-spillover diagnostic (`foldover_spillover` in
   `--mode paired-random`):**
   - Measures `foldover_diverged_pairs` and `foldover_diverged_share` across all
     paired block halves `(block_a, block_b)`. When at least `4` orthogonal gene
     factors (`len(grouped_candidates) >= 4`) are co-toggled and
     `foldover_diverged_share >= 0.85`, emits a `foldover_spillover` warning in
     JSON and Markdown noting that co-toggled genes perturbed `X%` of map pairs
     (removing `ON == OFF` seed cancellation for sparse or late rules, which can
     create apparent deltas on `0%`-active inert rules) and recommending
     `--mode paired --confirm-blocks 2` to confirm candidates or verify
     inertness.

## What the labels are worth (2026-12-26)

**A rule that does nothing is called a help often enough that a label on a few
hundred games decides little.** Measured on real games with an exact null: the
1,200 paired games of #10574 (600 maps a shape, two builds), where for each map
a coin decides which build is called ON, drawn 2,000 times at each size and
read by this tool as two blocks:

| Shape, pairs | pooled `helps` | pooled `leans-helps` | `confirmed-helps`, old rule | `confirmed-helps` now | wins ON - OFF, middle 90% of draws |
|---|---|---|---|---|---|
| `rhai-5-live-whole`, 2 x 48 | 8.7% | 6.9% | 12.8% | 6.7% | -7.3 to +8.3 points |
| `rhai-5-live-whole`, 2 x 150 | 8.8% | 5.8% | 11.8% | 7.0% | -4.7 to +4.7 |
| `rhai-5-live-whole`, 2 x 300 | 9.5% | 5.8% | 11.8% | 7.1% | -3.2 to +3.2 |
| `rhai-5-live-science`, 2 x 48 | 6.0% | 11.1% | 14.2% | 5.2% | -6.2 to +6.2 |
| `rhai-5-live-science`, 2 x 150 | 5.1% | 7.9% | 10.9% | 4.5% | -4.0 to +3.7 |
| `rhai-5-live-science`, 2 x 300 | 4.7% | 8.4% | 11.1% | 3.9% | -2.7 to +2.7 |

So on 96 games of one shape a rule that does nothing reads `helps` or
`leans-helps` one time in six, and "+2 wins of 96" is well inside what chance
gives. The rates do not fall with more games, because the labels are cuts of a
z-score; what more games buy is that a rule which does help can reach them.
A PR that looks at four shapes and a dozen readings and quotes the good ones
will find a good one for most rules.

**What that cost.** Nine PRs of 2026-12-26 each switched a rule on for our
seats after such a test (48 to 416 games) that read as a gain; the gains they
reported sum to about +20 and +13 points of wins on the two whole-game shapes.
Played together against the build without them, on 600 fresh maps a shape, the
45 lines they added are worth -0.9 points of wins (standard error 1.3; #10574,
rows in the PR). Part of each small test's reading was also the rival chairs
playing the new rule, which #10564 ended.

**The rule that follows** is in `AGENTS.md` ("A rule goes on for our seats on a
test that could have failed"): a new rule merges off behind its gene, and goes
on when two blocks of at least 150 fresh maps read `confirmed-helps` on every
whole-game shape where it changes a game. A rule that does nothing passes that
on one shape one time in fifteen to twenty-five, and on both about one time in
three hundred. Until this date `confirmed-helps` was also given
to a pooled lean with both blocks of one sign, which a rule that does nothing
shows one time in eight; it now needs a pooled `helps`. The check is forty
lines of Python around `evaluate_multi_block_arm` and reads any two paired
files; it is in the description of #10636.

## Usage

**Build the program with `--profile games`, not `--release`, for a test of under about 2,000 games:**

```sh
nice -n 10 cargo build --profile games --features developer-tools --bin gene_screen --jobs 4
```

It plays the same games as the other two builds. `games` is the gate's `ci` build without its
debug assertions, and those are most of what `ci` lost to `--release`: against `ci` at one
commit, twelve whole `rhai-5-live-whole` games took 8.8% fewer instructions and 7 to 13% less
processor time (2026-12-26). Built side by side the two take as long: 324 s against 335 s from
nothing, 141 s against 140 s after an edit. The first two columns were timed on 2026-12-25 at
`c414e0298b`, with 8 jobs on an 18-core Mac under load:

| | `--release` | `--profile ci` | `--profile games` |
| --- | ---: | ---: | ---: |
| First build | 10 min 35 s | 2 min 54 s | as `ci` |
| Build after an edit to one file | not timed; it starts over each time | 2 min 0 s | as `ci` |
| Processor time for a game | 10.3 s | 11.7 s | about a tenth under `ci` |

Build with `--profile ci` to play a rule for the first time, to prove that a change plays the same
games (`tools/compare_games.py`), or to replay a game that went wrong: a rule that breaks a debug
assertion then stops the game instead of playing on. The gate's own tests always run with them.
Hosted games have a quick build of their own.

```sh
# List profiles and exact gene_screen flags
python3 tools/deity_gene_screen.py profiles

# Resolution-IV H12 orthogonal foldover screen (up to 11 genes, 48 paired maps = 96 games)
python3 tools/deity_gene_screen.py run \
  --profile rhai-5-live --mode paired-random \
  --genes battle-planner,culture-building-debt,settle-sooner,connect-the-luxury-2,surge-arm-yields-to-the-capture,medina-quarter-houses-the-districts,raids-cut-tourism \
  --games 48 --blocks 12 --start-seed 92600000 --jobs 4 --nice 10 \
  --work-dir /tmp/deity_rhai_screen --resume \
  --json /tmp/deity_rhai_screen/report.json \
  --markdown /tmp/deity_rhai_screen/report.md

# The same kind of test with its games on GitHub's runners, for this checkout's pushed commit
# (docs/VERSION_CONTROL.md, "A strategy test's games on idle runners")
python3 tools/deity_gene_screen.py run --hosted \
  --profile rhai-5-live --mode paired --genes settle-sooner \
  --games 300 --start-seed 93500000 --work-dir ~/deity_settle

# Single-gene paired counterfactuals against shared baseline on Deity (no Diplo/Religion)
python3 tools/deity_gene_screen.py run \
  --profile deity-no-diplo-religion --mode paired \
  --genes connect-the-luxury-2,surge-arm-yields-to-the-capture \
  --games 48 --jobs 4 --work-dir /tmp/deity_nodip --resume

# Bundle A/B test (--with / --without) on Deity 2P Pangaea Duel
python3 tools/deity_gene_screen.py run \
  --profile deity-duel-domination --mode bundle \
  --with siege-train,first-builder-reserve \
  --without napoleon-establishments-before-the-army \
  --games 48 --jobs 4

# 2-block independent confirmation paired screen on Deity (no Diplo/Religion)
python3 tools/deity_gene_screen.py run \
  --profile deity-no-diplo-religion --mode paired \
  --genes fog-yields-to-a-stranded-settler,commercial-hub-in-the-strategic-queue \
  --games 48 --confirm-blocks 2 --block-stride 100000 --start-seed 95500000 \
  --jobs 4 --nice 10 --work-dir /tmp/deity_nodip --resume

# 2-block bundle A/B test (--with / --without) on rhai-5-live
python3 tools/deity_gene_screen.py run \
  --profile rhai-5-live --mode bundle \
  --without fog-yields-to-a-stranded-settler,score-seat-takes-what-pays,campaign-weighs-the-tourism-leader \
  --games 64 --confirm-blocks 2 --block-stride 100000 --start-seed 95200000 \
  --jobs 4 --nice 10

# Re-analyze saved JSONLs without re-running simulations
python3 tools/deity_gene_screen.py analyze --manifest /tmp/deity_rhai_screen/manifest.json
```

---

## Dated Snapshot — 2026-12-23 UTC (`rhai-5-live`, 48 Paired Maps)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-23 06:46 UTC
- **Profile:** `rhai-5-live` (Deity 6P Continents, 120 turns, `--rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 1200 --trace`)
- **Design:** `paired-random` (`orthogonal-hadamard-12`: 12 Plackett-Burman $H_{12}$ foldover blocks × 4 maps/block = **48 exact paired maps per gene**, 96 total games, seeds `92600000..92600047`)
- **Binary:** commit `fa64d8e2ae74` · 828 genes sha `4fe68592df2b` · binary sha `61315a01c7b6` · baseline genome from `docs/gene_ledger.json` (477 default-on genes)
- **Cohort mean (96 games):** win `0.0%` (0/96), alive at t80 `75.0%`, alive at t100 `58.3%`, cities lost at t100 `2.43`, score ratio `0.099x`, turn margin `-17.6t`, t100 production `36.7` (tracking `docs/CHEAT_SCALE.md`'s live RHAI v5.222 survival calibration: 79% alive t80, 64% alive t100, 2.03 cities lost)
- **Cohort:** 4 top Prince default-OFF candidates (`battle-planner`, `culture-building-debt`, `settle-sooner`, `connect-the-luxury-2`), 3 worst Prince default-ON candidates (`surge-arm-yields-to-the-capture`, `medina-quarter-houses-the-districts`, `raids-cut-tourism`), plus 4 survival/combat anchors accommodated for free in $H_{12}$ (`garrison-under-fire`, `napoleon-establishments-before-the-army`, `siege-train`, `first-builder-reserve`)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.409` across all 11 genes · **Inversions:** 3 (`culture-building-debt`, `settle-sooner`, `napoleon-establishments-before-the-army`)

All deltas below are **ON minus OFF** over 48 exact paired maps (bootstrap 95% CIs from 2,000 resamples). Note that binary win rate (`Win Δ`) was `0.0pp` for every gene at 120 turns, whereas the graded metrics resolved clear `|z| > 2` effects in 96 total games.

| Deity Rank | Gene | Prince Rank / Default / Diff (P(>0)) | Alive t80 Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Turn margin Δ | t100 Prod Δ | K/D Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | `garrison-under-fire` | #6 · **on** · +1.98% (100.0%) | **+12.5pp** [+2.1, +23.0] (z=+2.21) | +12.5pp [-2.1, +27.1] (z=+1.63) | +0.02 [-0.48, +0.58] (z=+0.08) | +0.007x [-0.008, +0.024] (z=+0.91) | **+6.3t** [+0.5, +12.5] (z=+2.04) | +7.4 (z=+1.19) | -0.32x (z=-0.83) | +1.17 | AGREE (strong) |
| 2 | `connect-the-luxury-2` (vs `connect-the-luxury`) | #40 · off · +0.53% (99.8%) | -8.3pp [-20.8, +2.1] (z=-1.43) | +8.3pp [-6.2, +22.9] (z=+1.07) | -0.48 [-1.00, +0.04] (z=-1.85) | +0.008x [-0.007, +0.024] (z=+1.02) | +0.3t [-6.1, +6.4] (z=+0.10) | **+14.5** [+3.0, +26.0] (z=+2.46) | +0.67x (z=+1.76) | +0.63 | unresolved |
| 3 | `first-builder-reserve` | #32 · off · +0.59% (100.0%) | -4.2pp [-14.6, +8.3] (z=-0.70) | +12.5pp [-2.1, +27.1] (z=+1.63) | **-0.52** [-1.04, -0.04] (z=-2.02) | -0.007x [-0.023, +0.008] (z=-0.88) | -0.4t [-7.0, +5.7] (z=-0.12) | -0.1 (z=-0.02) | -0.15x (z=-0.38) | +0.52 | AGREE (strong) |
| 4 | `siege-train` | #28 · off · +0.63% (99.5%) | -4.2pp [-14.6, +6.2] (z=-0.70) | +4.2pp [-10.4, +20.8] (z=+0.53) | **-0.56** [-1.06, -0.06] (z=-2.20) | -0.000x [-0.016, +0.017] (z=-0.04) | -2.1t [-8.1, +3.8] (z=-0.65) | +7.6 (z=+1.22) | -0.36x (z=-0.93) | +0.50 | AGREE (strong) |
| 5 | `raids-cut-tourism` | #818 · **on** · -0.47% (3.3%) | +4.2pp [-8.3, +16.7] (z=+0.70) | +0.0pp [-14.6, +16.7] (z=+0.00) | +0.23 [-0.25, +0.77] (z=+0.86) | +0.003x [-0.013, +0.018] (z=+0.31) | +2.5t [-3.5, +9.0] (z=+0.79) | -1.7 (z=-0.27) | +0.36x (z=+0.92) | +0.04 | unresolved |
| 6 | `medina-quarter-houses-the-districts` | #759 · **on** · -0.28% (8.4%) | +4.2pp [-8.3, +14.6] (z=+0.70) | +4.2pp [-10.4, +20.8] (z=+0.53) | +0.15 [-0.35, +0.73] (z=+0.54) | -0.007x [-0.022, +0.009] (z=-0.86) | +0.8t [-5.3, +7.1] (z=+0.25) | -5.6 (z=-0.91) | **+0.97x** [+0.33, +1.74] (z=+2.64) | -0.04 | unresolved |
| 7 | `battle-planner` (vs `battle-planner-3`) | #21 · off · +0.86% (100.0%) | +4.2pp [-8.3, +16.7] (z=+0.70) | -4.2pp [-20.8, +10.4] (z=-0.53) | +0.02 [-0.48, +0.54] (z=+0.08) | -0.010x [-0.026, +0.005] (z=-1.29) | -2.4t [-8.5, +3.7] (z=-0.75) | +3.0 (z=+0.49) | -0.70x [-1.51, -0.05] (z=-1.84) | -0.30 | unresolved |
| 8 | `culture-building-debt` | #118 · off · +0.28% (86.5%) | **-12.5pp** [-25.0, -2.1] (z=-2.21) | -12.5pp [-27.1, +2.1] (z=-1.63) | -0.10 [-0.60, +0.42] (z=-0.39) | +0.001x [-0.016, +0.017] (z=+0.18) | -5.3t [-11.3, +1.0] (z=-1.71) | -2.7 (z=-0.43) | +0.30x (z=+0.78) | -0.82 | **INVERSION (strong)** |
| 9 | `surge-arm-yields-to-the-capture` | #778 · **on** · -0.32% (16.8%) | -4.2pp [-16.7, +6.2] (z=-0.70) | -12.5pp [-27.1, +2.1] (z=-1.63) | +0.23 [-0.25, +0.77] (z=+0.86) | -0.006x [-0.023, +0.010] (z=-0.79) | -5.4t [-11.3, +0.3] (z=-1.74) | -7.6 (z=-1.24) | -0.20x (z=-0.52) | -1.00 | AGREE (leaning) |
| 10 | `settle-sooner` | #34 · off · +0.58% (98.4%) | +0.0pp [-10.4, +12.5] (z=+0.00) | -4.2pp [-18.8, +10.4] (z=-0.53) | +0.31 [-0.19, +0.83] (z=+1.18) | **-0.020x** [-0.037, -0.006] (z=-2.64) | -2.2t [-8.8, +3.8] (z=-0.69) | -9.0 (z=-1.47) | -0.10x (z=-0.25) | -1.09 | **INVERSION (strong)** |
| 11 | `napoleon-establishments-before-the-army` | #72 · **on** · +0.39% (97.5%) | -4.2pp [-16.7, +8.3] (z=-0.70) | -8.3pp [-22.9, +6.2] (z=-1.07) | +0.40 [-0.08, +0.92] (z=+1.51) | -0.013x [-0.028, +0.003] (z=-1.64) | -4.3t [-10.5, +1.4] (z=-1.36) | -4.2 (z=-0.67) | -0.41x (z=-1.06) | -1.23 | **INVERSION (leaning)** |

### Key Takeaways from the 2026-12-23 Snapshot

1. **Three clear Prince-vs-Deity inversions emerged in 96 games:**
   - **`settle-sooner`** (Prince #34, +0.58%, `P(>0) = 98.4%`, off): dropped final
     score ratio by **`-0.020x`** (`0.110x` → `0.089x`, `z = -2.64`,
     `P(beneficial) = 0.3%`), cost `-9.0` t100 Production (`z = -1.47`), and
     increased cities lost by `+0.31`. Rushing Settlers onto nearer/weaker sites
     pays on Prince self-play but leaves cities weaker and harder to hold under
     Deity RHAI pressure.
   - **`culture-building-debt`** (Prince #118, +0.28%, `P(>0) = 86.5%`, off):
     dropped turn-80 survival by **`-12.5pp`** (`81.2%` → `68.8%`, `z = -2.21`,
     `P(beneficial) = 1.1%`), turn-100 survival by `-12.5pp` (`z = -1.63`), and
     turn margin by `-5.3t` (`z = -1.71`). Prioritizing Theater Square building
     debt diverts hammers away from defense during the early war window.
   - **`napoleon-establishments-before-the-army`** (Prince #72, +0.39%,
     `P(>0) = 97.5%`, **currently default ON**): ranked **dead last (#11/11)**
     on `rhai-5-live` (`composite_z = -1.23`), hurting every primary metric
     (`score_ratio -0.013x z=-1.64`, `cities_lost_100 +0.40 z=+1.51`,
     `turn_margin -4.3t z=-1.36`, `alive_t100 -8.3pp z=-1.07`). Lowering the
     peacetime army floor to 0.6× pays in peaceful self-play and leaves the seat
     under-defended against RHAI's sudden joint wars.
2. **Positive controls and Deity-validated promotions:**
   - **`garrison-under-fire`** (Prince #6, **on**) ranked **#1/11** on Deity
     (`Alive t80 +12.5pp z=+2.21`, `Turn margin +6.3t z=+2.04`, `Alive t100 +12.5pp`),
     confirming sensitivity of the 48-pair design.
   - **`connect-the-luxury-2`** (replacing default-on `connect-the-luxury`,
     Prince #40) produced the strongest economic lift of the cohort
     (**`t100 Prod +14.5 [+3.0, +26.0] z=+2.46`**, `44.0` vs `29.4`), cut cities
     lost by `-0.48` (`z = -1.85`), and improved K/D by `+0.67x` (`z = +1.76`).
   - **`first-builder-reserve`** (`cities_lost_100 -0.52 z=-2.02`,
     `Alive t100 +12.5pp z=+1.63`) and **`siege-train`** (`cities_lost_100 -0.56 z=-2.20`)
     both significantly reduced city losses under RHAI siege pressure.
   - **`battle-planner`** (v1 replacing default-on `battle-planner-3`, Prince
     #21) did **not** beat `battle-planner-3` on Deity (`Score ratio -0.010x z=-1.29`,
     `K/D -0.70x [-1.51, -0.05] z=-1.84`), cautioning against promoting v1 over v3
     from Prince rankings alone.
3. **Worst Prince default-ON candidates:**
   - **`surge-arm-yields-to-the-capture`** (Prince #778, **on**) hurt across
     every survival and economy axis (`Alive t100 -12.5pp z=-1.63`,
     `Turn margin -5.4t z=-1.74`, `t100 Prod -7.6 z=-1.24`), agreeing with
     Prince that it is a prime withhold/cull candidate.
   - **`raids-cut-tourism`** (Prince #818, **on**) and
     **`medina-quarter-houses-the-districts`** (Prince #759, **on**) were flat on
     early-game survival (`composite_z` `+0.04` and `-0.04`) and require full
     250-turn `deity-no-diplo-religion` confirmation before a Deity verdict.

---

## Dated Snapshot — 2026-12-23 UTC (Stage A Paired Confirmation of `#8698`/`#8704` Swaps)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-23 17:37–20:04 UTC
- **Binary:** commit `0055096bc8d3` · 830 screenable genes sha `cb1070cb01cf` · binary sha `83af966781c8` · `DEPLOYMENT_GENOME` 469 default-ON tags; live effective genome (`DEPLOYMENT_GENOME ∪ deploy/live-force-on.txt`) 699 active tags; Science effective genome (`live ∪ deploy/lane-force-on/science.txt`) 704 active tags
- **Profiles & Seeds:**
  - `rhai-5-live`: **64 exact paired maps** (120 turns, seeds `93100000..93100063`) — `DEPLOYMENT_GENOME` baseline: alive t80 `73.4%`, alive t100 `53.1%`, cities lost t100 `2.33`, score ratio `0.088x`, turn margin `-19.8t`, t100 prod `27.6`; live effective baseline: alive t80 `70.3%`, alive t100 `48.4%`, cities lost t100 `2.52`, score ratio `0.089x`, turn margin `-21.4t`, t100 prod `24.1`
  - `deity-no-diplo-religion`: **48 exact paired maps** (250 turns, seeds `93200000..93200047`) — `DEPLOYMENT_GENOME` baseline: alive t100 `100.0%`, cities lost t100 `0.06`, score ratio `0.360x`, turn margin `-92.4t`, t100 prod `111.1`; live effective baseline: alive t100 `100.0%`, cities lost t100 `0.17`, score ratio `0.310x`, turn margin `-92.9t`, t100 prod `87.2`

| Candidate / Bundle | Base | `rhai-5-live` (64 pairs, 120t) | `deity-no-diplo-religion` (48 pairs, 250t) | Decision |
|---|---|---|---|---|
| **Shipped live cut:** prune 22 off-lane leaks + drop `settle-sooner` (`deploy/live-force-on.txt` 508 → 485) | live (699) | **Comp z `+0.42`**: Alive t80 `+3.1pp`, Alive t100 `+7.8pp` (`48.4%→56.2%`, z=+1.04), Cities lost `-0.22` (z=-0.91), Turn margin `+3.3t` (z=+1.00) | **Comp z `+0.62`**: Turn margin `+0.8t`, Score ratio `+0.006x`, Cities taken `+0.04` (z=+1.43), t100 Prod `+0.4` | **KEPT** |
| Prune 22 off-lane default-OFF leaks alone (all 22 remain in `deploy/lane-force-on/{culture,science,religious}.txt`) | live (699) | **Comp z `+0.14`** (22/64 changed): Alive t80/t100 `+0.0pp`, Cities lost `+0.00`, Score ratio `+0.001x` | Mixed seats: Score ratio `+0.007x` (z=+1.37), Turn margin `-0.8t` (all `-t` on Culture seats lacking `culture.txt` in sim); **non-lane `domination,civvis` (48 pairs): Comp z `+0.78`** (Score ratio `+0.003x`, Turn margin `+0.1t`, Cities taken `+0.02`, t100 Prod `+0.1`) | **KEPT** |
| Drop `settle-sooner` alone (strong `#8698` Deity inversion) | live (699) | **Comp z `+0.04`** (64/64 changed): Alive t100 `+1.6pp`, Cities lost `-0.16` (z=-0.68), Turn margin `+1.2t` | **Comp z `+0.63`** (48/48 changed): Score ratio `+0.018x` (z=+1.38), t100 Prod `+2.2`, Cities taken `+0.02` | **KEPT** |
| **Shipped Science swap:** `science-victory-drive-2` → `science-victory-drive` (`deploy/lane-force-on/science.txt`) | science (704, `--target-mix science`) | **Comp z `+1.07`** (2/64 changed): Alive t100 `+1.6pp`, Turn margin `+0.47t` (z=+1.35), Score ratio `+0.000x` (z=+1.15), K/D `+0.05x` | Comp z `-0.19` (8/48 changed): Turn margin `+0.38t` (z=+0.83), 0 survival/city-loss regression, Score ratio `-0.004x`; removes only `[FORCED WORSE]` `deployment_cross` in `science.txt` | **KEPT** |
| `--without napoleon-establishments-before-the-army,surge-arm-yields-to-the-capture` (`DEPLOYMENT_GENOME` only; `genes.rs` untouched) | dep (469) | **Comp z `+0.00` (0/64 changed!)**: exact `0.000` on every metric (neither condition triggers in 120t RHAI) | **Comp z `-1.02`** (2/48 changed): Turn margin `-0.6t` (z=-1.03), Score ratio `-0.002x` (z=-1.04), t100 Prod `-1.5` | **REJECTED** (do not cull in `genes.rs`) |
| Add `connect-the-luxury-2` (clobbers default-ON `connect-the-luxury`) | live (699) | **Comp z `-0.27`** (21/64 changed): **t100 Prod `-3.2` [-6.5, -0.6] (z=-2.06, P=0.9%)**, Alive t80 `-3.1pp`, Score ratio `-0.003x` | **Comp z `-0.22`** (17/48 changed): t100 Prod `-1.5` (z=-1.02), Cities lost `+0.02` | **REJECTED** |
| Swap `first-builder-reserve-2` → `first-builder-reserve` | live (699) | **Comp z `-0.65`** (6/64 changed): Alive t80 `-1.6pp`, Cities lost `+0.03`, t100 Prod `-0.6` | **Comp z `-0.34`** (4/48 changed): Score ratio `-0.005x` (z=-1.03), t100 Prod `-0.3`, Turn margin `+0.3t` | **REJECTED** |
| Add `builder-supply-floor` | live (699) | **Comp z `-1.05`** (2/64 changed): Score ratio `-0.000x` (z=-1.05), K/D `-0.004x` | Comp z `+1.00` (5/48 changed): Turn margin `+0.1t`, Score ratio `+0.000x`; Prince `#743` (`-0.26%`, P=10.5%) | **REJECTED** |
| Drop `[FORCED WORSE]` `naval-recon-2` + `merchant-confederation-earns-its-slot-2` | live (699) | **Comp z `-0.70`**: Alive t100 `-1.6pp`, Turn margin `-0.7t` (z=-1.42), t100 Prod `-1.2` (z=-1.70) | Comp z `+0.03`: Turn margin `-0.3t`, t100 Prod `-0.3`, Cities taken `+0.02` | **REJECTED** |

### Methodological Lesson from Stage A

1. **Always confirm orthogonal foldover (`paired-random`) hits with isolated paired counterfactuals before shipping.** Because a foldover design flips all $K$ factors simultaneously in every block, even an **inert** gene inherits background multi-factor variance (`SE > 0`) and can produce $|z| \approx 1.0\text{–}1.3$ by chance. Exact single-bundle paired testing proved `napoleon-establishments-before-the-army` + `surge-arm-yields-to-the-capture` changed **0/64** `rhai-5-live` games (RHAI's starting 5-Warrior armies keep `neighbour_power > 1.5 * power`, and air-surge arming is not reached by t120) and slightly hurt when removed on `deity-no-diplo-religion` (`comp_z = -1.02`).
2. **Test live-list edits against the resolved live genome (`DEPLOYMENT_GENOME ∪ deploy/live-force-on.txt`), not bare `DEPLOYMENT_GENOME`.** On the live baseline, clobbering `connect-the-luxury` with `connect-the-luxury-2` cut turn-100 Production by `-3.2` (`z = -2.06`, `P = 0.9%`) on `rhai-5-live` and `-1.5` (`z = -1.02`) on `deity-no-diplo-religion`, reversing the bare-genome $H_{12}$ signal. Meanwhile, pruning the 22 off-lane leaks + `settle-sooner` improved both `rhai-5-live` (`comp_z = +0.42`, Alive t100 `+7.8pp`) and `deity-no-diplo-religion` (`comp_z = +0.62`).

---

## Dated Snapshot — 2026-12-23 UTC (Stage B $H_{32}$ Sweep — 31 Default-ON Peacetime/Economy Genes on `rhai-5-live`, 64 Paired Maps)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-23 19:16 UTC
- **Profile:** `rhai-5-live` (Deity 6P Continents, 120 turns, `--rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 1200 --trace`)
- **Design:** `paired-random` (`orthogonal-hadamard-32`: 32 Hadamard $H_{32}$ foldover blocks × 2 maps/block × 2 complementary arms = **64 exact paired maps per gene**, 128 total games, seeds `92700000..92700063`)
- **Binary:** commit `0055096bc8d3` · 830 genes sha `cb1070cb01cf` · binary sha `83af966781c8` · baseline `DEPLOYMENT_GENOME` (469 default-ON genes)
- **Cohort mean (128 games):** win `0.0%` (0/128), alive at t80 `73.4%`, alive at t100 `59.4%`, cities lost at t100 `1.98`, score ratio `0.097x`, turn margin `-18.2t`, t100 production `30.9`, K/D `2.75x`
- **Cohort:** 31 universal, distinct-family, currently default-ON peacetime/economy/army-floor-cut/expansion/gold-spend genes (zero overlap with the earlier $H_{12}$ cohort)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.418` across all 31 genes · **Inversions:** 4 (`early-settler-floor`, `napoleon-fortresses-spare-the-army`, `napoleon-sallies-from-the-lines`, `plaza-serves-the-scientist-3`)

All deltas below are **ON minus OFF** over 64 exact paired maps (bootstrap 95% CIs from 2,000 resamples; binary `Win Δ` was `0.0pp` at 120t). Per Stage A's lesson, treat every foldover hit below as a prioritized **candidate for exact single-gene paired confirmation** before modifying `DEPLOYMENT_GENOME`.

| Deity Rank | Gene | Prince Rank / Default / Diff (P(>0)) | Alive t80 Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Turn margin Δ | t100 Prod Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | `trade-district-before-the-library` | #20 · **on** · +0.86% (99.9%) | +6.2pp (z=+1.00) | **+18.8pp** (z=+2.83) | **-0.52** (z=-2.53) | **+0.016x** (z=+2.23) | **+7.2t** (z=+2.44) | +7.5 (z=+1.68) | +2.15 | AGREE (strong) |
| 2 | `builders-work-through-raiders` | #2 · **on** · +4.67% (100.0%) | +9.4pp (z=+1.52) | +9.4pp (z=+1.35) | -0.17 (z=-0.81) | +0.012x (z=+1.69) | +4.4t (z=+1.45) | **+14.8** (z=+3.56) | +1.34 | AGREE (leaning) |
| 3 | `gold-buys-the-idle-trader` | #15 · **on** · +0.98% (99.7%) | +9.4pp (z=+1.52) | +6.2pp (z=+0.89) | -0.08 (z=-0.37) | +0.009x (z=+1.22) | +4.2t (z=+1.39) | +3.0 (z=+0.67) | +1.00 | AGREE (leaning) |
| 4 | `strategic-wonders` | #349 · **on** · +0.07% (59.6%) | +0.0pp (z=+0.00) | -3.1pp (z=-0.44) | **-0.45** (z=-2.19) | +0.010x (z=+1.29) | -2.3t (z=-0.75) | +6.9 (z=+1.55) | +0.76 | AGREE (strong) |
| 5 | `expansion-schedule` | #153 · **on** · +0.26% (86.1%) | +6.2pp (z=+1.00) | +9.4pp (z=+1.35) | -0.05 (z=-0.22) | +0.003x (z=+0.46) | +3.8t (z=+1.26) | -2.4 (z=-0.54) | +0.76 | AGREE (leaning) |
| 6 | `industry-before-the-army` | #230 · **on** · +0.18% (83.5%) | +3.1pp (z=+0.50) | +9.4pp (z=+1.35) | -0.20 (z=-0.96) | +0.001x (z=+0.16) | +4.1t (z=+1.34) | -3.6 (z=-0.79) | +0.74 | unresolved |
| 7 | `campus-before-the-army-2` | #112 · **on** · +0.31% (93.2%) | +3.1pp (z=+0.50) | +9.4pp (z=+1.35) | -0.20 (z=-0.96) | +0.001x (z=+0.15) | +1.8t (z=+0.58) | -1.3 (z=-0.28) | +0.74 | unresolved |
| 8 | `granary-before-the-army-2` | #479 · **on** · -0.02% (46.8%) | +3.1pp (z=+0.50) | +12.5pp (z=+1.82) | -0.14 (z=-0.66) | -0.007x (z=-0.89) | +3.3t (z=+1.07) | -0.1 (z=-0.03) | +0.52 | unresolved |
| 9 | `commercial-hub-claims-a-peace-queue` | #185 · **on** · +0.23% (83.8%) | +3.1pp (z=+0.50) | +0.0pp (z=+0.00) | +0.17 (z=+0.81) | +0.012x (z=+1.67) | -0.3t (z=-0.10) | +6.7 (z=+1.49) | +0.34 | unresolved |
| 10 | `napoleon-frontier-rests-on-nature` | #54 · **on** · +0.45% (97.3%) | +0.0pp (z=+0.00) | -3.1pp (z=-0.44) | -0.23 (z=-1.10) | +0.005x (z=+0.69) | -2.5t (z=-0.83) | +3.7 (z=+0.83) | +0.34 | unresolved |
| 11 | `campus-buildings-first` | #141 · **on** · +0.28% (81.1%) | +3.1pp (z=+0.50) | +0.0pp (z=+0.00) | -0.14 (z=-0.66) | -0.003x (z=-0.46) | +1.1t (z=+0.36) | +3.1 (z=+0.68) | +0.17 | unresolved |
| 12 | `pillaged-districts-repair-first` | #65 · **on** · +0.40% (97.3%) | -9.4pp (z=-1.52) | +0.0pp (z=+0.00) | **-0.45** (z=-2.19) | -0.000x (z=-0.03) | -1.9t (z=-0.62) | +1.8 (z=+0.39) | +0.16 | AGREE (strong) |
| 13 | `napoleon-keeps-one-line` | #60 · **on** · +0.42% (97.9%) | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | -0.02 (z=-0.07) | +0.004x (z=+0.50) | -0.2t (z=-0.07) | +0.7 (z=+0.15) | +0.14 | unresolved |
| 14 | `opportunistic-war` | #182 · **on** · +0.23% (89.7%) | +6.2pp (z=+1.00) | +0.0pp (z=+0.00) | +0.27 (z=+1.26) | +0.006x (z=+0.79) | +2.2t (z=+0.71) | -1.0 (z=-0.22) | +0.13 | unresolved |
| 15 | `nearly-built-keeps-its-queue` | #116 · **on** · +0.30% (83.3%) | +3.1pp (z=+0.50) | +3.1pp (z=+0.44) | -0.05 (z=-0.22) | -0.005x (z=-0.63) | +2.6t (z=+0.86) | +0.7 (z=+0.16) | +0.13 | unresolved |
| 16 | `gold-buys-the-production-tile` | #8 · **on** · +1.76% (100.0%) | +6.2pp (z=+1.00) | +0.0pp (z=+0.00) | +0.23 (z=+1.10) | +0.004x (z=+0.55) | +0.8t (z=+0.25) | +0.6 (z=+0.12) | +0.11 | unresolved |
| 17 | `gold-buys-the-backlog-builder` | #260 · **on** · +0.15% (67.6%) | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | -0.20 (z=-0.96) | -0.006x (z=-0.77) | -0.8t (z=-0.26) | +1.4 (z=+0.30) | +0.05 | unresolved |
| 18 | `rapid-city-expansion-2` | #26 · **on** · +0.73% (100.0%) | +3.1pp (z=+0.50) | +0.0pp (z=+0.00) | +0.20 (z=+0.96) | +0.003x (z=+0.41) | -0.4t (z=-0.12) | -0.7 (z=-0.16) | -0.01 | unresolved |
| 19 | `campus-unlock-every-lane` | #98 · **on** · +0.33% (94.1%) | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | -0.11 (z=-0.51) | -0.005x (z=-0.62) | +1.2t (z=+0.39) | -3.1 (z=-0.68) | -0.03 | unresolved |
| 20 | `deterrence-trusts-a-friend` | #489 · **on** · -0.03% (45.0%) | -6.2pp (z=-1.00) | -3.1pp (z=-0.44) | -0.20 (z=-0.96) | +0.002x (z=+0.32) | -3.2t (z=-1.06) | -0.4 (z=-0.08) | -0.04 | unresolved |
| 21 | `napoleon-studies-the-great-captains` | #208 · **on** · +0.20% (89.1%) | -3.1pp (z=-0.50) | -9.4pp (z=-1.35) | -0.20 (z=-0.96) | +0.003x (z=+0.38) | -3.5t (z=-1.17) | +2.8 (z=+0.63) | -0.13 | unresolved |
| 22 | `builder-before-the-army` | #675 · **on** · -0.18% (16.9%) | +0.0pp (z=+0.00) | +6.2pp (z=+0.89) | +0.14 (z=+0.66) | -0.007x (z=-0.87) | +3.7t (z=+1.23) | -0.1 (z=-0.03) | -0.16 | unresolved |
| 23 | `napoleon-marches-to-meet-it` | #114 · **on** · +0.31% (93.0%) | +3.1pp (z=+0.50) | -3.1pp (z=-0.44) | +0.27 (z=+1.26) | +0.000x (z=+0.04) | +0.9t (z=+0.29) | -6.1 (z=-1.35) | -0.29 | unresolved |
| 24 | `peacetime-classical-republic` | #359 · **on** · +0.06% (61.4%) | -6.2pp (z=-1.00) | +0.0pp (z=+0.00) | -0.05 (z=-0.22) | -0.008x (z=-1.10) | -4.5t (z=-1.50) | -4.6 (z=-1.03) | -0.47 | unresolved |
| 25 | `plaza-serves-the-scientist-3` | #18 · **on** · +0.96% (100.0%) | +6.2pp (z=+1.00) | -3.1pp (z=-0.44) | **+0.42** (z=+2.03) | -0.005x (z=-0.65) | +0.9t (z=+0.30) | -4.8 (z=-1.06) | -0.53 | **INVERSION (strong)** |
| 26 | `solvency-first-trade-slot` | #225 · **on** · +0.18% (80.7%) | -9.4pp (z=-1.52) | -6.2pp (z=-0.89) | +0.08 (z=+0.37) | +0.000x (z=+0.06) | -4.5t (z=-1.48) | +2.8 (z=+0.62) | -0.68 | unresolved |
| 27 | `expansion-scales-with-difficulty` | #787 · **on** · -0.35% (4.5%) | **-15.6pp** (z=-2.61) | -3.1pp (z=-0.44) | -0.05 (z=-0.22) | -0.002x (z=-0.31) | -2.7t (z=-0.89) | -1.9 (z=-0.43) | -0.79 | AGREE (strong) |
| 28 | `napoleon-sallies-from-the-lines` | #169 · **on** · +0.24% (76.9%) | -3.1pp (z=-0.50) | -12.5pp (z=-1.82) | +0.17 (z=+0.81) | -0.007x (z=-0.89) | -4.4t (z=-1.44) | -6.8 (z=-1.53) | -1.00 | **INVERSION (leaning)** |
| 29 | `napoleon-fortresses-spare-the-army` | #163 · **on** · +0.25% (83.1%) | -9.4pp (z=-1.52) | -9.4pp (z=-1.35) | +0.14 (z=+0.66) | -0.006x (z=-0.74) | -3.8t (z=-1.24) | -6.1 (z=-1.36) | -1.07 | **INVERSION (leaning)** |
| 30 | `first-granary-reserve` | #515 · **on** · -0.04% (42.0%) | -6.2pp (z=-1.00) | -9.4pp (z=-1.35) | +0.39 (z=+1.87) | -0.004x (z=-0.51) | -3.5t (z=-1.13) | -2.5 (z=-0.55) | -1.18 | AGREE (leaning) |
| 31 | `early-settler-floor` | #280 · **on** · +0.13% (69.0%) | **-12.5pp** (z=-2.05) | **-15.6pp** (z=-2.31) | +0.20 (z=+0.96) | +0.000x (z=+0.06) | **-6.4t** (z=-2.16) | +3.6 (z=+0.80) | -1.31 | **INVERSION (strong)** |

### Key Takeaways from the Stage B $H_{32}$ Sweep

1. **Top Prince-vs-Deity inversions & cull candidates (next batch for single-gene paired confirmation):**
   - **`early-settler-floor`** (#31/31, Prince #280 `+0.13%`, **INVERSION strong**): cut `Alive t80` by **`-12.5pp`** (`z=-2.05`, `P=1.7%`), `Alive t100` by **`-15.6pp`** (`51.6%` vs `67.2%`, `z=-2.31`, `P=1.0%`), and `Turn margin` by **`-6.4t`** (`z=-2.16`, `P=1.4%`). Forcing early Settlers ahead of defensive troops gets punished directly by Deity RHAI rushes.
   - **`expansion-scales-with-difficulty`** (#27/31, Prince #787 `-0.35%`, **AGREE strong**): cut `Alive t80` by **`-15.6pp`** (`65.6%` vs `81.2%`, `z=-2.61`, `P=0.5%`), agreeing with Prince that scaling Settler demand up on Deity backfires.
   - **`first-granary-reserve`** (#30/31, Prince #515 `-0.04%`, **AGREE leaning**): raised `Cities lost t100` by `+0.39` (`z=+1.87`, `P=3.1%`) and cut `Alive t100` `-9.4pp`.
   - **`napoleon-fortresses-spare-the-army`** (#29/31, Prince #163 `+0.25%`, **INVERSION leaning**): lowered `Alive t80` `-9.4pp` (`z=-1.52`), `Alive t100` `-9.4pp`, and `t100 Prod` `-6.1` (`z=-1.36`) by cutting `mil_per_city` at peace once walls go up.
   - **`napoleon-sallies-from-the-lines`** (#28/31, Prince #169 `+0.24%`, **INVERSION leaning**): lowered `Alive t100` `-12.5pp` (`z=-1.82`, `P=3.6%`), `t100 Prod` `-6.8` (`z=-1.53`), and `Turn margin` `-4.4t` (`z=-1.44`) by relaxing `local_superiority` and `mv_threat` to sally out against Deity combat bonuses.
   - **`plaza-serves-the-scientist-3`** (#25/31, Prince #18 `+0.96%`, **INVERSION strong**): raised `Cities lost t100` by **`+0.42`** (`z=+2.03`), highlighting early Government Plaza greed as a Deity risk worth paired follow-up.
2. **Strong Deity-validated economic anchors:**
   - **`trade-district-before-the-library`** (#1/31, `comp_z = +2.15`, **AGREE strong**): boosted `Alive t100` by **`+18.8pp`** (`68.8%` vs `50.0%`, `z=+2.83`), cut `Cities lost t100` by **`-0.52`** (`z=-2.53`), and lifted `Score ratio` `+0.016x` (`z=+2.23`) and `Turn margin` `+7.2t` (`z=+2.44`) — early Gold & Trade Routes fund emergency defense far better than a Library.
   - **`builders-work-through-raiders`** (#2/31, `comp_z = +1.34`, **AGREE leaning**): lifted `t100 Prod` by **`+14.8`** (`38.2` vs `23.5`, `z=+3.56`, `P=100.0%`) alongside `+9.4pp` survival at both t80 and t100.

---

## Dated Snapshot — 2026-12-24 UTC (Live-List Octant Bisection & Stage B Isolated Paired Confirmation)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-24 03:34–08:05 UTC
- **Binary:** commit `e9dd215bcc1c` (from `fe77aea89f`) · 830 screenable genes sha `cb1070cb01cf` · binary sha `109886d75723` · `DEPLOYMENT_GENOME` resolved active set `464` tags (`466` ledger defaults less 2 cleared siblings `government-ladder-2`, `settler-shelters-from-the-war-2`); pre-PR `live` (`DEPLOYMENT_GENOME ∪ deploy/live-force-on.txt`, `439` forced tags / `168` default-OFF) resolved active set `629` tags (`3` mutually-exclusive clobbers); shipped pruned `live` (`434` forced tags / `163` default-OFF) resolved active set `624` tags
- **Profiles & Seeds (two independent paired blocks per profile):**
  - `deity-no-diplo-religion`: **96 exact paired maps** (250 turns, Block 1 `94100000..94100047` + Block 2 `94400000..94400047`) — `DEPLOYMENT_GENOME` (`dep`) baseline: win `0.0%` (0/96), elims `5`, alive t100 `100.0%`, cities lost t100 `0.08`, score ratio `0.512x`, turn margin `-69.3t`, captures `0.03`, t100 prod `125.0`, K/D `5.91x`; pre-PR `live` baseline: win `1.0%` (1/96), elims `6`, alive t100 `100.0%`, cities lost t100 `0.09`, score ratio `0.463x`, turn margin `-66.2t`, captures `0.00`, t100 prod `104.5`, K/D `6.17x`
  - `rhai-5-live`: **128 exact paired maps** (120 turns, Block 1 `94200000..94200063` + Block 2 `94300000..94300063`) — `DEPLOYMENT_GENOME` (`dep`) baseline: alive t80 `76.6%`, alive t100 `59.4%`, cities lost t100 `1.90`, score ratio `0.126x`, turn margin `-17.8t`, t100 prod `38.8`, K/D `2.66x`, elims `81/128`; pre-PR `live` baseline: alive t80 `81.2%`, alive t100 `65.6%`, cities lost t100 `1.61`, score ratio `0.133x`, turn margin `-15.1t`, t100 prod `40.4`, K/D `2.80x`, elims `70/128`

### Part 1 — Re-Measured `live` vs `DEPLOYMENT_GENOME` Gap & Octant Bisection of the 168 Default-OFF Live Tags

After `#8875`, `#8892`, and `#8991` cut 69 rules from `deploy/live-force-on.txt` (`508 → 439`), the remaining 168 default-OFF forced tags split cleanly across the two Deity regimes:

- **Pooled `live − dep` baseline gap:** `live` **beat** `dep` on `rhai-5-live` (128 pairs: **`comp_z = +1.55`**, Alive t80 `+4.7pp z=+1.61`, Alive t100 `+6.2pp z=+1.58`, Cities lost t100 **`-0.29 z=-2.19`**), while still carrying a severe economy drag on `deity-no-diplo-religion` (96 pairs: **`comp_z = -1.56`**, **t100 Prod `-20.4 z=-5.35`**, **Score ratio `-0.048x z=-3.00`**, Captures `-0.03 z=-1.75`).
- **8-octant leave-group-out bisection (`G0..G7`, 21 tags each sorted worst-to-best by Prince `Diff`, 48 pairs `deity-no-diplo-religion` Block 1):** **`G0`** (the 21 worst Prince tags) accounted for **91%** of the Block 1 production gap (`drop_G0`: **`t100 Prod +24.2 z=+4.23`**, **`Score ratio +0.0545x z=+2.14`**, `comp_z = +2.01`), with `G6` second (`comp_z = +1.27`, driven by `G6a`: `t100 Prod +7.3 z=+2.20`) and `G1..G5, G7` each small (`t100 Prod +0.5..+4.8`, `comp_z = +0.50..+0.82`).
- **Subgroup & single-tag isolation inside `G0` and `G6a` (48 pairs `deity-no-diplo-religion` Block 1):**
  - Individual drops with strongest economy lift: `coastal-city-sites-2` (`+6.0` Prod `z=+2.01`, `+3.5t` tm, `comp_z=+1.68`), `science-campus-and-library-pass-the-claims` (`+8.2` Prod `z=+3.39`, `+4.2pp` win, `comp_z=+1.50`), `monument-first` (`+6.2pp` win `z=+1.77`, `+7.0t` tm, `+6.5` Prod, `comp_z=+1.18`), `gold-buys-the-opening-builder` (`+7.1t` tm `z=+1.90`, `+2.1pp` win, `+3.2` Prod, `comp_z=+0.91`), `first-ship-closes-the-dark-age` (`+0.0203x` Score, `comp_z=+0.79`).
  - **Super-additive interaction:** `monument-first` + `gold-buys-the-opening-builder` + `no-city-limit` together recovered `+13.6` Prod (`z=+2.36`) and `+0.0591x` Score (`z=+2.03`) in Block 1 (`+21.4` Prod / `+0.0687x` Score with `science-campus-and-library-pass-the-claims`), because `no-city-limit` spawns extra opening cities that immediately lock into `monument-first` while `gold-buys-the-opening-builder` drains early treasury.
  - `science-campus-and-library-pass-the-claims` was intentionally left untouched to coordinate with `#8587` (whose 130-map Science-lane RHAI test found removing it increases cities lost by `+0.53..+1.14`, `z=+3.4`). `coastal-city-sites-2` was kept because adding it to the 3-tag core hurt pooled `rhai-5-live` (`comp_z -0.18 → -0.43`) and reduced pooled `deity-no-diplo-religion` Score ratio (`+0.0446x → +0.0304x`).

| Candidate Bundle (oriented Pruned − Baseline) | Base | `deity-no-diplo-religion` (96 pairs, 250t) | `rhai-5-live` (128 pairs, 120t) | Decision |
|---|---|---|---|---|
| **Shipped 5-tag live cut:** drop `monument-first`, `no-city-limit`, `gold-buys-the-opening-builder`, `first-ship-closes-the-dark-age`, `falling-city-calls-the-takers` (`deploy/live-force-on.txt` 439 → 434; `falling-city-calls-the-takers` remains in `domination.txt`) | live (629) | **Comp z `+1.77`**: **t100 Prod `+11.1` [+4.2, +17.8] (z=+3.24, P=99.9%)**, **Score ratio `+0.049x` [+0.015, +0.085] (z=+2.74, P=100.0%)**, **Cities lost t100 `-0.06` (z=-1.92)**, **Captures `+0.09` (z=+1.90)**, Win `+1.0pp` (`1/96→2/96`), Elims `6→2`, Turn margin `+1.1t` | **Comp z `+0.34`**: Alive t80 `+0.0pp` (`81.2%`), Alive t100 `+3.1pp` (`65.6%→68.8%`, z=+0.68), Cities lost t100 `-0.05` (`1.61→1.55`, z=-0.34), Score ratio `+0.003x`, Turn margin `+1.5t` (z=+0.88), t100 Prod `+1.4`, Elims `70→66` | **KEPT** |
| Shipped 5-tag live cut vs bare `DEPLOYMENT_GENOME` | dep (464) | **Comp z `+0.42`**: Win `+2.1pp` (`0/96→2/96`, z=+1.42), **Turn margin `+4.2t` [+0.1, +8.8] (z=+1.83)**, Score ratio `+0.001x` (`0.512x` parity), Captures `+0.06`, Cities lost `-0.05`, t100 Prod `-9.3` (z=-2.64) | **Comp z `+1.93`**: **Alive t100 `+9.4pp` [+0.8, +18.0] (z=+2.15)**, **Cities lost t100 `-0.34` [-0.61, -0.09] (z=-2.60)**, **Turn margin `+4.2t` [+1.2, +7.3] (z=+2.56)**, Alive t80 `+4.7pp` (z=+1.61), t100 Prod `+3.0` | Pareto-beats both `live` and `dep` |
| 3-tag core alone (`-monument-first, -no-city-limit, -gold-buys-the-opening-builder`) | live (629) | **Comp z `+1.64`**: t100 Prod `+9.1` (z=+2.50), Score ratio `+0.045x` (z=+2.36), Win `+2.1pp`, Captures `+0.03`, Cities lost `-0.05` | Comp z `-0.18`: Alive t80 `+0.0pp`, Alive t100 `+0.0pp`, Cities lost `+0.05`, Turn margin `+0.8t` | Superseded by 5-tag cut |
| 4-tag core (`+ -science-campus-and-library-pass-the-claims`) | live (629) | **Comp z `+2.34`**: Score ratio `+0.068x` (z=+3.84), t100 Prod `+13.7` (z=+3.46), Win `+3.1pp` (z=+1.75), Turn margin `+4.6t` | Comp z `-0.23`: Alive t80 `+0.0pp`, Alive t100 `+0.8pp`, Cities lost `+0.08`, Turn margin `+1.0t` | Deferred (respects `#8587` RHAI Science-lane finding) |
| 5-tag core + `-coastal-city-sites-2` (`-core3, -coastal-city-sites-2, -first-ship-closes-the-dark-age`) | live (629) | Comp z `+1.73`: t100 Prod `+9.4` (z=+2.75), Score ratio `+0.030x` (z=+1.75), Win `+2.1pp` | Comp z `-0.43`: Alive t80 `-0.8pp`, Alive t100 `+0.0pp`, Cities lost `+0.09`, Score `-0.007x` | **REJECTED** (keep `coastal-city-sites-2`) |
| 4-tag without dropping `no-city-limit` (`-monument-first, -gold-buys-the-opening-builder, -coastal-city-sites-2, -first-ship-closes-the-dark-age`) | live (629) | Comp z `+0.69`: Win `+0.0pp`, Turn margin `-2.1t`, Score `+0.009x`, t100 Prod `+10.4` (z=+2.72) | Comp z `-0.29`: Cities lost `+0.29` (z=+1.78), Alive t100 `+3.9pp` | **REJECTED** (dropping `no-city-limit` is essential) |
| Shipped 5-tag cut + demote `early-settler-floor` (`6` tags off) | live (629) | Comp z `+0.56`: Score ratio `+0.042x` (z=+2.31), t100 Prod `+5.8`, Win `-1.0pp`, Turn margin `-3.3t` (**vs 5-tag cut head-to-head: Comp z `-1.64`, t100 Prod `-5.3 z=-2.65`, Turn margin `-4.5t z=-2.31`**) | Comp z `+0.16`: Alive t100 `+2.3pp`, Cities lost `+0.01`, Turn margin `+1.1t` (**vs 5-tag cut head-to-head: Comp z `-0.35`, t100 Prod `-4.2 z=-2.01`**) | **REJECTED** (keep `early-settler-floor` ON) |

### Part 2 — Isolated Single-Arm Paired Confirmation of All 6 Stage-B $H_{32}$ Default-ON Candidates

All deltas below are oriented **ON minus OFF** (`negative` = gene hurts when ON; `positive` = gene helps when ON). Every candidate was isolated with `--without <gene>` against **both** resolved `live` and bare `DEPLOYMENT_GENOME` (`dep`), since `no-city-limit` in `live-force-on.txt` short-circuits `early-settler-floor` (`early_settler_floor.rs:89–98`) and masks most of `expansion-scales-with-difficulty`.

| Stage-B Candidate (all default ON) | Base `live`: `rhai-5-live` (64p–128p) | Base `live`: `deity-no-diplo-religion` (48p) | Base `dep`: `rhai-5-live` (64p–128p) | Base `dep`: `deity-no-diplo-religion` (48p–96p) | Verdict |
|---|---|---|---|---|---|
| `early-settler-floor` (in `dep` & `live`) | `0/64` chg (masked by `no-city-limit`); **on pruned 5-tag `live` (128p, 71/128 chg): Comp z `+0.35`**, **t100 Prod `+4.2 (z=+2.01)`**, t100 `+0.8pp`, lost100 `-0.06` | `0/48` chg (masked by `no-city-limit`); **on pruned 5-tag `live` (96p, 63/96 chg): Comp z `+1.64`**, **t100 Prod `+5.3 (z=+2.65)`**, **Turn margin `+4.5t (z=+2.31)`**, Win `+2.1pp` | **128p (71/128 chg): Comp z `-2.33`**, **t80 `-5.5pp (z=-2.38)`**, **t100 `-6.2pp (z=-2.17)`**, **lost100 `+0.20 (z=+2.53)`**, **Score `-0.011x (z=-2.25)`**, **t100 Prod `-4.9 (z=-2.09)`** (negative in both blocks) | **96p (71/96 chg): Comp z `-0.15`**, **Turn margin `-3.4t (z=-2.57)`**, t100 Prod `-0.7`, Score `+0.005x` | **KEEP** (real killer on bare `dep`, but **helps** the pruned live defensive stack — do not demote in `genes.rs`) |
| `expansion-scales-with-difficulty` (in `dep` & `live`) | `1/64` chg: Comp z `+0.00` (`t80 +0.0pp`, `lost100 +0.02`) | `3/48` chg: Comp z `-0.21` (`tm -0.1t`, `p100 -0.2`) | `1/64` chg: Comp z `+0.00` (`t80 -1.6pp`, `lost100 +0.00`) | `6/48` chg: Comp z `-0.21` (`tm -0.3t`, `p100 +0.4`) | **KEEP** (virtually inert; $H_{32}$ hit was foldover variance) |
| `napoleon-sallies-from-the-lines` (in `dep` only) | **128p (78/128 chg): Comp z `+0.75`**, t80 `+2.3pp (z=+1.75)`, t100 `-0.8pp`, lost100 `-0.13`, t100 Prod `+3.7 (z=+1.71)` (positive in both blocks) | `47/48` chg: Comp z `-0.58` (`tm -1.5t`, `score -0.029x z=-1.47`, `p100 +1.4`) | `34/64` chg: Comp z `-0.14` (`t80 +3.1pp`, `t100 -1.6pp`, `lost100 -0.02`) | `43/48` chg: Comp z `+0.30` (`cap +0.04`, `lost100 -0.10`, `p100 +0.6`) | **KEEP** (helps `rhai-5-live` on `live` across both blocks) |
| `first-granary-reserve` (in `dep` & `live`) | **128p (13/128 chg): Comp z `+1.20`**, t100 `+2.3pp (z=+1.75)`, lost100 `-0.03`, Score `+0.003x` (positive in both blocks) | `2/48` chg: Comp z `-0.44` (`tm -0.3t`, `score -0.002x`) | `11/64` chg: Comp z `+0.41` (`lost100 -0.05`, `score +0.004x`, `p100 +1.7`) | `0/48` chg: Comp z `+0.00` | **KEEP** (helps `rhai-5-live` on both `live` and `dep`) |
| `napoleon-fortresses-spare-the-army` (in `dep` only) | 128p (`6/128` chg): Comp z `+0.46` (`t80/t100 +0.0pp`, `lost100 +0.00`, `p100 +0.2`) | `27/48` chg: Comp z `-0.58` (`tm +1.1t`, `score -0.009x`, `p100 -0.5`) | `1/64` chg: Comp z `+1.00` (`t80/t100 +0.0pp`, `lost100 +0.00`) | `22/48` chg: Comp z `-0.59` (`win -2.1pp`, `tm -1.9t`, `p100 -1.0`) | **KEEP** (inert on `rhai-5-live`; unresolved/slight noise on `nodip`) |
| `plaza-serves-the-scientist-3` (in `dep` & `live`) | **128p (48/128 chg): Comp z `+0.73`**, t80 `+1.6pp (z=+1.42)`, lost100 `-0.04`, Score `+0.007x (z=+1.53)`, t100 Prod `+1.6` | `34/48` chg: Comp z `+0.35` (`tm +2.0t z=+1.27`, `score +0.007x`, `lost100 -0.02`) | `17/64` chg: Comp z `+0.13` (`lost100 -0.05`, `t80/t100 +0.0pp`) | `34/48` chg: Comp z `+0.63` (`tm +0.5t`, `score +0.009x`, `p100 +2.9`) | **KEEP** (helps on both profiles and both baselines — sign opposite $H_{32}$) |

### Methodological Lessons from the 2026-12-24 Bisection & Stage B Confirmation

1. **Guard against shared-baseline butterfly regression to the mean by confirming on a second independent seed block.** On `rhai-5-live` Block 1 (`94200000..94200063`), `live` happened to draw an extreme `+2.5σ` lucky trajectory (`1.38` cities lost, `70.3%` alive t100 vs `1.84` and `60.9%` on Block 2 `94300000..94300063`). Because deterministic chaos partially decorrelates diverging trajectories (`r ≈ 0.5–0.85`), **all eight** disjoint octant drops (`G0..G7`) regressed by `+0.19..+0.55` cities lost against Block 1 `live` (e.g., `drop_G5` read `lost100 +0.30 z=+3.00` on Block 1 and `-0.05 z=-0.34` on Block 2). Always validate final bundles across at least two independent seed blocks (128 `rhai-5-live` pairs / 96 `deity-no-diplo-religion` pairs).
2. **Test default-ON demotions on the resolved live genome, not bare `DEPLOYMENT_GENOME` alone.** `early-settler-floor` was the only Stage-B $H_{32}$ hit that replicated cleanly on bare `DEPLOYMENT_GENOME` (`comp_z = -2.33` across 128 `rhai-5-live` pairs), yet on the pruned live genome (which carries the live wall/defense rules) it **flipped sign** and added `+5.3` t100 Prod (`z=+2.65`) and `+4.5t` Turn margin (`z=+2.31`) on `deity-no-diplo-religion` plus `+4.2` t100 Prod (`z=+2.01`) on `rhai-5-live`. Removing `no-city-limit` while keeping `early-settler-floor` restores a bounded 6-city opening floor protected by the live defense stack.

---

## Dated Snapshot — 2026-12-24 UTC (2-Block Independent Confirmation of `deployment_cross` Collisions & Top Negative Live Tags)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-24 16:36–19:03 UTC
- **Binary:** commit `f4909b77ffa3` (from `3f1ccdb389`) · 830 screenable genes sha `2df3170d98ed` · binary sha `c4d22809aa66` · pre-PR `live` (`DEPLOYMENT_GENOME ∪ deploy/live-force-on.txt`, `435` forced tags / `166` default-OFF) resolved active set `624` tags; shipped pruned `live` (`432` forced tags / `163` default-OFF) resolved active set `621` tags
- **Constraints honored:**
  - Zero operator-requested genes touched (`good-land-lifts-the-city-target` retained per `tools/genome_audit.py`).
  - Zero overlap with open PR `#8587` (`science-campus-and-library-pass-the-claims` untouched).
- **Stage 1 ($H_{16}$ orthogonal foldover pre-screen of 15 active candidates against resolved `live`):**
  - `deity-no-diplo-religion` (`48` paired maps, seeds `95100000..95100047`): strongest negative hit `capital-campus-before-the-plaza` (`comp_z=-1.61`, Win `-10.4pp z=-1.94`, Turn margin `-12.8t z=-1.87`, Score `-0.030x z=-1.82`), strongest positive inversion `campus-building-claims-the-queue` (`comp_z=+0.66`, Win `+10.4pp z=+1.94`, Turn margin `+14.3t z=+2.13`).
  - `rhai-5-live` (`64` paired maps, seeds `95400000..95400063`): strongest positive inversions `declaration-needs-a-capture` (`comp_z=+1.56`, Score `+0.030x z=+3.40`, t100 Prod `+13.4 z=+3.16`), `granary-claims-the-bound-queue` (`Alive t100 +10.9pp z=+1.99`).
- **Stage 2 (Exact 2-block independent baseline confirmation via `--confirm-blocks 2 --block-stride 100000`):**
  - `deity-no-diplo-religion`: **96 exact paired maps per arm** (`2 × 48`, Block 0 `95500000..95500047` + Block 1 `95600000..95600047`) — Pooled `live` baseline: win `2.1%` (2/96; B0 `0.0%`, B1 `4.2%`), alive t100 `100.0%`, cities lost t100 `0.10` (B0 `0.15`, B1 `0.06`), score ratio `0.494x`, turn margin `-67.9t`, captures `0.03`, t100 prod `120.5` (B0 `120.4`, B1 `120.6`).
  - `rhai-5-live`: **128 exact paired maps per arm** (`2 × 64`, Block 0 `95200000..95200063` + Block 1 `95300000..95300063`) — Pooled `live` baseline: win `0.0%` (0/128), alive t80 `81.2%` (B0 `75.0%`, B1 `87.5%`), alive t100 `53.9%` (B0 `56.2%`, B1 `51.6%`), cities lost t100 `2.68` (B0 `2.45`, B1 `2.91`), score ratio `0.122x` (B0 `0.127x`, B1 `0.116x`), turn margin `-17.3t`, t100 prod `37.2` (B0 `44.3`, B1 `30.1`), K/D `2.61x`.
  - **Field check (`rhai-5-live`, 128 baseline games):** wars by t100 `2.45` (live `1.97`), at war by t45 `0.40` (live `0.42`), friends to t90 `0.06` (live `0.05`), alive t100 `0.54` (live `0.67`), rivals met by t100 `4.27` (live `3.72`, flagged off — note for future `rhai-5-live` contact refit).
  - **Butterfly-bias detector live validation:** flagged **Block 0 skew on BOTH profiles** — on `deity-no-diplo-religion` Block 0, `4/5 (80%)` active arms shifted better-than-baseline (catching `capital-campus-before-the-plaza`'s flip from `B0 -0.90` to `B1 +0.12` and `commercial-hub-in-the-strategic-queue`'s flip from `B0 -0.16` to `B1 +0.50`); on `rhai-5-live` Block 0 (`t100 prod 44.3` vs B1 `30.1`), `5/6 (83%)` active arms shifted worse-than-baseline (catching `first-campus-before-the-settler`'s flip from `B0 +1.43` to `B1 -0.03`).

### Individual 2-Block Paired Verdicts (ON minus OFF unless noted)

| Candidate Tag (Class / Prince Diff) | `deity-no-diplo-religion` (2×48 = 96p) | `rhai-5-live` (2×64 = 128p) | Decision |
|---|---|---|---|
| `fog-yields-to-a-stranded-settler` (`[FORCED WORSE]` overrides default-ON `-2`, `-0.18%` vs `+0.29%`) | `36/96` chg: **Comp z `-0.47` (`B0 -0.15 / B1 -0.37`, consistent 2/2)**: Win `-1.0pp`, TM `-0.6t`, Score `-0.002x`, t100 Prod `-0.3 (z=-1.05)`, K/D `-0.31x` | `7/128` chg: Comp z `-0.02` (`B0 +0.01 / B1 -1.00`): Alive t80/t100 `+0.0pp`, Cities lost `+0.02 (z=+1.00)`, t100 Prod `-0.5 (z=-1.00)`, **K/D `-0.03x (z=-1.58, P=0.6%)`** | **PRUNED** (Pareto-positive drop; activates default-ON `-2` Loyalty guard) |
| `score-seat-takes-what-pays` (`[FORCED WORSE]` co-active with default-ON `-2`, `-0.10%` vs `+0.31%`) | Provably `0/96` chg (100% shadowed by default-ON `-2` in `score_takes_what_pays.rs:235`, read nowhere else) | Provably `0/128` chg (100% shadowed deadwood; verified in 3-tag bundle) | **PRUNED** (eliminates `[FORCED WORSE]` deadwood collision with zero risk) |
| `campaign-weighs-the-tourism-leader` (#1 worst forced-OFF `#828`, `-0.66%`, `P=0.1%`, `-17,-9,-11`) | `0/96` chg (`B0 +0.00 / B1 +0.00`, inert) | `0/128` chg (`B0 +0.00 / B1 +0.00`, inert) | **PRUNED** (0/224 Deity regression; removes `-0.66%` P=0.1% Conquest target drag) |
| `conversion-majority-alarm-2` (`[FORCED WORSE]` clobbers default-ON v1, `-0.38%` vs `+0.66%`) | Provably `0/96` chg (`enabled.religious == false` in `advanced.rs:13042`) | `3/128` chg (v1 − v2): Comp z `-0.37` (`B0 -0.02 / B1 -1.00`, consistent negative for v1): Cities lost `+0.01`, TM `-0.1t`, Prod `-0.1` | **KEPT** (replacing v2 with v1 leaned negative across both `rhai-5-live` blocks) |
| `duel-war-learns-the-castle-3` (`[FORCED WORSE]` co-active with v1, `+0.10%` vs `+0.15%`) | Live-duel-only (`observed_city_max_wall_hp` / `MIRRORED_SEAT`; verified `0/48` chg on `deity-duel-domination`) | Live-duel-only | **KEPT** (live-bridge duel wall rule backed by 21 live duels) |
| `commercial-hub-in-the-strategic-queue` (#3 worst forced-OFF `#824`, `-0.55%`, `P=0.3%`) | `21/96` chg: **Comp z `+0.48`** (`B0 -0.16 / B1 +0.50`): Win `+1.0pp`, TM `+0.9t`, Score `+0.006x (z=+1.06)`, K/D `+0.32x` | `27/128` chg: **Comp z `+0.53` (`B0 +0.27 / B1 +0.43`, consistent 2/2)**: Alive t100 `+0.8pp`, Cities lost `-0.04 (z=-1.29)`, TM `+0.2t (P=97.9%)`, Prod `+0.4` | **KEPT** (Prince-vs-Deity inversion: helps both Deity profiles) |
| `capital-campus-before-the-plaza` (G2 campus-queue, `-0.08%`) | `26/96` chg: Comp z `-0.21` (`B0 -0.90 / B1 +0.12`, **sign-flip**): Win `+0.0pp`, TM `-0.2t`, Score `-0.013x`, Prod `-0.5` | `33/128` chg: **Comp z `+0.83` (`B0 +1.17 / B1 +0.21`, confirmed-helps 2/2)**: Alive t80 `+0.8pp`, Cities lost `-0.10`, Score `+0.005x`, Prod `+2.4` | **KEPT** (confirmed helpful on `rhai-5-live`; B0 `nodip` dip flipped on B1) |
| `first-campus-before-the-settler` (G3 campus-queue, `-0.04%`) | `8/96` chg: **Comp z `-0.86` (`B0 -0.76 / B1 -0.22`, confirmed-hurts 2/2)**: Win `-2.1pp`, TM `-2.0t`, **Score `-0.005x (z=-1.81, P=1.8%)`** | `26/128` chg: **Comp z `+0.82`** (`B0 +1.43 / B1 -0.03`): **Alive t80 `+1.6pp` (positive in BOTH blocks)**, Alive t100 `+0.8pp`, Cities lost `-0.06`, TM `+0.6t` | **KEPT** (hurts `nodip` but lifts `rhai-5-live` t80 survival in both blocks) |
| `capture-holds-the-ring` (#4 worst forced-OFF `#818`, `-0.48%`, `P=0.9%`) | `0/96` chg (`B0 +0.00 / B1 +0.00`, inert) | `1/128` chg: Comp z `+0.00` (Cities lost `-0.02`, TM `+0.1t`, Prod `+0.5`) | **KEPT** (helped the 1 RHAI game it triggered; live capture-retake fix) |
| `policy-deck-hysteresis-2` (`deployment_cross`, `+0.05%` vs `-0.00%`) | Stage 1 $H_{16}$ flat (`v1-v2 comp_z=+0.07`) | `2/128` chg (`v1-v2`): Comp z `+0.97` (`B0 +0.97 / B1 +0.00`, partial-inert: Cities lost `-0.01`, TM `-0.1t`, Alive `+0.0pp`) | **KEPT** (only 2/128 changed at t120; late-game bankruptcy guard) |
| `merchant-confederation-earns-its-slot-2` (`deployment_cross`, `+0.13%` vs `-0.13%`) | `1/96` chg: Comp z `+1.00` (`B0 +1.00 / B1 +0.00`, `+0.000x`) | `2/128` chg: Comp z `-1.00` (`B0 +0.00 / B1 -1.00`, `-0.000x`) | **KEPT** (virtually inert `3/224` with opposing signs) |
| `tribute-buys-the-friendship-2` (`deployment_cross`, `+0.09%` vs `-0.18%`) | Live-bridge-only (`src/bin/civvis_orders.rs` only; zero sim callers) | Live-bridge-only | **KEPT** (backed by 83 live Deity games) |
| `score-seat-fills-its-district-slots` (#2 worst forced-OFF `#826`, `-0.61%`, `P=0.1%`) | Inert on `science,culture,domination,civvis` (`VictoryTarget::Score` / 2P duel only) | Stage 1 $H_{16}$ `+0.64` (requires Score/Duel 2-block screen before acting) | **KEPT** (follow-up on Score/Duel lane) |
| `campus-building-claims-the-queue`, `granary-claims-the-bound-queue`, `declaration-needs-a-capture`, `friendship-spares-the-converter` | Stage 1 $H_{16}$: `campus-building-claims-the-queue` `#1/15` (`Win +10.4pp z=+1.94`, `TM +14.3t z=+2.13`) | Stage 1 $H_{16}$: `declaration-needs-a-capture` `#1/15` (`comp_z=+1.56`), `granary-claims-the-bound-queue` (`Alive t100 +10.9pp z=+1.99`), `friendship-spares-the-converter` (`comp_z=+0.81`) | **KEPT** (positive Deity signals) |

### Shipped 3-Tag Prune Bundle Confirmation (`prune-3-tags` − Pre-PR `live`, 2 Independent Blocks)

| Bundle (`--without fog-yields-to-a-stranded-settler,score-seat-takes-what-pays,campaign-weighs-the-tourism-leader`) | `deity-no-diplo-religion` (2×48 = 96p) | `rhai-5-live` (2×64 = 128p) |
|---|---|---|
| **Shipped 3-tag live cut** (`deploy/live-force-on.txt` `435 → 432`; resolved `live` `624 → 621`; `[FORCED WORSE]` `4 → 2`) | **Comp z `+0.47` (`B0 +0.15 / B1 +0.37`, consistent 2/2, butterfly check clean; `36/96` chg):** Win `+1.0pp` (`2.1%→3.1%`, `z=+1.00`), Turn margin `+0.6t`, Score `+0.002x` (`+0.003x` B0, `+0.002x` B1), t100 Prod `+0.3` (`z=+1.05`; `+0.4` B0, `+0.2` B1), K/D `+0.31x` (`z=+1.15`), Alive t100 `100.0%` (`+0.0pp`) | **Comp z `+0.02` (`B0 -0.01 / B1 +1.00`; `7/128` chg):** Alive t80 `+0.0pp` (`81.2%`), Alive t100 `+0.0pp` (`53.9%`), Cities lost t100 `-0.02` (`2.68→2.66`, `z=-1.00`), t100 Prod `+0.5` (`37.2→37.7`, `z=+1.00`), **K/D `+0.03x [+0.00, +0.07]` (`z=+1.58`, `P=99.5%`)**, Turn margin `+0.0t` |

---

## Dated Snapshot — 2026-12-26 UTC (2-Block Screen of Remaining Live-List Drag, Silent `objective-board` Rules & `rhai-5-live` Contact Calibration)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-26 01:42–04:05 UTC
- **Binary:** commit `ac6b73602a89` (from `b5954293a6`) · 838 screenable genes sha `8f31da657aa8` · binary sha `528db309c9f1` · pre-PR `live` (`DEPLOYMENT_GENOME ∪ deploy/live-force-on.txt`, `434` forced tags / `164` default-OFF) resolved active set `627` tags; shipped pruned `live` (`427` forced tags / `160` default-OFF) resolved active set `623` tags
- **Constraints honored:**
  - Zero operator-requested genes touched (`OPERATOR_REQUESTS` in `tools/genome_audit.py` preserved per `#9295`).
  - Zero overlap with open PR `#8587` (`science-campus-and-library-pass-the-claims` untouched).
  - Zero live-bridge-only or host-freeze-guard genes touched (`captives-come-home-2`, `formations-heed-refusals`, `own-column-is-not-a-refusal`, `mobilization-hears-the-declaration`, `foreign-site-buys-the-open-border`, `alliance-remembers-the-refusal`, `domination-specializes-earlier` verified in source and retained).

### Part 1 — `rhai-5-live` Contact-Rate Calibration (`met_100`: `4.23–4.31` → `3.82` vs Live `3.72`)

- **Root cause:** `rhai-5-live` (120t) had not received the `#9791` / `#9826` rival economy and peace flags (`--rival-luxury-sales 60 --rival-live-yields --rival-peace-rate 65`) carried by `rhai-5-live-whole`. Without `--rival-live-yields`, rival chairs generated ~2× live Production and >1.5× live Science (`docs/CHEAT_SCALE.md`), matching live contact through turn 60 (`met30 = 1.08`, `met60 = 2.28` vs live `1.0 / 2.2`) but rushing Cartography/ocean crossing in turns 61–100 (`met100 = 4.23–4.31`, `z = +2.65..+3.40`, flagged **off**).
- **Fix:** Promoted `--rival-luxury-sales 60`, `--rival-live-yields`, and `--rival-peace-rate 65` into `RHAI_LIVE_ARGS` in `tools/deity_gene_screen.py` (leaving `rhai-5-live-whole` and `rhai-5-live-science` flag-for-flag identical).
- **Verification across 4 disjoint 64-game blocks (`256` games: seeds `96700000`, `96800000`, `97300000`, `97400000`):** **5/5 `field_check` marks pass** with zero drift warnings:

| `field_check` Mark | Live (36 games) | Pre-fix `rhai-5-live` (B0, n=64 / H16, n=128) | Refitted `rhai-5-live` (n=256 pooled) | Refitted z | Status |
|---|---:|---:|---:|---:|---|
| `wars_100` (wars opened on us by t100) | `1.970` | `2.312` / `2.453` | **`2.117`** | `+0.66` | PASS |
| `war_by_45` (at war by t45) | `0.420` | `0.375` / `0.422` | **`0.422`** | `+0.02` | PASS |
| `met_100` (rivals met by t100; t30/t60/t100) | `3.720` (`1.0/2.2/3.72`) | `4.234` / `4.312` (**off**, `z=+2.65..+3.40`) | **`3.816`** (`1.13/2.19/3.80` on 128p) | **`+0.57`** | **PASS (fixed)** |
| `friends_90` (turns at peace as friends to t90) | `0.052` | `0.105` / `0.053` | **`0.074`** | `+0.96` | PASS |
| `alive_100` (alive at t100) | `0.670` | `0.812` / `0.898` (**off**) | **`0.875`** (`0.859` fresh 128p) | `+2.48` | PASS |

### Part 2 — Dedicated 2-Block Screens of `score-seat-fills-its-district-slots` & Silent `objective-board` Audit

1. **`score-seat-fills-its-district-slots` (Prince `#751`, `-0.24%`, `P=22.7%`; formerly `-0.61%` `P=0.1%`):**
   - **2P Duel (`deity-duel-domination`, `2×48 = 96` pairs, seeds `96100000`/`96200000`, `80/96` chg):** Comp z `+0.50` (`B0 +2.00 / B1 -1.29`), `Score ratio +0.008x (z=+1.32, P=91.0%)`, `Turn margin +2.2t (P=81.1%)`, `Cities lost -0.02`, `t100 Prod +0.9`.
   - **6P Score target (`deity-no-diplo-religion --target-mix score`, `2×48 = 96` pairs, seeds `96300000`/`96400000`, `96/96` chg):** **Comp z `+0.63` (`B0 +0.94 / B1 +0.13`, consistent positive 2/2 blocks)**, **`Score ratio +0.028x [-0.002, +0.056] (z=+1.81, P=96.4%)`** (`+0.035x` B0 / `+0.020x` B1), **`Cities taken +0.04 (z=+1.42, P=93.2%)`**, `Turn margin +0.7t`.
   - **Verdict:** **KEPT** (decisive Prince-vs-Deity inversion across both Score and Duel targets).
2. **6 silent `objective-board`-gated genes (`tools/silent_genes.py`):**
   - Source audit confirmed every non-test read of all 6 flags in both simulator and `civvis_orders` lies strictly inside `if self.objective_board` (`tactics.rs:701` → `board_rebuild_force_groups` → `assess_board_if_stale` → `assess_board`, plus `duel_capital_guard_post`'s early `!self.objective_board` guard), while `objective-board` is OFF everywhere (`rank=806`, `-0.38%`, `P=2.4%`).
   - **PRUNED all 6 from `deploy/live-force-on.txt`:** 3 default-OFF deadwood tags (`duel-capital-keeps-the-guard`, `safe-capital-yields-the-falling-city`, `siege-force-keeps-its-members`) and 3 redundant default-ON deadwood pins (`camps-close-the-age-3`, `raiders-holding-a-settler-are-hunted`, `siege-rally-holds`). Zero silent genes remain added by `deploy/live-force-on.txt` or `deploy/lane-force-on/*.txt`.

### Part 3 — Stage 1 $H_{16}$ Pre-Screen & Stage 2 Isolated 2-Block Paired Verdicts (ON minus OFF)

- **Stage 1 ($H_{16}$ orthogonal foldover of 15 active negative default-OFF live tags):** `rhai-5-live` (`64` pairs, seeds `96500000..96500063`) and `deity-no-diplo-religion` (`48` pairs, seeds `96600000..96600047`). Strong positive Deity inversions kept immediately: `commercial-hub-and-traders` (`nodip Win +8.3pp z=+2.07`, `rhai +0.09`), `first-district-first` (`rhai Score +0.017x z=+2.38, Prod +8.0, K/D +1.00x`), `outgrown-hold-lets-the-first-campus-through` (`nodip Prod +9.2 z=+2.15, K/D +2.79x`), `war-economy` (`rhai Lost -0.20`), plus flat/split `science-threat-denial`, `chop-spares-the-worked-tile`, `war-in-hand-buys-the-gun-resource`, `religious-defence-scales`.
- **Stage 2 (Isolated 2-block confirmation on `deity-no-diplo-religion` `2×48 = 96` pairs, seeds `96900000`/`97000000`, and refitted `rhai-5-live` `2×64 = 128` pairs, seeds `96700000`/`96800000`):**

| Candidate Tag (Prince Rank / Diff / P) | `deity-no-diplo-religion` (2×48 = 96p) | `rhai-5-live` (2×64 = 128p) | Decision |
|---|---|---|---|
| `science-denial-trains-spies` (`#814`, `-0.42%`, `P=1.6%`) | `95/96` chg: **Comp z `-1.76` (`B0 -1.49 / B1 -0.96`, confirmed-hurts 2/2)**: **Win `-7.3pp [-14.6, -1.0]` (`z=-2.15`, `P=1.8%`)**, **TM `-8.5t` (`z=-1.95`)**, **t100 Prod `-0.8` (`z=-2.04`, `P=0.8%`)**, K/D `-0.64x` | `25/128` chg: **Comp z `-1.10` (`B0 -0.85 / B1 -0.93`, confirmed-hurts 2/2)**: Alive t80/t100 `+0.0pp`, Lost `+0.00`, Score `-0.001x (z=-1.10)`, Prod `-0.1` | **PRUNED** (4/4 blocks hurt; 0/96 duel impact; verified out-of-sample below) |
| `builder-before-the-army-2` (`#771`, `-0.28%`, `P=6.4%`, `[FORCED WORSE]` vs `+0.18%` v1) | `55/96` chg: **Comp z `-1.36` (`B0 -0.68 / B1 -1.43`, confirmed-hurts 2/2)**: Win `-4.2pp (z=-1.65)`, TM `-4.9t`, t100 Prod `-3.7 (z=-1.72)` | `31/128` chg: **Comp z `-0.92` (`B0 -0.11 / B1 -1.32`, confirmed-hurts 2/2)**: Score `-0.004x (z=-1.90)`, Lost `+0.03`, Alive `+0.0pp` | **KEPT** (failed fresh out-of-sample head-to-head below: `-0.8pp` RHAI Alive t100, `-1.7` nodip Prod, `-2.7t` Duel TM) |
| `saved-envoys-work-the-takeover` (`#831`, `-0.58%`, `P=3.1%`) | `96/96` chg: **Comp z `-0.89` (`B0 -0.54 / B1 -0.72`, confirmed-hurts 2/2)**: Win `-4.2pp (z=-1.65)`, TM `-5.7t (z=-1.58)` | `118/128` chg: **Comp z `+0.80` (`B0 +0.89 / B1 +0.26`, confirmed-helps 2/2)**: Alive t100 `+1.6pp` (both blocks), Cities lost `-0.10 (z=-1.45, P=93.2%)`, Prod `+1.2` | **KEPT** (helps `rhai-5-live` survival on 2/2 blocks) |
| `wounded-ship-sails-on` (`#750`, `-0.24%`, `P=10.7%`) | `29/96` chg: **Comp z `+0.96` (`B0 +0.59 / B1 +0.70`, confirmed-helps 2/2)**: Win `+2.1pp`, **TM `+3.6t (z=+1.81, P=99.6%)`**, **Score `+0.005x (z=+1.83, P=97.5%)`** | Stage 1 $H_{16}$ foldover noise | **KEPT** (confirmed Prince-vs-Deity inversion on 2/2 `nodip` blocks) |
| `band-plays-at-level-three` (`#815`, `-0.43%`, `P=1.3%`) | `52/96` chg: Comp z `-0.12` (`B0 +0.40 / B1 -0.96`, **sign-flip**) | Stage 1 $H_{16}$ `+0.07` (flat at t120) | **KEPT** (cross-block sign flip) |
| `capital-campaign-router` (`#789`, `-0.32%`, `P=7.2%`) | `2/96` chg: Comp z `-0.47` (`B0 +0.00 / B1 -0.47`, partial-inert) | `1/128` chg: Comp z `-1.00` (`B0 +0.00 / B1 -1.00`, partial-inert); **`deity-duel-domination` (`2×48`): `+1.00` (`1/96` chg)** | **KEPT** (virtually inert `4/320`, leaned positive on Duel) |
| `stranded-settler-leaves-the-corridor` (`#279`, `+0.14%`, `P=72.4%`) | `2/96` chg: Comp z `+0.53` (`B0 +1.00 / B1 -1.00`, sign-flip) | `1/128` chg: Comp z `+1.00` (`B0 +1.00 / B1 +0.00`, Alive t100 `+0.8pp`) | **KEPT** (helped RHAI & Prince positive) |

### Part 4 — Fresh Out-of-Sample 2-Block Bundle Head-to-Head (`Pruned − Pre-PR live`)

Tested on completely unseen seeds disjoint from Stage 1 and Stage 2 (`deity-no-diplo-religion` `97100000`/`97200000`, `rhai-5-live` `97300000`/`97400000`, `deity-duel-domination` `97500000`/`97600000`):

| Candidate Bundle | `deity-no-diplo-religion` (fresh 2×48 = 96p) | `rhai-5-live` (fresh 2×64 = 128p; **5/5 `field_check` pass**) | `deity-duel-domination` (fresh 2×48 = 96p) | Decision |
|---|---|---|---|---|
| **Shipped 7-tag cut (`prune-spies-and-silent`):** drop `science-denial-trains-spies` + 6 silent `objective-board` tags (`deploy/live-force-on.txt` `434 → 427`; resolved `live` `627 → 623`) | **Comp z `+0.85` (`B0 +1.01 / B1 +0.29`, `confirmed-helps 2/2`, `94/96` chg):** Win `+1.0pp` (`6.2%→7.3%`), Turn margin `+1.6t`, Score `+0.002x`, **t100 Prod `+0.3 [+0.0, +0.7]` (`z=+1.77`, `P=99.7%`)**, Cities lost `+0.00`, K/D `+0.19x` (**4/4 blocks positive pooled w/ Stage 2: Win `+4.2pp`, TM `+5.1t`, Prod `+0.6`**) | **Comp z `+0.21` (`B0 -0.09 / B1 +0.28`, `21/128` chg):** **EXACT ZERO survival loss** (Alive t80 `93.0% +0.0pp`, Alive t100 `85.9% +0.0pp`, Cities lost `1.09 +0.00`), Score `+0.000x (z=+0.21)`, K/D `+0.04x` | **Provably `0/96` exact no-op** (Science off; `objective-board` off) | **SHIPPED** |
| Rejected 8-tag cut (`+ -builder-before-the-army-2`) | Comp z `+0.44` (`B0 +0.06 / B1 +0.63`, `94/96` chg): Win `+1.0pp`, TM `+1.9t`, Score `+0.013x`, **t100 Prod `-1.7 (z=-0.84)`**, Cities lost `+0.02` | Comp z `+0.00` (`B0 -0.28 / B1 +0.73`, `50/128` chg): **Alive t100 `-0.8pp` (seed `97300054`)**, Cities lost `-0.05 (z=-1.51)`, Score `-0.001x`, t100 Prod `+1.0` | `50/96` chg: Comp z `-0.18` (`B0 -0.12 / B1 +0.08`), **TM `-2.7t (z=-1.08)`**, **t100 Prod `-1.7 (z=-1.19)`**, Score `-0.004x`, Cities lost `+0.02` | **REJECTED** (keep `builder-before-the-army-2`) |

## What each live rule is worth at Deity (2026-12-26)

A dated study; do not update it by hand. `python3 tools/codemap.py --gene TAG` prints a
rule's row, and [the table](gene_screens/studies/2026-12-26-deity-live-list.json) has them all.

**The games.** 6,560 whole games on `rhai-5-live-whole` at `9b24a6a815`, our seat on the
Diplomatic path. A live seat there plays 626 rules; in each game each stayed on with
probability 0.8. One regression reads all of them at once, on the win and on the mean of
four standardised results (win, turn margin, score ratio, Production at turn 100).

**What it says**

- **The list as a whole helps.** With a random fifth of it missing the seat won 36.3%.
  With all of it, it won 43.7% and 41.1% of two other sets of 820 maps.
- **One rule stands out:** `unchosen-war-takes-the-first-peace`, +5.9 ± 1.5 points of win
  rate (z 5.0). Self-play shows no effect of it (+0.05, z 0.7).
- **No other rule can be told from chance.** The squares of the 626 z values add up to 695,
  where chance gives 626 ± 35, and the rules' values in one half of the games barely agree
  with those in the other half (correlation about 0.02). A typical rule is worth about half
  a point or less.
- **Taking out the rules that read worst did not help.** The 39 with z of -1.5 or less and
  fewer wins (rules the operator asked for left aside), picked by a rule written down before
  the games, were played against the whole list on 820 new maps: +1.2 ± 1.8 points of win
  rate, and 3.8 less Production at turn 100 (z -3.2). The bar was +3 points and z 2, so all 39
  stay.
- **Self-play says something about its best rules only.** For the tenth of the rules that
  did best in the newest 200,000 self-play games, a rule is worth +0.67 ± 0.20 points at
  Deity on average. For the other nine tenths, self-play's number says nothing we can see
  about Deity.

**How to use it.** Read a single row as "no effect shown" below z 4: 599 rules were read
together, so chance alone puts one past 3 in most such studies. A paired test
that could see a rule worth half a point needs about 80,000 maps, two games each, so do not
start one on a few hundred. Look for changes that could be worth 3 points or more: 1,600
maps can see those. The 27 live rules that no simulated
game reads (`tools/live_only_genes.json`) are left out of the table.

## Do any of the unused rules help Diplomacy at Deity? (2026-12-27)

**Keep the current list.** Adding the nine rules selected in the
[screen of 177 unused rules](gene_screens/studies/2026-12-27-deity-off-list.json)
changed whether the Diplomatic seat won on just nine of 1,640 fresh maps.
It gained seven wins and lost two, a net gain of **0.30 percentage points**
(paired standard error 0.18, z = 1.67). The test required at least 2 points
and z ≥ 2.5.

| Fresh maps | Current list | With nine more rules | Current list alone won | New list alone won |
| --- | ---: | ---: | ---: | ---: |
| First 820 | 458 | 461 | 1 | 4 |
| Next 820 | 482 | 484 | 1 | 3 |
| All 1,640 | 940 | 945 | 2 | 7 |

**Selection.** At `e819decbdf`, the Diplomatic seat won 3,627 of 6,560
simulated games against five rivals on `rhai-5-live-whole`. It kept all 639
rules in its live list. Each game drew additional rules with `--p-on 0.3`
and allowed at most one version per family. The table records the seeds
and the order of the draw.

We fitted all 177 indicators together with an intercept. The composite
averaged four standardized measures, each with equal weight.

- A win counted as one and a loss as zero.
- Turn margin counted turns left out of 250, positive for a win and negative
  for a loss. For an eliminated seat we used the first recorded turn it was out.
- Relative score divided the seat's score by the best rival score, with a
  minimum denominator of one.
- Production used `log(1 + Production)` at turn 100 and zero if the seat
  had no surviving observation then.

A positive win coefficient and a composite z score of at least 1.5 put a
rule in the group for the paired test. No single rule reached the separate
test threshold of z ≥ 4. The strongest signal, `tower-assault`, had z = 3.08.
The paired result measures all nine together. It cannot tell us what any
one of them would do on its own.

## Do any of the unused rules help Science at Deity? (2026-12-29)

**Keep the current list.** Forty unused rules that touch Science, growth or
Production were drawn at random over the live Science seat's list, on 1,200
`deity-no-diplo` games (`f76ab7795f`, seeds from 994000000, `--p-on 0.5`). The
seat won 94. The four best were then played on fresh maps, two blocks of 150 a
table, each against the current list:

| Added | Table | Wins before and after, of 300 | Status |
|---|---|---:|---|
| all four | `deity-no-diplo` | 22 to 29 | `confirmed-helps` |
| all four | `rhai-5-live-science` | 145 to 139 | sign-flip |
| `science-seat-appoints-pingala-first` | `rhai-5-live-science` | 139 to 152 | `confirmed-helps` |
| `science-seat-appoints-pingala-first` | `deity-no-diplo` | 25 to 19 | sign-flip |

The four are `science-seat-appoints-pingala-first`, `builder-supply-floor`,
`science-feudalism-for-builders` and `campus-adjacency-threshold`. Both
additions help on one table and not on the other, so neither goes on. The best of
forty rules that do nothing reads about z = 2.2; the best here read 2.4.

**One rule should stay off whatever else changes:**
`science-campus-and-library-pass-the-claims` cost 4.9 points of wins (z -3.2)
and 30 Production at turn 100 (z -7.9).

Giving a Science city's district slot to its Campus before the Diplomatic
Quarter was tried as well. It gained 13 of 150 `rhai-5-live-science` maps and
lost 13, and was not merged.

**Which victory the seat plays for matters far more than any of these.** On
`deity-no-diplo` the seat without a bonus won 40 of 96 games on Religion and 2 on
Science. With Emperor's bonuses it read the other way round, 26 and 90 (#12811), but
only because the simulated rivals went to war with a founder that had more bonuses than
they did. Without that the two are level, 149 and 144 of 150.

## What the Religion plan is worth at Deity (2026-12-31)

A dated study; do not update it by hand. `python3 tools/codemap.py --gene TAG` prints a
rule's row, and [the table](gene_screens/studies/2026-12-31-deity-religion-list.json) has them
all, with the hand-set numbers.

**The games.** 8,000 whole games on `deity-no-diplo` at `3117e383da`, our seat dealt Religion:
the seat of the 100-game benchmark. It plays 640 rules, 608 of them in simulated games; in each
game each of those stayed on with probability 0.9. In the same games each of 21 numbers the plan sets by
hand (how many Missionaries, when an Apostle retreats, what a Holy Site is worth) kept its
value in half of the games and took one of two others in the rest. One regression reads
all of them, on the win and on the mean of four standardised results (win, turn margin, majors
that follow us and Faith a turn, both at turn 100). What would count was written down before the games.

**What it says**

- **About ten rules carry the plan.** `religion-seat-spends-the-bank` is worth 17.4 ± 1.7 points of
  win rate, `religion-seat-builds-holy-sites` 14.0, `engine-faith-price` 9.8,
  `domination-specializes-earlier` 7.4, `religion-seat-takes-the-faith-beliefs` 6.3 and
  `religion-seat-founds-first` 6.0. Without the ten strongest, the squares of the other 598 z values add up
  to 576, where chance gives 598.
- **No rule should come off.** The twelve that read worst cost 3.6 points each on average in
  these games. In 3,000 new ones, with only those twelve drawn, they cost 0.2.
- **The numbers are right where they are.** None of the 41 other values reached z 2 with more
  wins. Nor does the best value depend on the state at turn 60, beyond what chance gives.
- **Early Faith goes with winning.** The third of the games with the most Faith a turn at
  turn 60 won 45%, the third with the least 8%. Read together at turn 60, one standard deviation of Faith
  is worth 10.9 points of wins and one of Production 7.8, or about 0.45 points for one a turn
  of either. More cities or more Science, at the same Faith and Production, are worth nothing.

**A Holy Site first in every new city was tried on that reading and is not in.** A city founded by turn 50
finishes its Holy Site a median 27 turns later, because the claim waits for a second
citizen and an idle queue. Without that wait the seat made more Faith (z 6 at turn 60 in each block) and
about 3 less Production at turn 100. On the maps it was chosen on it won 129 of 300 against 110; on 600
new ones, 239 against 225 (z 1.3). The bar was +3 points and z 2.

**The pantheon does not decide games either.** Desert Folklore, Dance of the Aurora and Sacred
Path pay a Holy Site for the ground beside it, Work Ethic pays that Faith again as Production, and
the seat prices all three at nothing. In 4,000 more games two thirds of the seats drew their
pantheon, the better the ground paid it the likelier. Which one a seat held did not move its wins (χ² 21.6
on 17). The best-paid of the three read between 0.1 more and 0.8 fewer points than the seat's own choice on
ground that pays up to 4 Faith, and less where it pays more. The choice stays.

### The numbers of its opening (2026-12-31)

A dated study; do not update it by hand. Until turn 120 the Religion seat fills its queues with
`production-first` ([its page](PRODUCTION_FIRST.md)), a rule written for a seat that turns to
Science. It prices Faith at a fifth of a Production, never prices a Holy Site and leans every citizen on
Production, so its numbers looked wrong for this seat. **None of the other values tried was worth a change.**

4,000 whole games on `deity-no-diplo` at `3117e383da`, our seat dealt Religion, 1,435 won. In each
game each of 16 numbers kept its value with probability a half and took one of two others in the rest.
With every number at its own value the program replayed the shipped games exactly. One regression reads
all of them. The last column joins the win with the chance of winning read from the
state at turns 80 and 100. To be tried further a value needed more wins and z 2.5 there; that was
written down before the games.

| Number | Shipped | Tried | Wins, points | z, joined |
| --- | --- | --- | --- | --- |
| Faith, in Production † | 0.2 | 0.6 / 1.0 | +0.5 / +1.0 | +0.7 / +0.8 |
| Science to turn 50 † | 0.3 | 0.1 / 0.8 | -0.9 / +0.4 | -0.4 / +0.2 |
| Science from turn 50 | 0.6 | 0.2 / 1.2 | -0.1 / +1.3 | -1.4 / +0.3 |
| Culture to turn 50 | 0.3 | 0.1 † / 0.8 | 0.0 / +0.3 | +0.1 / -0.8 |
| Culture from turn 50 | 0.6 | 0.2 / 1.2 | -1.3 / -2.0 | -1.0 / -1.5 |
| Food | 0.5 | 0.2 † / 0.9 | -1.0 / +0.1 | +0.2 / +1.0 |
| Gold | 0.3 | 0.1 / 0.6 | -3.6 / -3.1 | -1.4 / -1.9 |
| A trade route | 4 | 2 / 7 | -1.9 / -0.3 | -1.6 / -0.3 |
| Holy Site priced like the other districts | no | yes | +0.1 | +0.4 |
| Campus left out | no | yes | +0.7 | +0.3 |
| Citizens' lean on Production | 0.4 | 0 / 1 | +4.5 / +1.5 | **+1.9** / 0.0 |
| Citizens' lean on Faith | 0 | 0.4 / 1 | +1.1 / -2.5 | +1.2 / -2.2 |
| Citizens' lean on Food | 0 | -0.3 / 0.5 | +0.7 / +0.7 | +0.2 / -0.1 |
| Longest payback a queue takes, turns | 80 | 40 / 160 | -4.0 / -2.2 | **-3.0** / -0.9 |
| Longest payback a Builder takes, turns | 40 | 20 / 80 | -1.0 / +1.0 | +0.5 / +0.3 |
| Turn the opening ends | 120 | 50 / 80 | -1.1 / -4.9 | -1.1 / -2.0 |

† Hardly acts. On 48 maps with all else as shipped, the other values of Science to turn 50 and the lower
one of Culture changed no game to turn 100; those of Faith and the lower one of Food changed three. These rows
say that the number does not matter to this seat, not that its value is right. Almost nothing the
rule prices pays Faith.

- **The best of 30 values reads z 1.9**, about what the best of 30 reads by luck, and luck it was. No
  lean on Production, +4.5 points here, was played once more on 1,800 maps nobody had used: 675 wins
  against 699 with the lean (165 maps gained, 189 lost, z -1.3).
- **Do not shorten the queue's payback.** 40 turns for 80 is the clearest reading of all, and it is worse.
- **What it could have missed.** One value's wins carry a standard error of about 1.8 points, so a
  gain under about 4 points may be there and not show.

### Do any of the unused rules help it? (2026-12-31)

A dated study; do not update it by hand. **Keep the current list.** Of the 187 unused rules that could
be tried, none earned a place. [The table](gene_screens/studies/2026-12-31-deity-religion-off-list.json) has
them all, with the seeds.

The games are `deity-no-diplo` at `da986eb880` with #13435, our seat dealt Religion with its whole list. A
rule was left out if the list already plays another version of it, or if no simulated game reads it. Each
stage used new maps, and its bar was written down before its games.

1. **All 187 at once.** 8,000 games, each rule on in 15% of them, 2,863 won. The squares of the z values add
   up to 215, where chance gives 187 ± 19, and the two halves of the games agree at only 0.08. So the order
   is mostly luck. The eight best (z 1.6 to 3.2) went on.
2. **Those eight.** 3,000 games, each rule on in half. One reached z 2:
   `fog-yields-to-a-stranded-settler-2`, +3.9 ± 1.8 points.
3. **Against the current list, map by map.** 1,800 maps in two blocks. The bar was z 2.5 with neither block
   negative. A second arm added the next two of stage 2, `barbarian-bargain` and `denial-keeps-its-rival`.

| Added | Wins before and after, of 1,800 | Maps gained and lost | Points | z |
| --- | ---: | ---: | ---: | ---: |
| `fog-yields-to-a-stranded-settler-2` | 637 to 633 | 3, 7 | -0.2 ± 0.2 | -1.3 |
| it, `barbarian-bargain` and `denial-keeps-its-rival` | 637 to 662 | 115, 90 | +1.4 ± 0.8 | +1.7 |

- **Check first that a rule acts.** Each of the three was also added alone on the same 48 maps.
  `barbarian-bargain` changed 24 games, `fog-yields-to-a-stranded-settler-2` two and `denial-keeps-its-rival`
  none. Yet `denial-keeps-its-rival` had read +3.8 (z 2.6) and +2.9 (z 1.7) in the first two stages. The best
  rule of stage 1, `deity-culture-lane-takes-science` (+4.8, z 3.2), returns at once on a Religion seat. It
  read -2.1 in stage 2.
- **`barbarian-bargain` is the one to look at again**, if any. The second arm is nearly that rule alone. If it
  is worth 1.4 points, about 6,000 new maps would show it.

### When its faith dies at home (2026-12-31)

A dated study; do not update it by hand. **A seat whose faith fails early hardly ever wins, and two
guards against it did not help.** In the 8,000 games above, by how many cities anywhere follow our faith at turn 80:

| Cities on our faith at turn 80 | Games | Won |
| --- | ---: | ---: |
| none | 628 (8%) | 4% |
| 1 to 5 | 877 (11%) | 4% |
| 6 or more | 6,495 (81%) | 43% |

In 200 more games at `3117e383da`, with every preacher logged to turn 90, six seats never founded and none
of them won. The Holy City turned to a rival's faith in 22; two of those won, against 71 of the other 172.
This goes with losing; it does not show that saving the city would win those games.

- **Own cities before foreign ones.** Preachers worked at home first until two, three or all of the seat's
  cities followed its faith. On 300 maps that won 112, 110 and 110 against 111, and as many seats as before
  (20, 20 and 19 against 20) had no city left on their faith at turn 100. `founder-converts-its-own-cities` acting on
  one lost city instead of two won 105. Dropped.
- **Count the charges at the gate.** The Holy City's guard acts when a rival holds half of our pressure there,
  which in 17 of the 22 was at most one turn before the fall. Counting the charges of rival preachers within
  five tiles instead gives two turns or more in 20 of 21. On the same 200 maps the city still fell 21 times,
  and wins went from 73 to 75. The bar was a third fewer falls. Dropped.
- **Why the warning is not enough.** The rival has 3 to 22 charges in reach, and the seat's Faith buys about one
  Missionary in five turns. The city falls for want of charges. More Faith early, from a Holy Site first in every
  city, was tried above and did not pass either.

## What stops a Religion seat at Deity, and its leader (2027-01-01)

A dated study; do not update it by hand. Whole games on `deity-no-diplo`, the CIVVIS seat dealt Religion with its own
rule list, compared map by map. Every bar was written down before the games. **No single help for the
preachers tried here is worth a rule, even free of charge. Playing as Russia is worth about 12 wins of 100.**

**What one obstacle costs.** The seat got one thing at a time for nothing, in the size the table says, on the
same 300 maps, where the shipped play won 110 (experiment #13657, never merged, `6aee9e742a` and `7cea3e1822`;
`ec8e13ae06` for the later ships on its branch). A rule would be written from +15 of 100.

| Given for nothing | Wins of 100 | z |
| --- | ---: | ---: |
| 20 more Religious Strength in religious fights, a Debater's | +13.3 | 5.3 |
| Inquisitors take none of its pressure | +12.7 | 5.5 |
| Half as much pressure again from each spread | +12.7 | 5.3 |
| 20 Faith a turn from turn 50 | +11.3 | 4.1 |
| 2 more Movement for preachers | +8.0 | 2.9 |
| A rival's ship that has arrived wins 20 turns later (40: +12.3) | +7.3 | 4.7 |
| Golden Age of the Evangelists: Classical | +7.0 | 2.5 |
| The same, Medieval and Renaissance (each alone: +2.7, +1.3) | +3.7 | 1.4 |
| Soldiers never condemn its preachers | +3.3 | 1.3 |
| No preacher converts its own cities | +2.0 | 1.6 |

Half the maps (150 to 299, which finished first) read higher on most helps (+14.7 against +13.3 on the first row), though slightly lower on the late-ship rows.

**Two rules were tried and dropped.**

- **Apostle promotions.** An empire is offered the promotions it has not used first, and the seat never
  takes Martyr or Heathen Conversion, so those two fill two of the three places for good. Four orders that
  put the converting promotions first, two of them using up the idle pair, won 105 to 112 of 300 against 110.
- **The rival that cleanses goes last.** In 20 lost games the seat turned 67 foreign cities a game and lost 24
  again, 41% of them to Inquisitors, 87% of those at one rival. Putting that rival at the end of the list
  moved neither the spreads nor the cleansings on 12 maps.

**Losing seats are behind in everything.** In 127 of 183 losses to a Science win the seat gained no rival
between turns 125 and 150. At turn 125 those seats had 6.8 cities and 133 Faith a turn, winners 8.7 and 239.

**The leader.** Nine civilizations were screened on 100 new maps against the civilization drawn, which won 37:
Russia 60, Spain 54, Rome 50, Byzantium 49, India 49, Japan 48, Ethiopia 44, Canada 42, Australia 34. Only Russia passed the
bar (+15, z 2.5). It then played 300 more new maps:

| On the same maps | Russia | The other | Wins of 100 | z |
| --- | ---: | ---: | ---: | ---: |
| The civilization drawn | 158 of 300 | 123 | +11.7 | 3.0 |
| Six civilizations picked by lot, 48 maps each | 151 of 288 | 100 | +17.7 | 4.3 |

`--seat-civ` deals other rivals than the normal draw, hence the second row; that alone is worth nothing (the
six won 100 where the drawn ones won 115). Russia has more Faith and districts by turn 40, and a quarter more
Production by turn 100 (+24%, 145 against 117; +30% against the six-civilization lot, 145 against 111): its Holy Site is cheap and its cities start with more land. All its wins were
Religious. This is simulated play; which leader a real game uses is a setting, and this changes none.

## What each stage of the race to space is worth (2027-01-01)

A dated study; do not update it by hand. Whole games on the live Science rule list with Diplomacy off, compared map
by map, 8,780 in all (experiment #13660, never merged, `99ca1376bb`; the first batch ran on an earlier commit of its
branch). Every bar was written down before the games. **No single stage of the race is worth a rule at Deity, even free
of charge, and the kind of rival decides whether Science wins at all.**

**Real games first.** Recorded six-player games with the goal Science, Emperor to Deity, 2026-12-14 to 2027-01-01,
split by `rival_mods` in each `summary.json`:

| Rivals | Games | Won by launch | Lost to a rival's launch |
| --- | ---: | ---: | ---: |
| Civ VI's own AI | 19 | 8 | 6 |
| RHAI v5 | 30 | 0 | 6 |

Against RHAI v5 the first war came by turn 100 in 24 of the 30. Split by rival before comparing levels or dates.

**At Deity against chairs fitted to Civ VI's own AI** (the board of the Religion study above, 200 maps, 14 wins as
shipped). A rule would be written from +15 of 100.

| Given for nothing | Wins of 100 | z | Last ship leaves |
| --- | ---: | ---: | ---: |
| 3 more Amenities in every city from turn 40 | +10.0 | 3.9 | 7.9 turns sooner |
| Half as much Science again after Rocketry | +3.5 | 2.1 | 2.9 |
| 1 more Amenity | +2.5 | 1.3 | 0.1 |
| 3 more Housing from turn 30 | +2.0 | 1.0 | 0.8 later |
| Half as much Science again from turn 40 to Rocketry | +1.5 | 0.7 | 0.5 |
| Spaceports and space projects built half as fast again | +1.0 | 0.7 | 3.1 |
| The Spaceport city saves its Production for it (a rule) | -1.0 | -0.6 | 0.7 |

- **The races are close.** Of 1,000 games on the same board (the leader test below) 844 were lost to a launch: in 143 the
  seat's last ship was flying, in 217 more the Mars project was done. A turn saved is worth about 2 of 100 (an estimate from
  those games, not a test).
- **No stage holds the race alone.** More Science before Rocketry brings Rocketry 12.6 turns sooner and the last ship
  half a turn. Technology and building take turns as the bottleneck after it.
- **Slowing the first rival buys little:** the second sends its last ship a median 4 turns later.
- **Leaders** (100 maps each, 7 wins for the one drawn): Korea 16, Maya 13, Greece and Japan 12, Russia 10, Canada 6,
  Arabia, Babylon and Scotland 5. None reached +15.
- ⚠ The seat makes 78 Science at turn 100 on this board; 14 real games made a median of 51. It failed its own check for
  that, so read the order of the rows, not their size. The rivals' launch fits better (turn 187, real 195).

**Against RHAI v5 (`rhai-5-live`) the economy is not enough.** 240 maps each. Deity: 1 win as shipped, 4 with 3 more
Amenities, 15 with those, 3 Housing and half as much Science again all game. Immortal: 2, and 7, 8 and 12 with 1, 2 and
3 more Amenities.

A first batch had given the CIVVIS seat Emperor's bonuses, which makes it far stronger than the real one (240 maps, 54 of 100
as shipped). There 3 more Amenities won +19.6, Science after Rocketry +13.3, Housing +10.0, Science before it +7.5, and
the three Spaceport helps +0.4 to +3.3.

**At Prince Science already wins 167 of 200.** An Amenity lands the ship about five turns sooner (1, 2 and 3 of them: 4.5,
9.4 and 15.8 turns; +4.5, +2.0 and +9.5 wins of 100, only the last clear of chance). The Colosseum free on turn 60:
7.2 turns. Built early by the seat itself: 0.7 turns and -2.0 wins, closed.

**What did pay was in the real game: offers nobody heard.** Civ VI shows one leader at a time. CIVVIS asked several
rivals at once, and the later talks often opened after the turn had ended: 457 of 913 trade asks and 19 of 178 peace and
alliance asks were heard, against 2,332 of 2,335 asked after the last talk had closed (#13698). A friendship or delegation
screen in the same orders cost the first talk too, on 264 of 524 such turns against 17 of 3,709 others (#13719). The first
real game with both changes left 1 of 113 asks unheard.
