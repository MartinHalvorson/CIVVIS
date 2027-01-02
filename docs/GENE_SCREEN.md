# Gene screen: pricing every gene from one batch of random-genome games

> **Plain-English overview:** Every strategy behavior inside CIVVIS AI (such as
> settling priorities, district timing, or military tactics) is controlled by a
> toggleable "gene" (deterministic rules, not an LLM). Instead of guessing
> whether a rule helps, CIVVIS runs large randomized simulator tournaments where
> each AI turns rules on or off and measures which rules actually raise win rate
> — powering the
> [Civ AI Interpretability](https://civvis.ai/charts/civ-ai-interpretability/)
> and [Tournaments](https://civvis.ai/charts/tournaments/) charts. To play
> against the winning zero-cheat strategies inside normal Civilization VI (no
> modded units or balance changes, 100% offline), subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/steam-mod-civvis-ai-fix/)).

## The genome doctrine (operator, 2026-08-20, restated 2026-08-23)

The controller is treated as a **genome**: every behaviour flag is a gene, a
player is the set of genes it has on, and genes are tested **regularly**, not
once at birth. The vocabulary, formalized 2026-08-23: the **gene pool** is
the collection of all genes, whether on or off — the registry,
`src/ai/advanced/genes.rs`, is the pool written down. A **genome** is one
player's set of on genes, a subset of the pool; the deployment genome is the
set the ledger ships on, and every screen seat draws its own. The instrument is this screen — very large randomized batches
whose aggregate is the signal. **Every seat in every game draws its own genome
at random, independently of every other seat and every other game**; the
gene's value is the win rate of the seats that had it on against the win rate
of the seats that had it off. Because every OTHER gene is random on both
sides, a gene cannot ride on the genes it happens to be drawn beside: averaged
over thousands of random backgrounds, **each gene holds its own**.

*"We don't need the foldover pairs. We want more randomness in the tests; we
don't want exact opposite genomes being tested. Genes on/off randomly, no
complement, large batches of Monte Carlo simulation, measure win rates
above/below expected. Genes at p = ½ except for known default-on genes, which
can be p = 0.75."* — operator, 2026-08-23. That replaced the paired designs
(the foldover and its prior-weighted variant) with one rule. On 2026-08-24 the
operator moved the draw's centre onto the default genome: *"we should bias
towards picking 'on' genes as we want high level tournament competition and
want to select for genes that improve upon this performance, not some baseline
performance. Each tournament genome should default to our default genome. From
here, there should be a ¼ chance a default-on gene turns off and a ¼ chance a
default-off gene turns on. For a gene that is on at this point, there should be
a 60% chance of using the top version of the gene and a 40% chance of using a
different gene version (randomly pick among the rest). Genes with only one
version will use the one version."* That is the whole design:

| | |
|---|---|
| unit | **the seat** — one major seat in one game, carrying a genome and an outcome |
| draw | **every seat starts from the default genome**: a gene the deployment ships on stays on with **p = 0.75** (a ¼ chance of turning off), any other screened gene turns on with **p = ¼**, so the batch plays mostly the genome people actually get while every gene keeps both arms populated (`P_ON`, `P_DEFAULT_ON`; `--p-on`, `--p-default-on`); a gene that is on plays its **top version 60%** of the time and one of its other versions, drawn evenly, the other 40% (`BEST_VERSION_SHARE`) — a gene with one version plays that version |
| pairing | **none** — nothing is mirrored, complemented or matched on a map |
| estimate | seats-on minus seats-off, per gene, with every error **clustered by game** (the seats of one game share a winner) |
| adjusted | the same Δ from one regression of the seat outcome on every screened gene at once, so a gene is not credited with its neighbours' chance imbalance |

From 2026-12-11 to 2026-12-16 the tournament drew five costly, losing opt-in
genes at 5% instead of 25%. All five were cut from the code and the limit with
them (#8154, #8164): a gene that costs time and loses games is deleted, not
drawn less often. Each was off in the default genome, armed on no live lane,
failed the operator's gene rule (Δ below −0.2 pp or P(Δ>0) below 20%) and had
no later version:

| Gene | CPU time per turn | Win rate | Source |
|---|---:|---:|---|
| `unit-preservation` | +7.01% ± 0.13% SE | −1.15 pp ± 0.19 pp SE | eight disjoint batches, 31,705 games through 2026-12-11 |
| `battle-solver` | +4.11% ± 0.12% SE | −0.35 pp ± 0.20 pp SE | the same eight (`docs/BATTLE_SOLVER.md`) |
| `land-grab-outlasts-the-opening` | +1.21% ± 0.26% SE | −1.3 pp ± 0.4 pp SE | batch 20261211T171649Z-2658, 41,556 seats |
| `every-lane-fights-the-conversion` | +0.96% ± 0.24% SE | −1.1 pp ± 0.4 pp SE | the same batch |
| `friendship-spares-the-target` | +0.97% ± 0.24% SE | −0.7 pp ± 0.4 pp SE | the same batch |

The standing cadence this implies:

1. **Screen** the full genome after each batch of landed treatments — a
   gene's price is not a constant of nature (`wide-map-capacity` measured
   **−3.4 pp** wins with all six lanes live and **+19.2 pp** with only
   `domination,score`, from the same code). That spread is why there is
   exactly ONE screen: a column only means something against a fixed world.
2. **Repair** what measurably hurts, giving the gate back the premise it
   claimed.
3. **Re-screen the repaired genes on disjoint seeds** before believing the
   fix. A repair is a hypothesis until the screen says otherwise.
4. A gene the screen flags is **confirmed by a single-gene run**
   (`--genes tag`) on disjoint seeds before it moves a default — see *Two
   stages* below.

## ⭐ Two tables: 70% CPL free-for-all, 30% standard (operator, 2026-12-29)

*"lets actually run a mix of games. we can start with 70% cpl tournament
settings and 30% of games under the existing rules"*

The continuous batch passes `gene_screen --table-mix cpl:70,standard:30`. Each
game is dealt one table by its seed:

| | CPL table | standard table |
|---|---|---|
| share of games | **70%** | **30%** |
| majors, city-states | 10, 15 | 6, 9 |
| map | Large, one of the league's nine or Highlands, ten seeds each in turn | Continents 74×46 |
| rules | `cpl_practice` with the FFA trade terms, Balanced start, New World age, no disasters | Gathering Storm |
| barbarians | none | Deity |
| turns | simultaneous, each seat planning on what it can see | one seat after another |
| victories | all six in every game | the `--victory-mask` cycle |
| chance of a win | 1 in 10 | 1 in 6 |

Both play Online speed for 250 turns at Prince with no bonuses. The CPL table is
the one `civvis ffa` practises on ([CPL_FFA.md](CPL_FFA.md)), not the 4v4 of the
Premier League. The screen prices a gene by the seat that carries it, and in a
team game that seat's win is mostly its three teammates' doing.
`civvis ffa` also makes a seat separate stacked units before its other orders;
the screen does not.

**It is still the standard shape.** The header's map legs describe the standard
table, `table_mix` and `tables` say the rest, and a CPL seat's row carries
`table: "cpl"` and `table_map`. A standard game of a mixed batch is the game its
seed always played, though its genomes are drawn afresh. The ledger pools mixed
batches with the standard ones before them, so the defaults move toward the CPL
table as mixed batches fill the evidence window.

**How the two are read together.**

- A gene's win Δ is over all seats. Each table's own average is taken out
  first, so sitting at a table of ten is not a gene's fault. About 80% of the
  seats are CPL ones, so the pooled column is mostly the CPL reading.
- A batch's column is read against its own chance: games over seats, one win in
  8.8 seats at 70:30 (`seats_per_game` in `tools/genes.py`).
- `by_table` in the `--json` summary has every gene at each table alone, and
  `--analyze` prints the genes the two tell apart most. Look there before
  calling a gene good at both.
- The victory-mask readings, the lane census, the live-drift meter and the
  site's self-play charts read standard games only.
- A gene's cost is fitted within each table, in units of one seat of six.
- Genes about barbarians act only in the standard games.

**What it costs.** On one binary (2026-12-29, `games` profile) a CPL game took
24.4 CPU-seconds (50 games) and a standard one 7.3 (40 games). A batch of
10,000 mixed games is about 2.7 times the work of a standard one.

To change the shares, pass the scheduler `--table-mix`
([CONTINUOUS_BATCH_OPERATIONS.md](CONTINUOUS_BATCH_OPERATIONS.md)).
`cpl:100` plays the CPL table alone. A mix that repeats in step with the victory
masks is refused (2:1 beside three masks), since one mask would then never meet
a standard game. The replay tools (`gene_replay_plan.py`, `gene_replay_pairs.py`)
read standard batches only.

## ⚠⚠ What the screen measures: Prince self-play, not the live seat (2026-11-27)

Every reporting batch in `docs/gene_ledger.json` is **CIVVIS seats playing
each other at Prince**, six to a table and since 2026-12-29 ten at most. The live seat is one CIVVIS agent against
five Firaxis AIs, mostly at Deity. A ledger verdict says how a gene does
against our own agents. It is not evidence against the Firaxis Deity AI,
and the ranking, the strategy panel and the Interpretability page now say
"Prince self-play" wherever they show one. `tools/test_sim_live_calibration.py`
holds the field facts below to the files that make them true: Prince's
handicap row, the screen's defaults, the batch's flags and every source's
rung. It fails when a reporting batch plays another field, so the label
cannot go stale.

**What `difficulty` does in a screen game.** The continuous batch passes
`gene_screen` only `--games --target-games --start-seed --jobs --out
--append` (`run_segment` in `tools/continuous_batch_scheduler.py`). So it
plays the binary's defaults: `--difficulty` falls back to
`civvis::game::default_difficulty()`, which is `prince`, and `--handicap all`
gives the rung to every major alike. A rung reaches a major only through
`Game::takes_handicap`: the yield percentages, Combat Strength, experience,
and bonus start units of `data/difficulties.json`. Prince gives Civilization VI's
own AI one step of yields and 10% extra combat experience. Our default
self-play table skips both (`Game::base_prince_table`). Each measured
seat therefore plays with the same bonuses as an ordinary human slot
at Prince. What is left is the city-states' two starting
Warriors (one more per rung from Emperor up), and the genes that read the
rung: two act at Immortal and Deity only and so never fire in a ledger game
(`capital-walls-at-any-ratio`, `immortal-skips-the-prophet-race`). The
barbarians are the exception: they play Deity in every screen game
(`SCREEN_BARBARIAN_DIFFICULTY`). At any rung under `--handicap all` the six
seats are boosted alike, so a seat wins 1 in 6 by symmetry and a gene's
on-off difference is measured against our own random genomes. The header's
other legs do not change that. `player_contract: observed-player-v1` is the
information contract: each seat plans on its own observed view
(`Game::player_decision_view`). `target_mix` is the lanes a measured seat
draws from, and `native_competitions` whether the World Congress
competitions play natively. None of them puts a Firaxis-level rival at the
table.

Every seat votes in the World Congress. From 2026-12-15 to 12-24 every seat
also moved its votes onto the winning side once the others' were cast, as the
live host does for our one seat (`Game::congress_host_joiners`). Since
2026-12-24 only a measured seat facing rival chairs does (`host_joiners`; the
operator's decision): six seats that all move end on the winning side of every
resolution and are all paid for it. Of the same 160 deals with every victory
on, 140 ended by Diplomacy with it and 53 without
(`data/interpretability/congress_votes.json`). Screens of the two spells price
Diplomacy differently.

**What the Elo table's `civ6:<level>` rows are.** `strategy_elo` seats the
`stock` agent (`CIV6_REFERENCE`, `AdvancedAi::new()`: the production genes,
every opt-in off) with the level's AI handicap at a four-seat table. The
other three seats are roster agents on the human's terms (`human_seats`).
The fit (`strategies::fit`) has a seat win with probability proportional to
`10^(elo/400)`, pinned so that Prince (`stock`, unhandicapped) is 1000.
Nothing of Firaxis's plays.

**The live arrangement exists in the screen.** `--rivals firaxis-faithful
--handicap rivals --rival-chairs 5` seats one measured seat against five
chairs of the deployment genome that carry the rung's handicap (*The
faithful field*, below), and the rival-only knobs under it calibrate those
chairs' economy and space race. On this M4 Air, loaded by other work, such a
game cost 37–66 s of CPU (200–360 ms a turn) against 49 s (240 ms a turn) for
a standard self-play game the same night. So a game costs about the same, but
it measures one seat where the standard game measures six, and a gene's error
over the same games is √6 ≈ 2.4 times wider.

**Calibration.** `tools/sim_live_calibration.py` compares the ledger's
`results.jsonl` (the Official Benchmark and everything after it, 6p
Continents, a game counted once by its best run) with what the simulator
predicts for the same table. Read 2026-11-27 at 05:20Z, main d07b91fb:

- **Elo**: our lane's twin against five copies of `civ6:<level>`, on the
  fit's own model, with `beta/elo_page.py`'s twins and fit. Two stand-ins are
  priced: the published `stock` one, and `oldguard` from a 40-table-a-rung
  calibration run (`docs/ELO.md`, "A candidate that agrees").
- **Native**: one measured seat (`--deployment-genome --target-mix
  science,religion`, the live lanes) against five handicapped chairs. The
  faithful field is the recommended calibration below (rung −2, pace, late
  science 75, space floor 62, victory pace 175; seeds 59200000+). The other
  three columns are the three kinds `--rivals firaxis-mix --rival-chairs 5`
  deals one game in three each (`rival_kind`, seed mod 3; seeds 59600001+
  and 59610000+, no calibration knobs): `legacy` is the `oldguard` agent,
  `firaxis-mix` is `stock` on a lane, and `random` is the deployment genome.
  `--rival-kind` reads one of them.

Each cell is the predicted win rate, or the native wins over games, with the
miss against live in points:

| Level | Live | Live-implied rival Elo | Sim `civ6:` Elo | Elo: `stock` stand-in | Elo: `oldguard` stand-in | Native: faithful field | Native: `oldguard` chairs | Native: `stock` chairs | Native: deployment chairs |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Lv 4 Prince | 39/39 (100%) | ≤ 258 | 1000 | 44.7% (−55) | 89.2% (−11) | 5/30 (−83) | — | — | — |
| Lv 5 King | 30/40 (75%) | 686 ±126 | 1197 | 17.1% (−58) | 44.9% (−30) | 5/30 (−58) | — | — | — |
| Lv 6 Emperor | 32/56 (57%) | 844 ±100 | 1526 | 4.0% (−53) | 38.7% (−18) | 0/9 (−57) | 3/6 (−7) | 6/6 (+43) | 0/6 (−57) |
| Lv 7 Immortal | 16/53 (30%) | 1120 ±113 | 1683 | 2.2% (−28) | 19.9% (−10) | — | — | — | — |
| Lv 8 Deity | 46/245 (19%) | 1292 ±63 | 1972 | 0.5% (−18) | 16.6% (−2) | 0/24 (−19) | 1/12 (−10) | 2/12 (−2) | 0/12 (−19) |

"Live-implied" is the rating the level's rivals would need for the Elo model
to predict the live record, which is what the ELO Rankings page plots. The
published stand-in is far stronger than Civilization VI's own AI at every
level: 500–700 points from King to Deity, and more at Prince. A table of one
seat against five copies of a rival reads that rival 100 to 180 points low
(`docs/ELO.md`, "Why a rung sits alone"), which still leaves 300 points or
more at every level. The faithful field is further off still. Its chairs are
our own deployment genome, so at Prince and King it is an even table (5 of
30), where the live seat won 39 of 39 and 30 of 40. At Emperor and Deity it
won nothing in 33 games, and its rivals won by Culture as early as turn 101,
where live losses are 74% rival Science at a median turn 186. The
uncalibrated deployment chairs read the same. `stock` chairs on a lane swing
from 6 of 6 at Emperor to 2 of 12 at Deity.

The one stand-in both instruments agree on is `oldguard` with the level's
handicap. The Elo model puts it 2 to 30 percentage points under live from
Prince to Deity. Its 3 of 6 Emperor and 1 of 12 Deity native games are
consistent with live's 57% and 19%. That makes it a candidate, not a fit: 18
native games cannot separate it from its neighbours.

The lanes do not transfer either. The Elo table rates `holy` (Religion) 353
points above `moonshot` (Science), seven times the strength. Live, the two
lanes win alike: 22 of 118 and 24 of 127 at Deity, 8 of 14 and 24 of 42 at
Emperor. Fitted one lane at a time, the same Firaxis Deity AI reads 1423 ±82
against our Religion seats and 1067 ±80 against our Science seats, the sim's
own gap reflected back. A lane verdict from self-play is a statement about
our agents against each other.

**Why the continuous batch does not switch to the live arrangement.** Each
reason is in the code:

1. **The batch rule would flip the whole genome.** A batch's column for a
   gene is `(win_on − 1/players) × n_on × 10,000 / seats`
   (`total_seat_batch_wins_value`). The rule turns a gene on above +3 and off
   below −3. That arithmetic is a difference only while both arms sit
   symmetric about 1 in 6, which a self-play batch guarantees. With one
   measured seat against five rivals, both arms sit wherever the field puts
   the seat. At the live Deity rate (19%) every default-on gene would read
   about +175 and every opt-in about +58, so every gene turns on. At the
   calibrated field's Deity rate every gene turns off. Re-basing the rule on
   the on-off difference comes first, and that changes which genes are
   default-on.
2. **The publication would refuse it.** `genes.reporting_batch_records`
   refuses three columns that played different fields (`field_drift`). The
   epoch that lets a new contract start fresh columns
   (`reporting_contract`) keys on the player contract, the target mix and
   native competitions, not on the field. So the first faithful batch would
   stop at publication, and the scheduler does not start the next batch
   until a publication merges.
3. **No stand-in the screen can seat is fitted to live win rates.** The
   faithful field's knobs were fitted to the rivals' economy and finish
   turn when our seat won almost nothing, and at today's genome it misses
   by 19 to 83 points. The `oldguard` candidate plays only as one game in
   three of `--rivals firaxis-mix`, which spends the other two on fields
   that miss; it needs a rival kind of its own and a few hundred games a
   level before it is a profile.

**What to run instead.** Price a gene at Deity in the live arrangement as a
probe, beside the ledger rather than in it, read on its on-off difference,
end turn and score share (the faithful-field sections below say how), and
check the field against live from the same rows:

```
gene_screen --rivals firaxis-mix --handicap rivals --rival-chairs 5 \
  --difficulty deity --target-mix science,religion \
  --genes <tag> --games 900 --out rows.jsonl
python3 tools/sim_live_calibration.py --engine rows.jsonl --rival-kind legacy --max-miss 10
```

To play the games on GitHub's runners, put `python3 tools/hosted_games.py play
--` before the flags instead of `gene_screen` (docs/VERSION_CONTROL.md, "A
strategy test's games on idle runners").

A gene's own test says nothing about the sum. `python3 tools/old_ai_seat.py`
seats the AI of some days ago in the measured chair of today's game, with the
same maps, rules and rivals, and says whether all merges since then win more.

Read the gene on the `legacy` games only (the third of the batch whose rival
rows say `rival_mix: "legacy"`). `--max-miss PP` makes the second command
exit 1 when any level's engine games miss live by more than PP points. That
is the gate a field must pass before its verdicts may be read as Deity
evidence, and no field has passed it yet (the closest is below). The faithful field's command
(below) still prices the same gene against stronger rivals, but nothing in
it is calibrated to the live seat's win rate.

### ⭐ The closest field to live Deity: `oldguard` chairs at war pace 100 (2026-12-16)

```
gene_screen --rivals oldguard --handicap rivals --rival-chairs 5 --difficulty deity \
  --rival-war-pace 100 --deployment-genome --live-genome <a live run's summary.json> \
  --target-mix science,science,science,science,religion,religion,religion,civvis,diplomatic,culture,domination \
  --victory-mask cycle:none,diplomatic,diplomatic+religious,diplomatic+religious,diplomatic+religious \
  --games 120 --start-seed 71600000 --trace --out rows.jsonl
```

⚠ `--live-genome` is the seat's whole genome. `deploy/live-force-on.txt` is an
addition to the ledger's defaults, so on its own it switches off every default it
does not repeat, 195 rules on 2026-12-24. A live seat plays both together, and
`gene_screen` warns when a list leaves more than 40 defaults out.

`--seat-genes TAG,...` gives rules to the measured seats and to no rival chair.
A `random` chair of `--rivals firaxis-mix` plays the measured seats' list, so a
rule added by `--live-genome` goes to both sides. Use it for a rule that has to
hold against our own AI, such as a defence against a Religious victory.

120 games a level, against the live record of the last seven UTC days
(`live_status.py`, read 2026-12-16):

| Level | Field | Live, 7 days | Miss (pp) |
|---|---|---|---:|
| Lv 8 Deity | 30/120 (25%) | 27/142 (19%) | +6 |
| Lv 7 Immortal | 61/120 (51%) | 36/72 (50%) | +1 |
| Lv 6 Emperor | 101/120 (84%) | 51/72 (71%) | +13 |
| Lv 5 King | 115/120 (96%) | 75/95 (79%) | +17 |
| Lv 4 Prince | 120/120 (100%) | 106/120 (88%) | +12 |

At Deity with the Diplomatic victory closed it is 14/96 (15%) against 14/114
(12%) live; open, 16/24 against 13/28. On 200 Science seats with Diplomatic
closed, 7.5% were eliminated and a rival's Science victory came at a median
t189 (live: 7% of 41 unmodded games, about t190).

⚠ **It does not pass the `--max-miss 10` gate.** `sim_live_calibration.py`
reads every live game since the benchmark began, most of them played by older
genomes, and against that record the field misses by +12 at Deity and +26 at
Immortal. Against recent games it is close at Deity and Immortal only. Below
Immortal it is too easy. The seven-day record also includes games with rival
mods.

⚠ **Its economy still runs ahead of live.** At t100 a Science seat makes 69
Science and 113 Production here, against about 37-51 and 80-82 live. War is most of
that gap: the same seat makes 91 Science with no war pace, 56 at pace 500 and
45 at pace 1500. Higher paces match the economy but hold seats at war more
often than live (46% of them at t50 under pace 500, against 22%) and eliminate
20% or more.

**The chairs leave the Statue of Liberty to others since 2026-12-22**
(`rivals_leave_the_statue`), as the live Firaxis AI does: no rival's Statue was
seen in 73 live Deity games with every victory on. The table above predates it.
On 200 paired Deity maps a lane, every victory on:

| Our seat | Our Statue | A rival's Statue | Won | Won by t157 |
|---|---|---|---|---|
| Diplomatic, before | 113 | 69 | 181 | 114 |
| Diplomatic, after | 161 | 0 | 188 | 130 |
| Science, before | 117 | 59 | 174 | 107 |
| Science, after | 145 | 1 | 183 | 120 |

It makes a field that was already too easy with the Diplomatic victory open a
little easier. Read a gene there by the turn we win, not by wins: in the live
games a rival had won 15% of the time by t153, 45% by t177 and 87% by t193.

**The faithful chairs turn on a Diplomatic leader as the live field does since
2026-12-23** (`field_turns_on_the_leader`): at 15 points in 62% of World Leader
votes, from 16 in 80%, all of them together. Before, never at 15 and always from
16. Read from 262 real votes our seat went into leading; a session that won the
game leaves no result in the log and has to be counted from our own ballot.

**The chairs leave most Aid Requests alone since 2026-12-23**
(`Game::leaves_the_aid_request`, on the same setting), and no request opens
before the Medieval era, when the World Congress first sits. First place pays
two Diplomatic points. Finished requests, live six-player games with the
Diplomatic victory on (2026-12-12 to 12-23) against Deity games of this field:

| Opened before turn 115 | Finished | A rival scored | We led |
|---|---|---|---|
| Live, 189 games | 52 | 10 (19%) | 42 (81%) |
| Simulated before, 207 games | 114 | 114 (100%) | 3 (3%) |
| Simulated since, 393 games | 142 | 24 (17%) | 99 (70%) |

Later requests stay rarer than live (10 finished in 393 games against 42 in
189), because the simulator runs one competition at a time. A row's
`aid_requests` holds each request, our score and the best rival's.

**The chairs ask for Religious Settlements first since 2026-12-23**
(`AdvancedAi::oldguard_rival_chair`), as RHAI does. That pantheon gives a free
Settler. Our seat asks for it first everywhere, and the old chairs asked for
Divine Spark, so it was ours for nothing:

| Religious Settlements | Our seat | A rival, median turn |
|---|---|---|
| Live Deity, 2026-12-11..22 | 6 of 103 | t9 |
| `oldguard`, before | 56 of 60 | |
| `oldguard`, after | 4 of 60 | t9 |
| `rhai-5` and `rhai-5-live`, unchanged | 3 of 60 each | t8 |

On 120 fresh paired Deity maps a lane, our seat now holds 0.40 (Religion) and
0.58 (Science) fewer cities at t40, and makes 2.3 and 3.9 less Production. Its
wins do not move clearly (38 to 44, z 1.1, and 108 to 103, z -1.2). Rows from
before and after are not comparable.

**Rival chairs ask for Fertility Rites last since 2026-12-23**
(`AdvancedAi::set_rival_leaves_fertility_rites`; `oldguard`,
`firaxis-faithful` and the RHAI fields). RHAI weighs that pantheon at 1 to 3 in
every strategy, and in 72 live games at Emperor and above a rival held it in 3.
Our seat took it, with its free Builder, in 57. The chairs asked for it second
or third, which left our seat with God of the Sea. On 120 fresh paired Deity maps
a field, our seat now holds it at t30 in 91% (`oldguard`) and 93% (RHAI lanes),
from 1%, and has 0.32 and 0.43 Builders at t20, from 0.15 and 0.17 (live 0.74).
It wins 58% on `oldguard`, from 42% (z 3.1). Rows from before and after are not
comparable.

**War is what costs the seat its games here.** On Science seats with Diplomatic
closed it wins 26% with no war pace (77 of 300), 14% at pace 100 (28 of 200), 11% at 200,
6% at 500. A gene that only pays in peace reads well on the standard screen and
does not help here.

**`campus-claims-the-free-slot` is not the answer to the missing Campuses.**
Live Science seats hold 2.4 Campuses at t100 against 5.4 in the peaceful field.
Forcing the claim on 300 paired maps (no war pace) gave +8.2 ± 1.1 Science at
t70 and then -26 ± 10 Science and -47 ± 12 Production at t150, with wins 77
against 82.

⚠ **Do not shorten the game to read its opening.** `--turns 110` moves every
clock that is a share of the game's length: the seat leaves its expansion half
at t55 instead of t125. Play the full 250 turns and read the `--trace` marks.

## ⭐ ONE SCREEN (operator, 2026-08-22)

*"lets drop all the native screen / war screen stuff. we should just have 1
screen - 6p continents map for now. keep it simple. each civ gets a separate
genome and we measure the win rates across for each gene across many games when
gene is on and when gene is off."*

| leg | value |
|---|---|
| majors | **6**, each carrying its own drawn genome |
| map | **continents**, **74×46**, **9 city-states** — Civilization VI's own six-player row (`CIV6_MAP_SIZES` "small": 580 tiles and 1.5 city-states per major, three continents) |
| speed | **Online**, its own **250-turn** clock; a game that reaches it is a score victory, not a truncation |
| lanes | **all six**; no restricted-lane regime |
| civs | shuffled per map |
| majors' rung | **Prince** in every published batch. This row named `--difficulty emperor` as the documented invocation from 2026-08-25, but the continuous batch passes no `--difficulty`, so it plays the code's Prince default, and every source in `docs/gene_ledger.json` records `prince` or nothing (*What the screen measures*, above). ⚠ Provenance, not an enforced leg: the header records the rung and the ledger would pool another one, so read `difficulty` on a source before comparing two |
| barbarians | Deity, their own tournament rung whatever the majors play: the high raid band (three melee and two ranged) and, since 2026-12-13, a live Deity table's technology clock (`barb_field_techs`, [DEITY_FIELD.md](DEITY_FIELD.md)), because the Barbarians know what half the majors know and no major here plays Deity |

`gene_screen --games N --out rows.jsonl` *is* the screen, at Prince, as the
continuous batch runs it (`--difficulty emperor` was the documented form from
2026-08-25, and no reporting batch played it). Every **map** flag still exists, and every one of them turns a batch
into a **probe**: `tools/genes.py` refuses a source whose header does not
match the map legs of this table, so the ledger cannot quietly hold two
worlds in one column. The shape lives in `SCREEN_PLAYERS`/`SCREEN_MAP`/… in
`src/bin/gene_screen.rs` and in `SCREEN` in `tools/genes.py`, and a test
fails if the two drift apart. The three training-regime flags of 2026-08-25
(`--victory-mask`, `--difficulty`/`--difficulty-rotate`, `--rivals`) are
recorded on the source and are not legs; each has a section below.
The draw design is deliberately **not** a leg of the shape: a file written by
the earlier paired designs at this shape prices the same genes on the same
board, and the estimator reads both the same way — rows are seats.

⭐ Since 2026-08-24 one probe has a name and a section of its own: **the
contested field** (`--contested`), where rival seats are pinned to genuinely
pursue a diplomatic or culture victory so a denial gene has something to deny.
It changes no leg of the table above, is refused as a ledger source on two
header legs of its own, and is documented under *The contested field* below.

⭐ Since 2026-08-25 the screen can also play **rotating victory masks**
(`--victory-mask rotate:N`): each game closes N of the five real conditions,
drawn from its seed, and score stays on. Every lane is live across the batch,
so it is **still the standard shape** — the ledger accepts it — and each row
carries the lanes its game closed, so a lane gene can be read with its lane
open against closed. See *Rotating victory masks* below.

**What this replaced.** Two regimes: `native` (all six lanes, six players) and
`war` (`--victories domination,score`, four players), the second one added
because the 31 war and siege genes were being asked what they contribute to a
game that ended by conversion at turn 149. Their columns were never comparable
— a four-player seat wins 1-in-4 by chance against 1-in-6 — and the war regime
never entered a default, so its rows are gone rather than carried. The war
question is answered by the map instead: see below.

### Why continents

Measured on the same seeds (140000000+, 60×38, six city-states, one screened
gene so the census reads the baseline genome, on `d713b019`):

| ending | pangaea 250 | continents 250 |
|---|---:|---:|
| religious | 48% (t174) | **28%** (t181) |
| score (at the clock) | 38% | **52%** |
| culture | 11% | **18%** |
| science | 2% | 1% |
| diplomatic | 1% | 0% |
| domination | 0% | 0% |

Pangaea was a religion race that decided half its games by conversion before
anything else could pay. Continents halves that grip and doubles the games
decided on score, for **+11.9% wall per game** (34.5 → 38.6 s at that size).
That is a real de-biasing of the instrument at a price worth paying.

⚠ Those numbers are from a 60×38 six-city-state probe. **At the screen's own
74×46 nine-city-state shape the de-biasing is much larger**, measured on this
branch (seeds 170000000+, 12 pairs = 24 games, 98 genes screened):

| ending | pangaea 60×38 | continents 60×38 | **the screen (continents 74×46)** |
|---|---:|---:|---:|
| score (at the clock) | 38% | 52% | **75%** (median t250) |
| culture | 11% | 18% | **17%** (median t221) |
| religious | 48% | 28% | **8%** (median t203) |

Room is what breaks a conversion race: on the six-player map Civ VI actually
uses for six players, the faith that swept 48% of Pangaea games takes 8%. ⚠ That
last column is **24 games**, a pilot reading and not a census — it fixes the
direction and the order of magnitude, not the percentages.

**Cost at the screen's shape: ~52 CPU-seconds per game** (24 games, 1,244 CPU-s,
98 genes screened, `--jobs 10`), against 38.0 s at 60×38. So a 10,000-game
batch is **~144 CPU-hours** — about 15 hours of wall clock at ten jobs. Budget
from this number, not from the older 60×38 ones.

⚠⚠ Science and diplomatic victories land at median **t283 and t285** — past the
standard clock — so at 250 turns they are 1–2% of endings. A science or congress
gene therefore **cannot pay through the win axis**: the seat it would have
carried to a science victory shows up as a score win or a score loss instead.
Those genes pay through **score share**. Read a lane gene's share column and
its `share helps` verdict before calling it inert; the batch rule reads the
win axis only, so this evidence stands beside its answer, not inside it.

⚠⚠⚠ **THAT IS NO LONGER TRUE, AND THE CORRECTION IS LARGE (2026-08-25).** The
paragraph above was measured on `d713b019` in August. On the current binary the
science lane lands *inside* the clock, and at the documented Emperor rung it is
now what ends most games:

| rung | games | science | religious | culture | diplomatic | score at the clock |
|---|---:|---:|---:|---:|---:|---:|
| Prince | 24 | 33% (median t238) | 8% | 4% | 0% | 54% |
| **Emperor** | **600** | **88% (median t193)** | 8% | 3% | 0% | **0%** |

Emperor: `docs/gene_screens/2026-08-25-emperor-600-games-3600-seats.json`
(600 games, 3,600 seats, `--difficulty emperor`); Prince:
`docs/gene_screens/fires/science-victory-drive.json`. **At Emperor no game
reaches turn 250 at all** — every one of the 600 ended on a victory.

So a science gene *can* now pay through the win axis, and the standing advice
to read only its share column would have thrown away the one measurement that
mattered: `science-victory-drive` reads **+3.6 pp on wins (z +2.69) and −0.60
pp on share (z −2.48)** on that Emperor batch — a gene that helps where the
retired premise says it cannot, and hurts on the axis the premise says to read.
Read **both** columns, and read them at the rung the batch names.

Today's genome is the boolean treatment flags below. The growth direction is
"hundreds of genes": the remaining `enable_*`/`disable_*` toggle pairs in
`treatment_flags.rs` (182 exist), and — for the continuous `Weights` — the
binarized genes `gene_census` already studies.

`gene_screen` (`src/bin/gene_screen.rs`) treats every boolean treatment flag on
the Advanced controller as a **gene** — on or off — and prices all of them from
ONE batch of games instead of one arm per flag. It answers, per gene and with
an interval, the question every treatment PR ends on: *does the agent win more
with this on than off?*

```sh
cargo build --profile games --features developer-tools --bin gene_screen
target/games/gene_screen --list                             # the genes, in bit order (64 on 2026-08-19)
target/games/gene_screen --games 600 --jobs 8 --out screen.jsonl
                                                            # ↑ THE screen: no profile flags
target/games/gene_screen --analyze screen.jsonl [more.jsonl ...]  # re-read, merge, re-table
```

## ⭐ A screen carries the binary it played, and a source proves it (2026-08-23)

A column is a claim about code. Until this landed, nothing tied a column to the
code that produced it, and the failure that follows from that has happened
**three times in two days**:

| when | what happened |
|---|---|
| **2026-08-22, P10** | #2266 culled ten genes. P10's simulation binary (`d23f92d9`) was built **1h43m before that merge**, so the batch was already in flight and published a **+63** column for `holy-lane-parity` after the gene's code was gone. The reading turned out to be real: the gene was restored (#2299) and confirmed directly at **+99, z +4.05** (#2307). The project got the right answer from a careful reader, not from a gate. |
| **2026-08-22, #2307** | The direct arm's write-up states its source commit and its release binary's SHA-256 **in prose**, in a Markdown header line, because the analysis artefact had nowhere structured to put them. `docs/eval/2026-08-22-standard-gene-screen-23622-paired-seats.md` does the same. |
| **2026-08-23** | The first standard-shape screen re-priced `barbarian-hunt` from the legacy **−1.73 pp** to **+0.20 pp** (z +0.65) while a sibling change was minutes from deleting that gene on the legacy reading — which would have made a brand-new screen a source pricing a gene the code no longer had. |

### What the header now carries

`gene_screen` stamps every batch before its first game and prints the stamp on
the first line, so an eight-hour run the ledger would refuse says so at the
start rather than at the end:

```text
build: 4391f51c835f (build-tree) · 100 genes sha e6015634ff76 · binary sha b59c4c4e0648
```

| field | what it is |
|---|---|
| `commit` | the revision the binary was built from |
| `commit_source` | `env` (`CIVVIS_COMMIT`, which every supervisor already sets), `binary-name` (a promoted `civvis-<40-hex>` executable), `build-tree` (Git where the crate was compiled), or `unstamped` |
| `dirty` | tracked changes under `src`, `crates`, `Cargo.toml`, `Cargo.lock`, `build.rs` or `data` — everything a played game comes out of |
| `genes_sha256` | ⭐ sha256 over the gene tags **compiled into this binary**, in header order |
| `binary_sha256` | sha256 of the executable's own bytes — the field #2307 wrote by hand |

**`genes_sha256` is the load-bearing one, and it is the only one that cannot go
stale.** It is hashed from `gene_table()` as compiled, never read back from a
file, an environment variable, or a working tree. A commit can be misreported;
the gene set of the running code cannot. Everything else is defended by
refusing to guess: `CIVVIS_COMMIT` first, then the promoted executable's own
name, then the build tree — and the build tree is dropped entirely when the
tree took a commit touching a build input **after** this executable was linked.

⚠ **Give each worktree a `--target-dir` of its own.** Cargo names a workspace's
artifacts alike in every worktree and tells a stale one by its files' times
alone. Build worktree A and then an older worktree B into one directory, and B's
program can link A's engine, so an A/B plays one engine twice. Such a build has
no commit since 2026-12-24: it prints
`⚠ UNSTAMPED (unstamped-engine-of-another-checkout)`.

The revision is deliberately *not* baked in at compile time: #892 removed that
because it forced a full optimized rebuild for every promoted HEAD, and
`build.rs` is empty for exactly this reason.

### What the ledger refuses

`tools/genes.py` re-derives the gene tags at the commit a source claims —
every screenable row of the registry `src/ai/advanced/genes.rs` in order,
which is exactly what `gene_table()` builds (and, for a commit older than the
registry, the three tables that preceded it) — and refuses the source when the
fingerprints differ, **in either direction**:

- a gene **priced here and absent at that commit** — P10's shape;
- a gene **present at that commit and never compiled in** — which is what an
  unmeasured gene quietly looks like.

It also refuses an unstamped build, a dirty one, a commit this clone cannot
read (fetch it; a claim nobody can check is not a pass), an artefact whose
stamp does not describe its own header, and a source pricing a gene the
repository no longer registers — 2026-08-23's near miss.

`--unverified-build "<why>"` records one anyway, and the reason is written into
the ledger beside the source it excuses. That is deliberately the same idiom as
`--legacy-shape`: one flag at the `--source` path per guard, each recording its
deviation in the artefact. The two are independent — the shape escape does not
waive the build check and the build escape does not waive the shape check.

**Legacy sources are grandfathered and named, never silently accepted.** The
sources recorded before 2026-08-23 carry no build block, because the games are
already played; they are kept as history and printed as `pre-fingerprint` on
every line the tool writes:

```text
  source legacy   pre-fingerprint docs/gene_screens/2026-08-22-p10-…json  (35148 seats, …)
  ⚠ 7 of 7 sources predate the build stamp (2026-08-23) and are kept as pre-fingerprint history
```

A source that carries a block is checked. The absence of one is a fact about
the file's age, not a way past the guard — `gene_screen` always writes it now.

### How the two definitions are kept from drifting

The same way the screen's shape is: pinned on both sides, with a test that
fails when one moves.

- `gene_screen.rs`'s `the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables`
  parses the two source tables by the ledger's own rule and asserts the result
  **is** the compiled `gene_table()`. If the text rule and the compiled table
  ever disagreed, the guard would refuse every honest screen.
- `tools/test_genes.py`'s `TheHeaderFieldsMatch` compares the fields of
  the Rust `Build` and `Batch` structs against `BUILD_KEYS` and `BATCH_KEYS`,
  so a field added on one side and forgotten on the other fails a test rather
  than reaching the ledger.
- `TheGeneSetDerivation` runs the derivation at **P10's own source commit** and
  asserts it reproduces the 75 gene tags P10's real binary wrote into its
  header — a genuine artefact, not a fixture.

### A screen declares its size before it plays

P10 "ended early at the operator's request" at **5,858 of a planned 10,000
games**. Stopping early is legitimate and stays legitimate; an artefact that
cannot be told apart from a finished screen is not. `--games N` pre-registers
the batch on its own, so the common case needs no extra flag, and
`--target-games N` declares the whole screen when it is split over `--append`
sessions (each segment on its own disjoint start seed; the analysis sums them).
The header records the games, the seats they imply, and the seed
window reserved; every printed table and the analysis JSON then read actual
against intended:

```text
⚠⚠ PARTIAL SCREEN · 35148 of 120000 intended seats (29.3%) · seeds 100000000..100009999 reserved — a truncated run, not a completed one
```

A file written before this says `⚠ batch size was not pre-registered`, which is
the honest answer rather than a guess. The ledger prints `⚠ PARTIAL n/N` beside
such a source and records it.

## How the screen works

- Game `i` of a batch plays seed `start_seed + i`. Every major seat draws its
  genome from `(start_seed, i, seat)`: each screened gene on with its draw
  probability, every other gene held at the deployment default. A run
  reproduces exactly, and `--append` on a disjoint `--start-seed` draws
  disjoint genomes.
- Minors and barbarians are stock. The field a seat plays against is the
  other five random genomes — effects are averaged over random opposition,
  not measured against a fixed production field. A flag that only pays
  against untreated opponents is a flag the mixed ecosystem does not have.
- One row per major seat: genome beside outcome, plus the end-of-game census
  fields below. Nothing is ever replayed to ask a new question of the rows.
- `N` games give every gene about `N·players·p` seats on and `N·players·(1−p)`
  off. A seat's chance of winning is `1/players`; the table prints every
  gene's on and off rates against it.

### Live continuous-batch accounting

A continuous JSONL file is **not** one line per game: each segment starts with
one `header` record, then every completed all-seats game writes one `game`
record for each major seat — six records per standard game, ten per CPL one.
Never report
`wc -l`, a nonblank-line count, or a raw JSONL record count as games. Use the
validated reader instead:

```sh
python3 tools/continuous_screen_status.py /path/to/rows-continuous.jsonl
python3 tools/continuous_screen_status.py /path/to/rows-continuous.jsonl \
  --analysis /path/to/cutoff-analysis.json
```

It groups records by `(seed, arm)`, requires exactly one record for every seat
and exactly one winner, and keeps **records**, **games**, and **seats** as
separate labeled quantities. A partial write, duplicate seat, inconsistent
winner, undeclared seed, malformed target, or disagreement with the frozen
`gene_screen --analyze --json` file is an error, not a lower-looking count.
That reader is the required source for live status and cutoff reporting.

Why not one arm per gene: the repository's older instrument priced one flag
per batch (`live` against `live_without_<flag>`, forty to two hundred maps
each) and priced each repair against the background in which every OTHER
repair was on — a link inside an otherwise-whole chain. A random-genome batch
prices every gene from every game, against every background at once.

## What one row of the table means

```
gene                 on n/off n   on%   off%   latest 20k      previous 20k    earlier 20k      all 95% CI       z   shareΔ     z    adjΔpp   read
muster-at-command-…  30120/29880 31.0%  22.3% +8.9pp z+2.53   +8.4pp z+2.40   +8.7pp z+2.51  [ +6.0,+11.4] +6.28  +2.10pp +3.12  +8.1±1.4  helps **
```

| column | meaning |
|---|---|
| `on n/off n` | seats that played with the gene on / off |
| `on%` / `off%` | the win rate (any victory) of those seats, after allowing for the deal (below); `on% − off%` is the win Δ |
| `latest 20k` / `previous 20k` / `earlier 20k` | three newest-first, non-overlapping chronological replications of about 20,000 seats each, whole games only. Each cell is that window's win `Δpp` / clustered `z`; `—` means the file has not accumulated that window yet |
| `all 95% CI`, `z` | the on − off estimate over every seat, errors clustered by game |
| `shareΔ`, `z` | the same contrast on **score share** (a seat's score ÷ all majors' scores): continuous, so it resolves an edge at a fraction of the seats a win count needs |
| `adjΔpp` | the win Δ from one OLS of the seat outcome on an intercept and every screened gene at once; printed once there are at least `genes + 11` seats |
| `compute cost`, `time cost` | percent change per enabled major seat in seconds per completed turn, and in whole-game seconds, on the game thread's CPU clock where every game carries it (see below) |
| `read` | `helps *`/`hurts *` at \|z\| ≥ 2, `HELPS **`/`HURTS **` past the family-wise 5% bar — on the win Δ first, then `share …` when the score-share z says more; `~` otherwise |

⭐ **Every win and score column allows for the deal (2026-12-24).** Before the
first turn a seat has been assigned a victory to play for, some victories are
closed, some of its rivals are assigned the same one, and it has been dealt a
civilization and a place to start. The genes are drawn separately, so none of that says anything
about a gene, but it does predict who wins, and left in it is noise in every
gene's column. The table takes it out: a seat's prediction is fitted on the
other half of the games and centred inside its own game, and the columns read
what is left (`src/bin/gene_screen/fair_deal.rs`). `on%` and `off%` are
therefore win rates after that allowance, not a count of wins divided by seats;
over all seats they still average to one win a game. On 7,172 standard games
the deal predicted 6.0% of who won and 6.5% of the score share, and each gene's
squared error fell by 6%, which is what 6.4% more games would have bought. The
table's header prints the share it took out and the artifact keeps it in
`deal_explains`. A file with fewer than 1,000 games, or one written before
seats recorded their assigned victory, is read as it was played.

The place to start is seven numbers read off the map before the first turn
(`starting_land` on every row, `src/bin/gene_screen/starting_land.rs`): good
tiles, luxuries and city-states in reach, Production, woods and other yields
close by, and the land no rival starts nearer to. On the 10,000 games of batch
`20261224T150535Z-b9f9` they raise what the deal predicts from 6.1% to 9.0% of
who won and from 6.6% to 15.0% of the score share, so each gene's squared error
is 9% and 15% under the figure as played. Fitting 63 numbers instead of seven
gains another 0.2 points of the wins. Files written before rows had the land
are read without it.

"Newest" is input order, deliberately: appended runs can use any disjoint seed
range, while input order is what "latest" means. A pooled flag remains a
screening result; consistent direction across the chronological windows is
the extra evidence to use before dropping a gene or changing the ledger.

The header lines carry a seat's overall win rate against chance, **how the
games ended** (victory type, count, median turn — the world the table was
measured in), the draw the batch used, and a **resolution line**: how many
genes, the smallest win Δ and share Δ this run resolves at 80% power, how many
`*` rows |z| ≥ 2 flags by chance alone (≈ 4.5 of 100), and the family-wise bar
(≈ |z| ≥ 3.5 for 100 genes).

⚠ The table is sorted by the win z, and on the first run every result past
the family-wise bar was on the **share** axis. Read the `read` column, not just
the top of the sort.

⚠ **`~` means unresolved at this size, never "no effect."** A screen's job is
to rank and to say what it could see; a `*` is a candidate for a single-gene
run, not a promotion. Read the resolution line before reading the table.

## Which genes

`--list` prints the genome order. It is **discovered from the gene registry**,
`src/ai/advanced/genes.rs`, never listed by hand: every gene is declared once
there — its tag, its flag, its kind and its two toggles — and the screen
varies every `screenable()` row in registry order:

- `Kind::Repair(axis)` — an engine repair the Civilization VI seat ships and a
  native board can play; on in the genome's universe.
- `Kind::Production` — what production itself turns on before the ledger
  (`strategic-wonders`); on in the universe.
- `Kind::OptIn` — off everywhere until the ledger turns it on
  (`apostle-promotion-by-role`, `war-economy-2`, …); the gene *on* means
  enabling it.
- `Kind::HostOnly` — shipped by the Civilization VI seat but reading host
  state a native board does not have (`land-grab`, `explore-commit`,
  `bank-envoys`, `fog-land-capacity`, …): inert headless, so **never
  screened** — screening them would measure noise and report it as noise.
  Pricing the deployment bundle in the host regime is a different
  instrument (`civvis_orders --without`, the ladder). Every one of them ships
  **on** in every live seat — `enable_live_bridge_universe` turns on every
  `live()` gene and the ledger never withholds an unscreened row — so
  `genes.py list` prints a host-only row `on(live)` and `--with` refuses one
  as already shipping.

A gene added to the registry reaches the genome, the ledger, the ranking and
the manifest without touching any of them: `tools/genes.py` is the one
Python reader, and `gene_screen.rs`'s
`the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables` holds
the Rust and Python readings of the registry to one answer.

**Keep the existing order.** Never move an existing row. Add a new row at the
end of the tail `// ---- append: a-b ----` range that contains the tag's first
letter, which gives concurrent gene PRs separate merge points. A new row under
an earlier marker shifts the rows filed below it by one, and that is harmless:
genome bits are read against the gene list in a run's own header, and
`gene_screen` refuses to merge two runs whose lists differ, so a bit's meaning
is pinned to its run rather than to this table. The append point test
constructs and merges those synthetic row additions; a same-range pair remains
the intentional collision control.

Rows above the first marker, and entries in the old `toggles!` block, are held
to a ceiling by the same test. Filing above the markers puts every gene PR on
one line: over the 200 merges before 2026-11-06, 40 of 58 consecutive `genes.rs`
pairs collided, all of them on that line.

| flag | meaning |
|---|---|
| `--games N` | the batch size; `--target-games N` declares the whole screen when it is split over `--append` sessions |
| `--replay-game I` | play only zero-based index `I` from that worker's batch and write one diagnostic JSON file |
| `--replay-flip SEAT:TAG` | with `--replay-game`, toggle one independent gene on one measured seat after drawing all genomes |
| `--replay-family SEAT:TAG=on` or `=off` | with `--replay-game`, select one version or clear the whole family on one measured seat |
| `--replay-target SEAT:LANE` | with `--replay-game`, request an enabled victory or adaptive `civvis` play for one measured seat |
| `--genes a,b,c` | screen only these; the rest are held at the deployment default. This is the single-gene run that confirms a flag |
| `--p-on`, `--p-default-on` | the draw: ¼ and 0.75 by default (a default-off gene turns on one time in four, a default-on gene turns off one time in four), both strictly inside (0, 1) so every gene keeps both arms |
| `--victories a,b,…` | **all six, and a batch that changes them is a probe.** The lanes decide which genes can act at all |
| `--table-mix cpl:N,standard:N` | deal each game the ten-seat CPL table or the standard one from its seed, in these shares (*Two tables*, above). Still the standard shape. Refuses any flag that would change the standard table |
| `--stock-civs` | stop shuffling every seat's civilization per map (a probe); stock seating is a FIXED civ per seat, and on the first 250-pair run seats 0 and 2 won twice as often as seat 3 whoever sat there |
| `--players`, `--width`, `--height`, `--city-states`, `--speed`, `--map`, `--turns` | probe legs; the ledger refuses a batch that moved one |

### Replaying one game

The seat draw depends on the worker's starting seed and the game's index.
Starting a new one-game batch at the map seed can change all six genomes.
Use the original build, worker header, and setup flags. For concatenated
files, find the header for the row's worker by checking that
`start_seed + game == seed`. Read `game` directly from the row. Workers can
finish games out of order.

For example, to inspect game 417 from a 625-game worker starting at 91000000,
run the following command with that worker's victory settings.

```sh
gene_screen --start-seed 91000000 --games 625 --replay-game 417 \
  --victory-mask cycle:none,diplomatic,diplomatic+religious \
  --journal 91000417 --out replay-417.json
```

This runs one game. The JSON document contains the original index, map seed,
batch size, header for this build, and the seat rows. The journal goes to
`replay-417.json.journal.91000417.txt`. To investigate an archived result,
first repeat it using the original logging settings. Check every seat's
civilization, assigned target, genome, victory settings and outcome against
the archive. Timings can vary. If adding a journal changes any other field,
report the discrepancy before drawing conclusions from that journal.

Replays use a new file and carry the kind `gene_screen_replay`. They cannot
be appended to a tournament or read as additional games by `--analyze`.

### Test one strategy setting on the same draw

First verify an unmodified replay against the original worker. Repeat its
command with a fresh output path and, for example,
`--replay-flip 2:science-drive-leads-beside-the-lane`. The zero-based seat is
the `seat` on the original row. The tool draws the same genomes, then toggles
only that seat's selected bit. A pinned field seat, a rival chair and a gene
in a version family are refused. The original priors stay in the header.
The new document has kind `gene_screen_replay_flip` and records the seat,
tag and both Boolean values under `flip`. Its rows contain the genomes played.

Check that the two sets of assignments differ in exactly that bit. The
opponents can respond differently as play unfolds. For a paired estimate,
choose games by their starting conditions before looking at results, orient
each pair by the recorded on and off values, and count the game once. Keep
both files out of the ledger.

### Test one version of a strategy on the same draw

Pick a measured seat and reproduce the original game first. Keep the worker's
flags and use a fresh output path for each replay. Use only one of
`--replay-family`, `--replay-flip` and `--replay-target` per replay.

For example, `--replay-family 2:campus-claims-the-free-slot-2=on` selects
version two on seat 2 and turns off its siblings. Using `=off` clears
the **entire family** on that seat, including the original version.
The edit happens after drawing every genome. It leaves the other seats,
the original draw probabilities and all unrelated bits alone.

The diagnostic document has kind `gene_screen_replay_family`. Its `family`
object lists the seat, requested tag, Boolean `enabled`, all `members`,
and the active tag `before` and `after`. A null tag means no version was
active. To compare version two with no version, use one of those two
states on each side. A draw that began with version one requires two edited
replays for that comparison. Selecting the current state makes a useful
control. Keep these documents separate from screen rows.

### Test one requested victory on the same draw

Keep the original batch flags, including its target mix. Changing that mix
can also change the draw probabilities for expensive genes. First reproduce
the original game. Then pass `--replay-target 2:science` with a fresh output
path to ask seat 2 to pursue Science, or use `2:civvis` to let that seat choose.
Use the zero-based seat on the row. Only measured seats can change. A named
victory must be open under this seed's mask. A request matching the original
is useful as a control. Test gene flips in separate replays.

The diagnostic document has kind `gene_screen_replay_target`. Its `target`
records the seat and the canonical requests `before` and `after`. The header
keeps the batch mix and priors. Check that every genome, civilization and
victory mask matches the original and that only the selected row can have a
different `player_target`. Count each paired map once, even if several seats
change their play in response. Keep these diagnostics out of the ledger.

### Compare flipped seats with a tournament archive

Choose one gene, the full list of games and one measured seat per game from
their starting conditions. Record the selection before examining results.
After checking unmodified replays against the archive, use the original
worker rows as controls. Only the changed arm needs another simulation for
each remaining game.

```sh
python3 tools/gene_replay_pairs.py --original batch.jsonl.gz flips/*.json
```

The command accepts concatenated workers in completion order. Each worker
must have its own header, independent draws, all seats recorded and a batch
size matching its seed range. A rotating rival is allowed. To use a separate
worker file or an unmodified replay, repeat `--original`. Keep the original
flags and build stamp. The tool matches the complete worker header including
the binary digest, then checks every seat's civilization, target, difficulty,
victory settings and genome. A second flip on the same seed, a missing seat
or another assignment change stops the comparison.

Continuous tournament archives interleave workers. Each row's seed minus
its game index identifies the worker, even when several headers arrive
before the first game. Overlapping worker ranges in one file are rejected.

Pass `--plan plan.json` to check every flip against a saved selection such
as `{"gene":"science-drive-leads-beside-the-lane","seats":[[91000417,2]]}`.
Each entry gives a map seed and zero-based seat. This also catches missing
files when a wildcard matches only part of the plan.

To plan a balanced comparison from a worker archive, pick the target,
quota and sampling label before reading outcomes. For example, to ask
whether Great Person cards help seats assigned Culture, run

```sh
python3 tools/gene_replay_plan.py --original workers.jsonl.gz \
  --gene culture-deck-seats-the-great-person-cards --target culture \
  --per-cell 30 --salt culture-1 > plan.json
```

With six seats and three victory masks, this selects 540 different maps.
Each seat number contributes 30 maps under each mask. Omit `--target`
to include every measured target. Require other settings on the same seat
with `--requires a,b --requires c` for (a or b) and c. The flipped gene
cannot be a prerequisite. The planner reads assignments and leaves all
game results out of the selection.

Each candidate gets the SHA-256 of the UTF-8 text `salt|seed|seat` using
decimal numbers. The lowest hashes fill each quota, with at most one
seat per map. A short cell can claim a shared map if another eligible map
can replace it. An impossible quota fails. This sample gives every cell
equal weight, so its average can differ from the entire tournament.

For each `[seed, seat]` in `seats`, find the entry in `workers` with
`start_seed <= seed < start_seed + games`. Keep that worker's binary,
settings, `--start-seed` and `--games`. Use `seed - start_seed` for
`--replay-game` and `seat:TAG` for `--replay-flip`. Then pass the plan,
originals and completed flips to the comparison tool. It checks the saved
digest against the screen settings and the original assignments of **all**
seats on the selected maps.

Each game contributes one on-minus-off difference for the selected seat,
whichever value it drew first. The two-sided exact McNemar test counts games that
changed from loss to win and from win to loss. Score share is in percentage
points and game length in turns, with paired standard errors across games.
The report describes the selected draws. Choosing replays from surprising
outcomes can bias the estimate. The tool leaves the archive untouched and
does not compare timings from runs at different loads.

## Versioning a gene: `war-economy-2` beside `war-economy`

*"For testing improvements to a gene we can use a versioning system … we would
want to test both independently and make sure improvements actually improve
the gene performance."* — operator, 2026-08-23.

An improvement to a gene is a **new gene**, screened under exactly the rules
above; nothing about it is special except that the screen and the ledger know
it belongs to a family.

**The recipe.** To improve `war-economy`:

1. Give the improvement its own flag on `AdvancedAi` (`war_economy_2`), its
   own `enable_war_economy_2` / `disable_war_economy_2` toggles in
   `treatment_flags.rs`, and its own code path — a second implementation of the
   behaviour, not a patch to the first. The original's code and tag stay as
   they are; it is version one.
2. Add the row to the registry (`src/ai/advanced/genes.rs`, the same kind as
   the original — usually `Kind::OptIn`) with the tag **`war-economy-2`**. That suffix is the
   whole declaration: a tag `<base>-<n>` with `n ≥ 2` whose `<base>` is itself
   a gene is that gene's version `n`. (`search-cadence-20` is not a version of
   anything; `war-economy-1` is not used — the original keeps its name and
   its history.) `gene_screen --list` shows the family.
3. Run the standard screen — there is no separate testing regime for
   versions (operator, 2026-08-23: *"don't have a separate testing regime for
   the versions. we should simply test them too in our large batch runs"*).
   **A seat plays at most one version of a family**: the family is drawn as
   one level — off, or exactly one version — on with the family's
   probability (`P_DEFAULT_ON` if any version ships on, else `P_ON`), and
   within it **the best version takes 60% and the other versions split the
   remaining 40% evenly** (`BEST_VERSION_SHARE`; the best is the family
   **head** — the priced version with the highest tracked wins, ties to the
   higher version; with nothing priced, the version the ledger ships —
   *"a 60% chance of using the top version of the gene and a 40% chance of
   using a different gene version (randomly pick among the rest)"*; a family
   with one drawable version plays that version). Every version keeps being
   drawn on every screen, so a challenger that overtakes the head on the
   pooled record takes the 60% — and ships — from the next `genes.py write`. So `war-economy` and
   `war-economy-2` are never on the same
   seat, each is priced against the same "off", the two are priced against
   each other, and the batch mostly plays what would ship. ⚠ A version named
   alone in `--genes` while a sibling ships on is refused: the held-on
   sibling would force it off and its row would read +0.0 — name the family.
4. Read the **family table** under the main table (and `families` in the
   `--json` summary): one cell per level — `off`, `war-economy`,
   `war-economy-2` — with seats, win and share, and a contrast for every
   version against `off` and for every version against the one before it,
   clustered by game like everything else. **An improvement improved when its
   "against the version before it" contrast is positive on the win axis and
   it also beats `off`.** Every version also has its own row in the main
   table and its own row in the ledger, read by the same rule as any gene.
5. **A family the batch rule turns on ships its head.** Every version is
   judged by the batch rule (*The gene ledger* below) on its own row. A
   family with at least one version on ships **exactly one** version: the
   family head — the priced version with the highest tracked wins (the
   ledger's pooled *Diff* over every screen that priced it; ties to the higher
   version) — when the rule turns the head on, else the best version by
   tracked wins among those the rule turns on. `genes.py write` records that
   version in `deployment_genome`, the generated `DEPLOYMENT_GENOME` and the
   *Default* column, saying on stderr when the head is not what ships
   (operator, 2026-08-23: *"always use the best version for our real games,
   whatever the best version is"*; 2026-08-25: *"our highest performing
   version should be shown in the table and should be the gene default, if
   the gene does default on"*). `docs/gene_ledger.json` keeps every family's
   rule-on versions, head, shipped version and each version's tracked wins
   under `rules.family_heads`. Every version keeps being priced on its own
   row. `GENE_HEURISTIC_RANKING.md` names the head, and beside it how many
   versions the code holds, in its *Best version | Total versions* column
   (operator, 2026-08-26: *"best version | total versions ... 2 | 3 then
   (3 versions, best is #2)"*) — `1` is the original, so a gene with no
   versions reads `1 | 1`, and the pair is the same on every row of the
   family. The cell writes that pipe escaped (`2 \| 3`) because an unescaped
   one would split the row into an extra column. A versioned row's
   *Total (on)* / *Total (off)* cells show the
   best two versions' rates side by side — each version's *on* is the seats
   that played that version; every other seat is its *off*.
6. **At most three versions at a time** (`MAX_VERSIONS`, operator,
   2026-08-25). A family is the head plus at most two challengers still being
   priced. Before a fourth version is added, the **third-best by tracked
   wins** leaves the code — a cull PR like any other (row, toggles, code
   path; its rows in past screens stay as played) — and only then does the
   new `<base>-<n>` land, with the next unused number. `python3
   tools/genes.py versions` prints every family ranked, and `versions --add
   <base>` names the version to drop and exits 1 while the family is full;
   the ledger tool and a `gene_screen` test refuse a registry with a larger
   family.

Two consequences worth stating. A version that does not beat the original
head to head is not an improvement however well it does against `off`, and
the family table says so in one line. And the code is the contract: since the
screen never seats two versions together and the ledger never ships two, an
`enable_war_economy_2` that left `war_economy` on would only ever matter to a
hand-built seat — but write it so the newer version's enable turns the older
one off anyway, so a hand-built seat cannot play both.

## ⚠⚠ A batch publish kills every open gene PR, silently (2026-09-09)

A publish rewrites `docs/gene_ledger.json`, `GENE_HEURISTIC_RANKING.md`,
`docs/GENE_RANKING_EVIDENCE.md`, `docs/EVAL_STATUS.md`, `docs/eval_manifest.json`
and the `BATCH_COLUMNS` table inside `src/ai/advanced/genes.rs`. **Every open PR
that touches a gene touches those same files**, so every publish conflicts with
all of them at once.

That alone would be routine. What makes it a trap is the interaction:

1. the gene PR goes ready and arms auto-merge;
2. a batch publishes before it merges;
3. the PR turns `CONFLICTING` — **and a conflicting PR gets no CI runs**;
4. so the armed auto-merge has no green checks to act on, and never will.

The PR then reads as healthy — auto-merge armed, no failing check, nothing
obviously wrong — while being permanently stopped. Two were found in exactly that
state on 2026-09-09, #3258 and #3259, eleven hours after their last push, with
their authors' sessions gone. Nothing in the tooling reports it; the only symptom
is a PR that never merges.

**The window is hours, not days.** Publishes on 2026-09-09 landed 1, 12, 17 and 24
hours apart — four in one day. A gene PR that sits ready overnight will be caught.

### What to do

- **Merge gene PRs promptly once green.** The cost of waiting is not a stale
  branch, it is a dead one.
- **When resolving, regenerate — never hand-merge.** Five of the six conflicting
  files are generated, and so is the conflicting region of `genes.rs`. Take the
  newer side and run `tools/genes.py write` and `tools/eval_manifest.py --write`.
- **Expect `overwrite-guard` to fail and answer it honestly.** The regeneration
  rewrites lines the publish added, so it wants `Supersedes: #<publish>`. Before
  declaring it, check the regeneration *preserved* that publish rather than
  reverting it: compare `BATCH_COLUMNS` against the newer side for a few tags, and
  compare `rules.hysteresis_held`. The declaration is cheap; being entitled to it
  is not.
- **⛔ Re-check the PR's premise against the new batch before shipping.** This is
  the important one, and the reason a mechanical resolution is dangerous. Fixing a
  conflict makes a PR mergeable; it says nothing about whether its reasoning still
  holds. #3258 culled "four war genes the ranking condemns" — after #3330's
  3,173-game batch, three of the four read positive on the newest column and
  `naval-recon-2` had climbed 94 places to P(>0) = 51.3%. Resolved mechanically, it
  would have deleted working code under an all-green checklist.

### 🔴 It recurred on 2026-09-11, and the consequence was worse

This section was written on 2026-09-09 and left in a draft PR. It therefore
protected nobody, and #3258 sat **ready with auto-merge still armed** for two
more days. Re-checked on 09-11 against the ranking of that day:

| gene | #3258's reading (09-09) | 09-11 on `main` |
| --- | --- | --- |
| `requisitions` | rank 265, P(>0) 0.6%, Diff −1.36 | rank **286**, Diff **−1.95%** |
| `peace-when-the-war-does-not-pay` | rank 259, P(>0) 2.0%, Diff −0.94 | rank **69**, P(>0) **81.4%**, Diff **+0.34%**, **ships on** |
| `coalition-before-war-2` | rank 251, Diff −0.71 | rank **206**, P(>0) 36.5% |
| `naval-recon-2` | rank 255, Diff −0.81 | rank **175**, P(>0) **47.3%** |

One of the four has crossed from the bottom of the table to **rank 69 and
deployed**, on 37,552 on-seats. The PR deletes its field, its constant, its
clause in the peace desk, its toggles, its registry row and its test. Had its
conflict been resolved mechanically at any point in those two days, the armed
auto-merge would have removed a gene the ledger currently says helps.

⭐ **So the lesson is one turn stronger than the section above states.** The
premise re-check is not merely advisable before shipping — a gene PR left ready
and armed carries the risk on its own, with no further action by anyone. If a
gene PR cannot be merged today, **take it out of ready** rather than leaving a
stale premise armed against a ranking that moves four times a day.

## Left early, scored from the board

For an initial comparison of two openings, keep the usual turn limit and
add `--trace --stop-at 125` to each sequential `gene_screen` run. Use
the same maps and settings and change only the rule under test. The AI
still plans for the full game. Each unfinished game stops after recording
the board at the start of turn 125. Games won earlier retain their result.
Use a separate output file for each version.

```sh
python3 tools/score_games.py candidate.jsonl --against baseline.jsonl
```

The score is an estimated chance of winning, expressed as a percentage.
The reported gain is the mean difference in percentage points over paired
maps. The ± figure is one standard error across those maps. It omits
model error. At least 30 seeds with matching starting land must be shared.
Use `--turn 125` to compare a full run with one stopped at 125. The
ordinary `--analyze` command refuses stopped batches.

| Field with one measured seat | Default turn | Other fitted turn |
|---|---:|---:|
| King or Emperor duel, Domination target, one RHAI 5 rival | 125 | 150 |
| Deity, six players, five RHAI 5 rivals | 150 | 125 |

The logistic models in `tools/score_games.json` compare the seat's economy,
army and progress with its rivals. A seat with no cities scores zero. On
split samples the estimated effect of an opening in duels missed its win
effect by roughly 1–2 points. For changes to when armies attack, the miss
was 4–7 points. In six-player tests it was about 4 points at turn 125 and
2 points at turn 150. More maps reduce sampling noise but cannot reveal a
late decision that has yet to happen.

Confirm gains in whole games. Use whole games from the start for changes
to the endgame or the timing of a war. See [Surrogate endpoints](SURROGATE_ENDPOINT.md)
for other limits of early measures. To estimate fresh weights from complete
traced games of one field, run
`python3 tools/score_games.py --fit --turn 125 full.jsonl`. Check them
on separate versions and maps before replacing any weights.

## Cost

The same run prices the runtime cost of every gene without adding a timer to
any heuristic and without replaying a game. A game's timing is regressed on
how many of its major seats had each gene on (with an intercept for
machine-load drift and HC1 robust errors), so the coefficient is the cost of
enabling the gene for **one major seat**:

- **compute cost** is the percent change in seconds per completed turn —
  whether each simulated turn itself became dearer;
- **time cost** is the percent change in whole-game seconds — the
  throughput an operator pays, including a gene that ends games earlier or
  later.

Positive is slower. Old rows with absent timings produce an unknown cost rather
than a false zero.

**Which seconds.** A row carries the game's wall seconds (`secs`) and, since
2026-11-22, the CPU seconds its own thread spent on it (`cpu_secs`). The fit
reads CPU seconds when every timed game in the file carries them, and wall
seconds for the whole file otherwise, never a mixture; the analysis JSON says
which as `cost_clock` (`cpu` or `wall`). Wall seconds count the time a worker
stood stopped: a tournament that shares its host is paused by the scheduler's
governor, which stops whole workers, so one game waits minutes and its
neighbour not at all. CPU seconds do not move while a worker is stopped or
waits for a core. They still depend on which core ran the game and how fast
it was clocked, which the intercept and the robust errors absorb as before.

What a game itself costs, and where it goes, is in
`docs/SIMULATOR_PERFORMANCE.md` (2026-11-15). Two switches there play the
same games the slow way and write the same rows, so neither makes a batch a
probe:

- `--no-kept-yields` derives every city yield a seat's planning view is
  asked for, instead of keeping it between the plan's passes. It prices the
  keeping: about 5% of a game's instructions on the Deity recipe.
- `--audit-kept-yields` keeps them, derives every reused yield, citizen plan
  and luxury split again on the spot, and every yield still kept once an action
  is over. It panics with the city, the turn and that action when the two
  differ. Run a few games of it after adding a gene that writes
  the planning board without an action: such a write must call
  `Game::board_written`, and this is what shows that it does.

The batch's closing lines say which of the three ran and how many yields the
views answered from what they had kept.

**Beside a live game.** While Civilization VI plays a recorded game on the same
computer (a run's `events.jsonl` under `~/civvis-civ6-runs` grew in the last
five minutes), every batch there shares one set of places, six fewer than the
computer has cores, and each simulated game waits for one
(`src/bin/gene_screen/room.rs`). Civ VI's worker threads get a core only when
nothing else wants one: on 2026-12-26 four batches of four jobs held all 16
cores, and a filmed turn went from 90 seconds to nine minutes. The rows are the
same and `secs` does not count the wait. `CIVVIS_GAME_PLACES=0` turns it off for
a batch, and another number is the places there are.

## The rows file

The first line is a header (`kind: header`, the gene order, the screened set,
the profile, the per-gene draw probabilities, the `build` that played it and
the `batch` it was launched as); every other line is one seat:

```json
{"kind":"game","game":0,"seed":26081900,"seat":0,"genome":"0010100110…","win":true,
 "winner":0,"victory":"score","turn":250,"score":1067,"score_share":0.4496,"rank":1,
 "cities":11,"alive":true,"secs":116.3,"civ":"rome",…}
```

Interactions, subgroup tables (by civ, victory type, map), and the cost fit
above are all re-analyses of these rows. `--analyze` refuses to merge files
written at different profiles, gene orders or draws — a merged table would mix
two experiments. Files written by the paired designs (`pair` and `arm` on
their rows) still read: the two games of one seed are told apart by arm.

Beside the outcome, every row carries an end-of-game census — the religion
fields, `techs`, `military`, the war counters, and `wonders`, the wonders
standing in that seat's cities — and, since 2026-09-01, the two science-pace
reads `techs_150` and `science_end` (see *Science pace* below). Each exists because a claim about the agent
was being argued from prose instead of read out of a batch, and `--analyze`
prints a census line per family whenever the rows carry it. `wonders` is the
newest: `Game::score_parts` pays 15 points a wonder, the densest line of the
tally that decides three quarters of these games, so a seat's wonder count is
both the actuation question ("does it build one at all") and a mechanism
behind its score share. ⚠ Read it as a census, never as a lever — within one
arm wonders track score share, and so do cities, and wonders track cities;
only the on−off contrast says which way the causation runs
(`docs/eval/2026-08-24-the-wonder-lane-is-already-open-in-both-regimes.md`).

### Comparing a recorded quantity

Use the worker rows to check how a strategy affects a measured outcome.
For example, compare technology counts among seats assigned Score with
Diplomatic victory disabled.

```sh
python3 tools/gene_quantity_contrast.py rows.jsonl --metric techs \
  --genes science-drive-leads-beside-the-lane --target score --mask diplomatic
python3 tools/gene_quantity_contrast.py rows.jsonl --metric win --self-test
```

Some switches only matter alongside another strategy. To compare their
effects, name one unversioned gene and the prerequisites it needs. For
example, test the early Science lead on seats assigned Score with either
Science drive version and the response to a rival launch.

```sh
python3 tools/gene_quantity_contrast.py rows.jsonl --metric win --self-test \
  --genes science-drive-leads-beside-the-lane --target score \
  --requires science-drive-answers-the-launch \
  --requires science-victory-drive,science-victory-drive-2
```

Each `--requires` group needs at least one enabled tag on the same seat.
The report compares the gene's effect among seats meeting every group
with its effect among the remaining seats. The interaction subtracts
the second difference from the first. Its error combines contributions
from the same game before squaring, since seats share opponents and a map.
An absent arm gives no comparison. A binary cell with a single outcome
leaves the interaction error unresolved. Use independent draws and choose
the conditions before reading outcomes. An enabled switch may never fire.

For independent draws the difference is the mean with the gene enabled
minus the mean with it disabled, in the original units. Standard errors
group seats by game. For wins, `--self-test` also prints percentage points
to compare with `win_delta_pp` and `win_se_pp` in the screen report.
With fewer than 12 seats or fewer than two games, the error is unresolved (`inf`).
The older foldover design retains its matched estimator.

`--target` reads the original assignment, including `civvis` for an adaptive
seat. `--mask` selects the actual disabled conditions (`none`, `diplomatic`
or `diplomatic+religious` in the standard rotation). Both filters are
optional. Avoid selecting by eventual winner. A longer game can itself
raise final technology counts. Check the speed-adjusted `techs_150` as
well. It uses the final count if the game ended before that mark. Confirm
subgroup findings on fresh seeds before changing deployment.

### Checking deployment choices on fresh games

Save the gene ledger immediately before a deployment update and the ledger
that contains it. Choose the evaluation batch before reading its results.
Use the complete frozen rows from the next independent tournament, including
all seats. For a squash merge whose revision is in `UPDATE`, run

```sh
git show "$UPDATE^:docs/gene_ledger.json" > before.json
git show "$UPDATE:docs/gene_ledger.json" > after.json
python3 tools/gene_deployment_holdout.py --before before.json --after after.json \
    rows-deadline-cutoff.jsonl > holdout.json
```

The reader also accepts multiple worker files and gzip. It uses the
continuous scheduler's increasing seed reservations. Each evaluation range
must begin beyond the training windows recorded in both ledgers, including
the unused end of a partial batch. Supply the full archive. A seed check
alone cannot detect selection based on results or prove that a setting was
chosen without looking at the evaluation data.

Each changed setting gets one vote. A version switch counts once. Its
control is the previous version, and a choice of no version means every
member of the family was off. Other versions belong to neither group.
Each comparison needs both choices to be possible and observed in at least
two distinct games each.

Read `average.win_pp.change` as the average change in win percentage points
per choice, new minus old. `share_pp` uses score share. `turns` and
`cpu_ms_per_turn` describe the game containing each draw. CPU is omitted
if any game lacks a positive CPU measurement. Errors combine all seats
and decisions within a map before counting independent maps. The 95%
intervals are normal approximations and are omitted at zero estimated
variance. Treat small samples and individual rows as exploratory.

This measures the marginal direction of the changes among randomized
profiles. Adding the effects cannot predict the performance of the complete
deployment. Test that separately on matched maps with fixed opponents.

### Checking a repair on the same maps

For a change to the implementation of an existing tag, build the two
revisions in separate clean worktrees. From each worktree, run this
command with the same tag and a fresh block of seeds. Save the files as
`before.jsonl` and `after.jsonl`.

```sh
cargo run --locked --profile ci --features developer-tools --bin gene_screen -- \
  --genes refusals-alone-reopen-the-turn --p-on 0.5 --p-default-on 0.5 \
  --start-seed 812130000 --games 96 --jobs 2 --out rows.jsonl
python3 tools/gene_revision.py before.jsonl after.jsonl
python3 tools/gene_revision.py before.jsonl after.jsonl --metric science --at-turn 100
```

Use one complete, independent, all-seat batch per file. Gzip files with
the `.gz` suffix work too. The tool checks the registry, setup, background
genome, assignments and seat draws. It rejects a game that changed when
all its seats had the tag off. For a separate control, rerun each build
with `--deployment-genome` in place of the gene and probability arguments,
after checking that the deployment genome leaves the tag off.

```sh
python3 tools/gene_revision.py before-off.jsonl after-off.jsonl --expect-identical
```

Within each map, the estimate subtracts the mean of disabled seats from
the mean of enabled seats. A map with `k` enabled seats among `n` has weight
`k × (n − k) / n`, the within-map variance sum of the switch. The paired
standard error uses the change on each map and treats maps as independent.
Wins use percentage points. Other measurements keep their original units.
A checkpoint needs a reading for every seat on both builds. Games that
ended early may be missing, and the tool counts those omissions.

An opponent's changed play also affects the seats with the gene off.
Read the change as the competitive advantage in this field. Unchanged
records leave open whether the decision ever came up. Use the regular
screen on fresh seeds to test generalization, and the family table to
compare separately registered versions.

## Per-civilization effects — `--by-civ <tag>`

`--analyze … --by-civ war-economy` prints one gene's contrast split by the
civilization the seat played, clustered like everything else. This is the
subgroup the marginal table averages away: a flag can be worth nothing on
average and still be a real strategy for one civilization — or the reverse. It
is a subgroup scan with its own family-wise bar printed in the header; treat a
flag as where to point a run, not a finding.

## Interactions

```sh
target/ci/gene_screen --analyze screen.jsonl --interactions --top 20
```

With independent draws every two-factor product is, in expectation,
uncorrelated with every main effect and every other product, so each `γᵢⱼ` is
estimated marginally from the same seats — the regression of the centred
outcome on the centred product `zᵢzⱼ`, clustered by game. The printed figure
is **how much more one gene is worth when the other is on** (`4γ`). A hundred
genes have 4,950 terms and no affordable run fits them jointly.

⚠ The headline is a **count against an expectation**, not the top rows. 4,950
tests throw ~225 flags at |z| ≥ 2 with nothing whatever going on, and the tool
prints that expectation beside the count. The first runs read *indistinguishable
from noise*, and no pairwise coupling among the repairs has been visible at any
size run so far. Interactions are far noisier than main effects from the same
run; read the multiplicity bar.

## ⚠⚠ THE WIN COLUMN CANNOT BE READ AT EMPEROR (2026-09-11)

An Emperor seat wins **5.6%** of the time (360 seats, deployment shape). A
Prince seat wins **16.7%**. That difference decides what a run can measure,
and it is the reason a day of Emperor experiments can produce six "wins did
not move" lines that are not findings at all.

Seats **per arm** needed to detect a *relative* win-rate gain at 80% power:

| base win rate | +10% | +25% | +50% |
|---|---:|---:|---:|
| Emperor, 5.6% | 26,400 | **4,230** | 1,060 |
| Prince, 16.7% | 7,800 | **1,250** | 310 |

The ledger's standard screens run **10,000–19,000 seats per arm**, which is why
they work — and they run at **Prince**.

A 40-game Emperor probe gives 57–187 seats per arm. To detect a 25% relative
improvement it is **23–74× short**. `--analyze` says so itself, in the
`resolution:` line:

    120 seats -> resolves a win Δ of ±15.4 pp
    360 seats -> resolves a win Δ of ±6.6 pp

⭐ **Read that against a base rate of 5.6% with a floor of 0%.** The
resolution is wider than the entire range the statistic can occupy. A run like
that is not measuring a small effect badly; it is not measuring at all.

### What to read instead

1. **The mechanism the gene is about.** It is the same seats and far better
   resolved. Worked examples from 2026-09-11: `first-research-building-reserve`
   moved buildings per city +11% then +21% and techs-at-end +3.76 (z +2.97)
   over 360 seats whose win column said nothing; `army-target-weighs-enemy`
   left the military ratio *lower* than baseline; `lane-votes-its-favor` moved
   own Diplomatic Victory Points 12.0 → 11.0. Each of those is a real answer
   from a run whose win Δ was noise.
2. **Score share.** `--analyze` resolves it to ±1.85–3.93 pp on the same runs —
   three to four times tighter than the win Δ, because every seat contributes a
   continuous number instead of a rare event.
3. **The endings census** (`what a denial gene has to reduce`) for which lane
   is ending the games.

### What NOT to conclude

⚠ **"Wins did not move at Emperor" is not evidence that a gene is useless.** It
is usually evidence that nothing was measured. Say which of the two you have.

⚠ And the converse: a well-powered **Prince** win number is real evidence about
**Prince**. It is not evidence about the rung the ladder plays, where the field
is handicapped and the seat is not — see `handicap` above and
`tools/civ6_trajectory_fidelity.py`.

## Instrumentation: how a game was lost, not only that it was

Every row also carries `founded_religion`, `foreign_faith_cities` (our own
cities flying somebody else's faith at the end), `faith` still banked,
`inquisition` (whether the Inquisitor gate was ever unlocked), `techs`,
`military`, and the raid counters (`raid_wars`, captures, `pillages`). The
table prints a **religion census** from them, because conversion decided two
thirds of games on the Pangaea instrument (28% at the screen's shape) and the
rows could not say one thing about how the losing seat stood in that race.

## ⭐ The unit ledger and who ordered the dead (2026-11-12)

The rows carried a city ledger (`cities_taken`, `cities_lost`) and nothing
for the army, because the engine kept no per-player loss counter. It does
now: `Game::combat_ledger` (`src/game/combat_ledger.rs`) counts each unit at
the line that removes it in combat — a melee or ranged kill either way, a
city, encampment or district strike, an air strike or interception, the
garrison of a taken encampment or city, a civilian captured or destroyed, a
nuclear blast. Religious units, elimination, maintenance, fallout, disasters,
loyalty flips, merges and disbands are not combat and are not counted. Every
row carries the measured seat's ledger at the end of the game:

| field | what |
|---|---|
| `units_killed` | enemy military units this seat's units, cities and districts removed |
| `units_lost` | this seat's military units an enemy removed |
| `units_lost_to_majors` | of `units_lost`, struck by a major civilization |
| `units_lost_to_city_states` | of `units_lost`, struck by a city-state |
| `units_lost_to_barbarians` | of `units_lost`, struck by the barbarian seat (the Free Cities' are in none of the three) |
| `civilians_lost` | this seat's civilian and support units captured or destroyed |
| `last_orders` | this seat's military units that died, by the step that last moved, held or struck with them: `{"coordinated": [within, beyond], …}`, where `within` ended its last turn within two tiles of a visible hostile; only steps that saw a death are written |
| `claim_crossings` | this seat's orders that crossed another claim on the unit, `{"siege_taker:immediate_kills": [crossed, deliberate, refused], …}`: the claim that owned the unit (`ai/advanced/unit_owner.rs`) and the step that ordered it anyway; `deliberate` are the crossings the code makes on purpose, `refused` the ones `one-owner-per-unit` stopped |
| `unit_turns`, `unordered_unit_turns` | this seat's military units counted at the end of each of its turns, and those no step ordered that turn |

Every one is absent from a row written before it, and `None` when read, so a
reader tells "not recorded" from "lost none". `--trace` writes the first five
at each mark. `--analyze` prints a **unit ledger** table — the on−off Δ of
`cities_taken`, `cities_lost`, `units_killed` and `units_lost`, then
`units_lost_to_majors`, `units_lost_to_barbarians` and `civilians_lost`, then
the cities held at two marks and what they had built by the second — and the
`--json` summary carries them all under each gene's `unit_ledger`.

**The cities held** (2026-12-23). `cities_60` and `cities_150` are the seat's
cities at the start of the turns equivalent to Standard turns 60 and 150:
**Online turns 39 and 99**, the marks `cities_60` and `techs_150` are read at;
a game that ended before a mark records its final count. Nine cities by turn
100 is the lead that goes with the most wins at Deity, and the reports carried
no gene's effect on cities, so whether adding them wins could not be asked.
Over 134,484 seats of 2026-12-11, 27 genes moved `cities_60` by more than four
standard errors and 39 the final count.

**What they built** (2026-12-24). `districts_150` and `production_150` are the
seat's finished districts, City Centers and wonders not counted, and its
Production a turn at the second of those marks. Twelve districts by turn 100
goes with more Deity wins than nine cities do, and at the same number of cities
the games that held more made a third more Production.

`last_orders` comes from the agent (`src/ai/advanced/last_orders.rs`): a
pre-pass of the unit pass is followed by one line that credits the orders it
applied, and each branch of the per-unit ladder names itself with one line.
`other` is an order no step named and `unordered` a unit nobody ordered; the
share of `other` is the part of the census still to be named.
`claim_crossings` reads every existing claim on a unit (a siege's taker and
members, a Settler's or Builder's guard, the battle plan, a unit out to heal,
the amphibious crossing, the centre keeper and four smaller ones) in one
fixed precedence and counts each order a step gave a unit another claim
owned; the opt-in gene `one-owner-per-unit` refuses those orders. A unit the seat
disbands or merges is not a death; one removed by maintenance or fallout is
counted as one. Neither instrument changes a decision: the frozen anchor
(`advanced_v1_plays_the_same_game_it_always_did`) is unchanged.

## ⭐ The edge ledger: how far apart each blow's two sides stood (2026-11-13)

`Game::combat_ledger` also books every unit-on-unit blow on both seats by
**base gap** (the ruleset's attack strength, Bombard else Ranged else Combat,
minus the target's Combat strength) and **total gap** (the strengths the blow
was resolved with), split by the other seat's side, with the rival majors'
mean base gap by turn bucket. Every row carries the seat's ledger as `edge`
and, at Online-equivalent turns 50, 100 and 150, an `edge_marks` entry: its
land army, the share with an unlocked upgrade (also with the material in
stock, also one `Game::unit_gold_upgrade_offer` would take), the Combat it
would gain, its treasury and income, and the Combat of the rival majors' land
units in its sight. `--analyze` prints the tables pooled over the measured
rows, the metric list `tools/civ6_edge_ledger.py --metrics` prints for a live
lane, and the on−off Δ of seven blow counts (`edge_ledger` in the `--json`
summary). Observation only; the frozen anchor is unchanged. Definitions, the
live lanes and the lane recipes' numbers: [EDGE_LEDGER.md](EDGE_LEDGER.md).

## ⭐ Chairs that fight like the host: `--rival-host-tactics` (2026-11-12)

The rival chairs are this repository's own AI, and it does not fight like the
live host: over 116 live Deity games the host struck one of ours on a quarter
of the turns it had one in reach (43% when it need not move, 11% when it
must), took the unit in front of it, and did not retreat when wounded
(`docs/HOST_ENEMY_MODEL.md`). A defence or tactics gene read against chairs
that strike far more often is read against an opponent nobody meets live.

```bash
gene_screen --players 4 --width 60 --height 38 --city-states 6 --map pangaea \
  --difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 3 \
  --rival-rung -2 --rival-pace --target-mix domination \
  --rival-host-tactics --genes <tag> --games N --start-seed S --out rows.jsonl
```

- **`--rival-host-tactics`** wraps every rival chair in
  `civvis::host_tactics::HostTacticsSeat` with the switch on. The chair's AI
  may neither strike a measured seat's unit with one of its land fighters
  within 8 tiles of that seat nor move it; the harness plays that unit's turn
  from draws hashed from the game seed: a strike at the fitted rate
  (`host_enemy::strike_probability` on the fit's open-ground features, over the
  share of open-ground reach that was exact) on a target drawn on the fitted
  weights, else a step toward the measured seat
  (`host_enemy::advance_probability`, over the share that had a tile to close
  to), a step away (the live majors' rate), or nothing. The header records `rival_host_tactics: true` and `--analyze`
  refuses to merge it with files played without the switch.
- **`--chair-tactics-census`** wraps the chairs with the switch off: nothing
  they do changes, and each measured row gets `chair_tactics`, the table
  `tools/fit_host_enemy.py rates` prints for the live host
  (`"strike | in reach without moving": [hits, rows]`, …). With the switch on
  the rows carry it too, plus `gate: …` counts of what the switch did.
- **The siege (2026-12-16):** a measured seat's cities count as its plots
  beside its units, so a chair's unit within 8 tiles of one is governed and
  closes on it. Strikes on our cities come as the live host's assaults
  (178 live 6-player Deity games): a chair-turn with units in reach of one
  is an assault at `host_tactics::LIVE_ASSAULT` (6% with one unit in reach,
  37% with four, 57% with six or more), and in an assault each unit in reach
  strikes at `LIVE_ASSAULT_STRIKE` (melee 42% beside the city, 22% after a
  move; ranged and siege 62% and 24%), at least one. Live, 41% of the units
  in reach struck in a turn with a strike; independent draws at the
  marginal rates (`LIVE_CITY_STRIKE`: 19%, 7%, 31%, 6%) spread the blows
  and let the walls mend. The siege holds: a chair that struck a city last
  turn and still reaches it assaults at least at `LIVE_SIEGE_HOLDS` (53.5%:
  a live major struck the same city again the next turn 551 times in 1,030;
  a live capture took a median 5 strikes from 3 units over 3 of its last 5
  turns). A melee blow on a city at no hit points takes it. The rows'
  `chair_tactics` gain `gate: assault turns`, `gate: sieges held`, `gate:
  city strikes drawn`, `… landed`, `… failed` and `gate: cities taken`. Before it, the
  Deity proxy lost 0.27 cities a game against the live ladder's 1.54.
- **The siege train (2026-12-16):** a chair at war with a measured seat whose
  siege units (catapult to rocket artillery) are fewer than 11.2% of its land
  fighters puts its strongest siege unit at the front of the queue of its
  city nearest the measured seat, one at a time
  (`host_tactics::LIVE_SIEGE_SHARE`). Live, siege units were 11.2% of the
  host's at-war land fighters in reach of us (1,987 of 17,771 rows) and
  struck 24% of the blows on our cities before turn 110; the chairs' own AI
  trains siege guns only for a conquest plan, so fifteen Deity proxy games
  drew 32 blows on our cities and none from a siege unit, and a melee swing
  at a wall lands 15% on it. `chair_tactics` gains `gate: siege units`
  (governed unit-turns) and `gate: siege queued`.
- **Not made host-like:** other production and army size, war timing
  (`--rival-war-pace` is the knob for that), other strikes on cities and
  districts (allowed, from where a governed unit stands) and the cities' own
  strikes, units more than 8 tiles away, other players, and fog (the switch
  governs every unit in range, seen or not).
- Without either flag no seat is wrapped and the game is byte for byte what
  it was (the frozen anchor is unchanged). Both need `--rivals`.
- **`--rival-sieges` (2027-01-01): cities fall as often as at live Deity.** With
  `--rival-host-tactics` alone Civ VI's own AI goes to war as often as live and
  takes far fewer cities. In 26 live six-player Deity games against it a city of
  ours was taken by turn 100 in 10 (won 4 of those, and 12 of the other 16). The
  switch puts the chairs on `host_tactics::FIRAXIS_SIEGE_RATES`. To turn 100, for
  each 100 turns our seat was at war:

  | | Cities taken | Sieges begun | City-turns struck | Blows | Games with a city taken |
  |---|---:|---:|---:|---:|---:|
  | Live, 26 games | 3.65 | 8.3 | 29 | 47 | 38% |
  | Without the switch, 200 maps | 0.77 | 6.9 | 17 | 22 | 10% |
  | With it, 150 maps it was not fitted on | 2.91 | 9.6 | 34 | 52 | 30% |

  The live row rests on 14 cities: 2.0 to 6.1 is its own range. Use the switch
  for anything about defence, war or survival at Deity; a rule priced without it
  was priced against rivals that seldom take a city. It is fitted at Deity only,
  refuses a `--rival-mod` that fights as RHAI does, and `--analyze` does not
  merge its rows with others.

`victory_eval --domination-pair <tag> … --rival-host-tactics on` applies the
same switch to the domination pair's rival majors and writes `rival_tactics`
on each arm.

`src/bin/gene_screen/host_tactics_tests.rs` (ignored; `--ignored
--nocapture`) prints the chairs' table beside the live host's with the switch
off and on, and `defend-force-holds-the-city` off and on under each; the
first run is in `docs/HOST_ENEMY_MODEL.md`.

## ⭐ Science pace: `techs_150` and `science_end` (2026-09-01)

The screen prices every gene by win share, and 52% of its games end on score
at the 250-turn Online clock — a world in which research speed is invisible.
The operator's goal is a science victory at King, the live seat ends every
deep game 12–33 techs behind, and the science-pace genes
(`science-building-first`, `first-research-building-reserve`,
`science-expansion-phase`, `campus-adjacency-threshold`, the `boost-*`
family, `research-tier-premium`, `power-the-laboratory`) sat at ranks 24–193
straddling zero: the instrument could not see what they change. So every row
now carries a research-speed read beside the outcome.

**The rows.** Two fields, both `None` (and not written) in every file older
than the field, so an old file is byte for byte what it was:

| field | what |
|---|---|
| `techs_150` | techs the seat knew at the **start of the turn equivalent to Standard turn 150 on the batch's clock** — `Game::standard_duration(SCIENCE_PACE_STANDARD_TURN)`, the same `GameSpeed::scale_turns` conversion `science-expansion-phase` uses for its Standard turn 188 (~t125 Online) — so the standard screen reads it at **Online turn 99**, a Standard-speed probe at turn 150 itself. A game that ended before the mark records the seat's final count, which is what it knew then. Taken by the turn visitor of `ai::run_game_observed`; `run_game` is that loop with a visitor that does nothing |
| `science_end` | science per turn over the seat's cities at the end (`Game::city_yields`, the read `victory_eval` prints) |

`techs` (already on every row) is the end-of-game count.

**The analysis.** Per gene, `--analyze` reports the seats-on minus seats-off
Δ of each read from the **same clustered contrast the win column uses**
(`Seats::contrast`: the regression on `[1, sign]`, errors clustered by game)
— no new estimator. The JSON carries three blocks per gene, each
`{diff, se, z, n_on, n_off}` on the same arms the win column counts:
`science_pace` (`techs_150`), `techs_end` (`techs`) and `science_end`, and two
more of the same shape for the **boosted share** — `techs_boosted_share_pp`
(`techs_boosted / techs_researched`, in points) and `civics_inspired_share_pp`
(`civics_inspired / civics_adopted`) — the direct read of a boost gene, the one
that says whether its plan fired at all, which win and pace cannot (a seat
that researched nothing reads zero; a file whose rows all lack the census reads
`null`). A file whose rows lack a field reads **`null`** there, never a Δ of
zero; one row without it is enough. The printed analysis adds a `science pace` block after
the decisiveness block, sorted by |z| of `techs@150Δ`, and a `boosted share`
block after that, each only when the rows carry it.

**In a published batch** (`docs/gene_screens/*-standard-continuous-*.json`)
each of these blocks, and each reading of `unit_ledger` and `edge_ledger`, is
`{diff, se}` alone: `n_on` and `n_off` are the gene's own, on the same row, and
`z` is `diff / se`. One that differs from those is written out
(`said_once` in `tools/continuous_batch_scheduler.py`).

**The ranking.** `GENE_HEURISTIC_RANKING.md` does not display a science-pace
column. The `science_pace` JSON block and the printed analysis remain available
for targeted research assessments; neither enters the ranking sort nor the
batch rule.

**A science regime is a recipe, not a mode.** Regimes here are flags; the
retired war regime was `--victories domination,score` on four players. The
science equivalent keeps the standard six-player shape and closes every lane
but science and score:

```sh
target/ci/gene_screen --games 2400 --jobs 12 --difficulty emperor \
    --victories science,score --start-seed 26090100 --out target/science-regime.jsonl
target/ci/gene_screen --analyze target/science-regime.jsonl --json target/science-regime.json
```

⚠ A `--victories` restriction is a **probe**: `shape_of` reads it as a second
regime and `tools/genes.py` refuses it as a ledger source, exactly as the war
regime was refused. Its `science_pace` block is the reading to take from it —
a science gene's research-speed Δ in a world where the other lanes cannot end
the game early — and it never enters a default.

## History

The screen ran as a **foldover** from 2026-08-19 to 2026-08-23: games in
pairs, the second game the exact complement genome on the same map, so the
map cancelled out of every per-gene difference, plus a `prior` variant that
drew each arm independently from the ledger's verdicts. Every source the
ledger holds from that period still reads here — the rows are seats with
genomes — and the first run's lessons stand
(`docs/eval/2026-08-19-gene-screen-random-genome-factorial-screen.md`): 4p
Pangaea games are a religion race (65% conversions, median t148, which is what
ONE SCREEN answered with continents); score share carries the signal while win
rate barely moves; the interaction layer was noise. The foldover's one real
advantage was variance — it bought precision per game — and the operator chose
randomness over it so that no gene is ever measured against a structured
background.

## The gene ledger: the deployment genome follows the batch rule, under the operator's two lists

⭐ **Since 2026-08-25 every default is decided by the batch rule** (operator,
verbatim: *"if the last 3 batches all report a positive ± wins/10k, we should
default on. if exactly 2 are positive and the average of all 3 is > 7, we
should default on. if 2 or 3 report negative, we should default off. if
exactly one reports positive and the number of batches is only 1 or 2, we
should default true if the average value of the batches is > 7. if all 3 are
<-10, we should remove the gene from the gene pool. otherwise default off."*).
The batches are the ranking's three fixed reporting batches — the *Last
Batch*, *Prior Batch* and *Third Batch* columns of `GENE_HEURISTIC_RANKING.md`,
each cell the gene's ± wins per 10,000 **total** seats in that batch — read
newest first over the batches that priced the gene:

1. three batches all below −10 → the gene is **removed from the gene pool**
   (*Removing a gene*, below);
2. two or three batches negative → **off**;
3. three batches all positive → **on**;
4. three batches, exactly two positive, and their mean > 7 → **on**;
5. one or two batches, exactly one positive, and their mean > 7 → **on**;
6. two batches, both positive → **on** (all of its batches are positive);
7. otherwise **off** — a gene no batch has priced is off, and a reading of
   exactly zero is neither positive nor negative.

`tools/genes.py::batch_rule` is the rule; `src/ai/advanced/gene_ledger.rs::batch_rule`
is its twin, and `the_default_follows_the_batch_rule` re-derives every
generated default from the generated `BATCH_COLUMNS`, so the two languages
cannot disagree about what ships. Entering a batch (`python3 tools/genes.py
write --reporting-batch <analysis>.json`) re-decides every unpinned default.
The column thresholds, pooled-*Diff* veto and posterior alternatives before it
are history: the dated notes below preserve how earlier selections were made,
not a current rule. Win columns, *Diff*, posterior intervals, verdicts and
score share remain evidence beside the rule's answer.

⭐ **Above the rule, the operator's two lists.**
`tools/genes.py::OPERATOR_DEFAULT_ON` names the genes that default **on**
whatever their batch columns read, and `OPERATOR_DEFAULT_OFF` (operator,
2026-08-26) names the genes that default **off** the same way. `build_ledger`
records them as `rules.operator_default_on` / `rules.operator_default_off`,
generates them as `src/ai/advanced/genes.rs::OPERATOR_DEFAULT_ON` /
`OPERATOR_DEFAULT_OFF`, and `the_operator_pins_ship_above_the_rule` and
`the_operator_holds_stay_out_of_the_genome` hold the two languages together.
The rule's own answer for a named gene stays in `rules.batch_decisions`, so
the operator's selection is published as an override rather than dissolved
into the genome — read that field for what the rule says today, never a
comment. A pin or a hold moves a default only: neither can hold a gene the
rule removes from the pool (`genes.py write` refuses that outright), and no
gene may be named by both lists (an overlap is refused at import). The
2026-08-24 to 2026-08-25 pinned list (`OPERATOR_DEFAULT_ON`, 36 → 52 → 57 →
73 → 64 genes across five directives) was the whole selection; these two are
names above a rule that decides everything else.

⭐ **A hold is the only thing that takes a gene out of a retained selection.**
Under `operator-retained-selection` a reporting rotation carries the recorded
genome forward, so the rule reading a gene `off` does not remove it — four of
the five genes held off on 2026-08-26 read `off` and shipped anyway. Adding
the tag to `OPERATOR_DEFAULT_OFF` is what takes it out, under either policy.

⭐ **A reselection has hysteresis (operator, 2026-09-09).** A batch
publication (`python3 tools/genes.py write --reselect-deployment-defaults`,
what `continuous_batch_scheduler.py` runs) re-decides the retained genome
from each gene's completed-total-seat-weighted average over its available
readings in the three displayed batches, wins per 10,000 total seats — but
against the previous published selection, not from zero: a gene that was
**off** turns on only when that average is strictly above **+3**; a gene that
was **on** stays on unless it is strictly below **−3** (a gene that was on and
no batch priced keeps its default). #3236 turned 32 defaults off from one
batch's reading — `bounded-recovery` left with verdict Helps, P(>0) = 100%,
pooled Diff +0.53 pp and readings −14 / +45 / +10 — and 20 of them came back
under the band. "Was on" is the `deployment_genome` of the ledger `write`
reads (`--prior-ledger FILE` names an older published one); the ledger records
the list it read as `rules.prior_deployment_genome` and the genes kept on by
the band alone as `rules.hysteresis_held`, so `check` and
`tools/test_genes.py` re-derive the same answer. A family still ships exactly
one version: qualifying versions compete by that average, ties to the higher
version, so a version held on by the band alone yields to a sibling that
clears +3. `tools/genes.py::retained_deployment_genome_from_batches` is the
rule.

⭐ **A publication then passes that reselection through the evidence floor**
(`--evidence-floor`, `tools/evidence_floor.py`; operator, 2026-11-13: include
beneficial genes, exclude harmful ones, no drastic changes). Alone, the ±3
average moves about 140 defaults a batch: on the 10,000-game batch
`20261222T091925Z-4c1b` it proposed +53/−77. The floor pools the newest
200,000 games played by inverse variance and makes a proposed flip only when
the gene's effect resolves: on at z ≥ 2, off at z ≤ −2 or when a sibling at
z ≥ 2 takes its place (and, where the version on also clears, is resolved
better). Before those tests a gene with a resolved compute cost is
charged 0.25 points of win for each percent of compute. The games with
Diplomatic and Religious Victory closed (the live Level 8 kind) can hold a
flip or turn off an incumbent that reads harmful there at z ≤ −3, and over 90%
of the genome that ships today stays on. The ledger keeps every flip and its z
in `rules.retained_selection_note`.

**One floor decides** (2026-12-22). `genes.py write` can also be handed a
finished genome to keep (`--preserve-deployment-defaults`
`--retained-deployment-genome`). When its note says the evidence floor chose it,
the genome handed in is not used and `tools/evidence_floor.py` chooses here.
#8454 carried a three-report selection and undid all six flips #8451 had made
from 202,588 games twelve minutes earlier.

**A gene that only the live game acts on is not moved** (2026-12-24). Thirty-nine
variable genes are read by nothing but the live program (`civvis_orders`) or the
game's own agent. A simulated game is the same with and without them, so a batch
reads the deal of its seeds: over the 21 newest reports their win z spread by
0.97 (chance alone gives 1.00) and the other genes' by 1.61. The floor flipped
them all the same, one reading in twenty past z 2: 73 flips of 33 of these genes
in the publications of 12-01 to 12-24, 27 of them off, and each reached the
ranked games. `tools/live_only_genes.json` names them and the floor leaves them
as they ship. A person or live games decide one, and
`deploy/live-force-on.txt` or a file of `deploy/lane-force-on/` arms it.
`tools/test_live_only_genes.py` reads the list from the source again, so a new
gene of this kind has to be added and one that a simulated game comes to read has
to go. Not covered: a gene that a simulated game does read but whose condition
only the live game meets, such as `saved-work-is-seen`.

**Why twenty batches and not the three the ranking shows** (2026-12-22). A
gene's effect hardly moves with the code around it: over the 140 published
batches with a date, the true win effects of two batches agree at 0.97 a day
apart, 0.90 three days apart and 0.84 after weeks. Trained on the batches
before a cut and scored on the win effects of the six after it, 17 cuts:

| Batches pooled | Turned on (right) | Turned off (right) | Win effect found in later batches |
|---:|---:|---:|---:|
| 3, wins alone (the first form) | 75 (83%) | 44 (76%) | 60.2 pp |
| 3, wins and score share | 60 (92%) | 34 (86%) | 60.2 pp |
| 10, wins and score share | 97 (90%) | 53 (82%) | 73.2 pp |
| **20, wins and score share** | 124 (87%) | 70 (82%) | **79.9 pp** |
| 30, wins and score share | 138 (86%) | 75 (81%) | 82.0 pp |

Effects are counted from nothing selected, not from today's genome, so the last
column compares rows and is not a gain to expect. Thirty is not used because
the small effects drift: two pools twenty batches apart agree on them at 0.88,
forty apart at 0.80.

⚠ **Score share is a guide to wins with a gap that games do not close.** A point
of share goes with three points of win, but a gene can trade score for science,
and the win effect then lies about 0.2 points to either side. Counting the share
without that gap makes it look far more certain than it is
(`campus-before-the-army-2` read z −18.5 on a win effect of −0.21 points), and
over 20 batches finds less than wins alone do.

The window goes by when a batch was **played**. A machine that publishes a
backlog puts old batches in the ranking's three columns; it does not put them
ahead of newer games here.

⭐ **Moving a versioned family's ship.** Pin the version you want on and hold
the one you want off: on 2026-08-26 `settler-target-hysteresis-2` joined
`OPERATOR_DEFAULT_ON` and `settler-target-hysteresis` joined
`OPERATOR_DEFAULT_OFF`, and the family still ships exactly one version. Do not
try to move it by pinning both — the one-version-per-family check refuses
that, correctly.

⚠ **Do not write a batch reading into a comment.** The first version of this
paragraph said all nine read `off`, which was true for the eight hours between
the pins landing (#2536, 05:15Z) and the 2,576-game batch published in #2551 —
after which the rule turned seven of the nine on by itself. A column is a
measurement that moves every time a batch enters; prose that restates one is
wrong by the next tournament and no test can catch it. State the invariant —
a pin ships whatever the rule reads — and leave the numbers to
`rules.batch_decisions` and the ranking's columns, which are regenerated.

**Pinning or holding a default.** Add the tag to `OPERATOR_DEFAULT_ON` or
`OPERATOR_DEFAULT_OFF` (each sorted), run `python3 tools/genes.py write &&
python3 tools/genes.py check`, then `cargo test --lib` — a name the registry
does not screen is a hard error, and a test that asserts the old default fails
and is updated to the new reality. Expect *behavioural* tests to move too, not
only registration ones: a gene turned on changes what `assess` answers on the
same board (`the_live_seat_does_not_open_an_elective_war` had to withhold
`unchosen-war-keeps-the-lane` to keep reading the branch it is about).
Removing a name is the same edit in reverse: the gene falls back to whatever
the rule reads from its columns — or, under a retained selection, to whatever
the recorded genome carried.

- **`docs/gene_ledger.json`** records the screen profile and measurements for
  every gene, the `deployment_policy` (`batch-rule+operator-pins`), the
  `batch_columns` the rule read and its `batch_decisions` per gene, the
  `operator_default_on` pins and `operator_default_off` holds above it, the
  resulting `deployment_genome`, and `removals_due`. The generated
  `src/ai/advanced/genes.rs::DEPLOYMENT_GENOME` / `BATCH_COLUMNS` and
  `src/ai/advanced/gene_ledger.rs` re-derive and apply the same answer.
  `python3 tools/genes.py write` regenerates the JSON, Rust block, and
  ranking, while `tools/test_genes.py` and `genes.py check` fail on drift.
  Sources update the measured evidence per gene; the reporting batches decide
  `default_on`.
- **Verdict rules** (`tools/genes.py`, repeated in
  `src/ai/advanced/gene_ledger.rs`): `helps` = win z ≥ 2 with share z > −2, or
  share z ≥ 2 with win z > −2 — the screen's own `*` flag; `hurts` the mirror;
  `unresolved` otherwise, including a gene whose axes disagree past |z| ≥ 2
  (`conflict`) and a gene no screen has measured. Past the family-wise bar is
  recorded as `family_wise`, not required: with sixty-odd genes that bar would
  leave three on. The newest screen that priced the gene supplies the verdict.
- **The deployment policy.** The batch rule above and the operator's two
  lists, and nothing else: no source-column threshold, pooled-*Diff* veto or
  posterior fallback. A screenable tag is on exactly when it appears in
  `deployment_genome`, which is the rule's answer plus `operator_default_on`
  and minus `operator_default_off`, with each family collapsed to the one
  version that ships; all other screenable tags are off.
- **Applying the deployment genome.** `AdvancedAi::enable_live_bridge` and
  `enable_engine_repairs` end with `apply_gene_ledger`: every selected live or
  production treatment is enabled and every unselected screenable treatment is
  withheld. A flag the screen cannot price (the Firaxis-only flags) is left as
  the bundle set it. The
  `_universe` twins (`enable_live_bridge_universe`, `enable_engine_repairs_universe`)
  set every flag and skip the ledger — they are what this screen starts from
  (it then sets each gene to its drawn state) and what the membership tests
  read. The live seat's `genome` event lists `treatments` as deployed and
  `ledger_withheld` beside it; `gene_screen --list` shows each gene's
  universe state, ledger verdict, default and prior.
- **First ledger (2026-08-20)**, from the 6p 60k native screen (13,446
  seat-pairs, `docs/gene_screens/2026-08-20-p4-…`), the 4p war screen (3,300
  seat-pairs, `…p2-war-…`) and the repaired genes' war re-screen (`…p3b-…`):
  **10 help** (on: barbarian-scouts-are-scouts, bounded-recovery,
  buildings-before-projects, garrison-under-fire, loyalty-rate-alarm,
  recorded-tactical-step, siege-muster, siege-tracks-wall, war-reinforcement,
  wide-map-capacity), **11 hurt** (off), **43 unresolved** (off). The live
  bundle therefore plays those ten plus the host-only flags. What the ledger
  bought is measured by this screen's anchors under `--baseline best` — arm 0
  the all-on universe, arm 1 the best genome, same maps: **250 pairs, 4p
  all-six, seeds 52M: all-on 18.4% wins / 20.6% share, best genome 31.2% /
  26.7%, paired win Δ +12.8 pp ± 3.3 for the best genome** (round:
  `docs/eval/2026-08-20-the-bridge-talks-more-than-once-a-turn.md`).

- **The war column, re-priced (2026-08-21).** Every gene's war verdict now
  comes from one screen against the best genome
  (`docs/gene_screens/2026-08-21-s8-war-rerank-vs-best-4p-allseats.json`:
  4p all-seats, `domination,score`, 5,844 seat-pairs, ±2.0 pp), replacing the
  pre-repair p2/p3b rows. It turned on `score-horizon`, `joint-tactics` and
  `blind-objective-strength` (unresolved natively, helps at war) and held
  off `siege-role`, `housing-districts`, `settler-site-agreement`,
  `holy-lane-parity` and `inquisition-on-threat` (unresolved natively, hurt
  at war); `wide-map-capacity` reads **+15.6 pp** at war. A screen played on
  an older build can carry a gene whose code has since been removed; the
  tool now drops those rows and says so, because the Rust table refuses a tag
  the registry does not know.

- **The default rule replaced the verdict (2026-08-22).** No screen was re-run
  and no measurement moved; the ledger simply re-decided every default from
  the two native win columns. **22 genes on, was 20.** On: `religion-sues-peace`
  (+29/+25), `one-launch-pad` (+24/+23), `whole-turn-backtrack-guard` (+23/+39),
  `siege-tracks-wall` (+21/+51), `strategic-wonders` (+21/+21), `strike-opening`
  (+21/+20), `war-patience` (+20/+3), `blind-objective-units` (+4/+6) and
  `war-reinforcement` (−5/+49, average +22). Off: `founder-temple` (+48/–) and
  `idle-faith-patronage` (+23/–), each one native screen short of a prior
  column; `siege-is-progress` (+14/−64), `war-economy` (+8/−192),
  `amenity-project-preemption` (−4/+33), `army-target-weighs-enemy` (−4/−33)
  and `joint-tactics` (−4/−18). Note `war-patience`: it ships with a `hurts`
  verdict, family-wise on the **share** axis at native share z −3.43, because
  the rule reads the win axis only.

- **A strong first reading may ship provisionally (2026-08-22).** After P10
  moved the current genome to 26 defaults, the operator extended the rule:
  exactly one populated win column defaults on when it is above +20. No
  measurement moved. Seven genes switch on, taking the genome to **33**:
  `great-person-housing` (+78/–), `settler-threat-detour` (+50/–),
  `governor-victory-lanes` (+46/–), `settle-sooner` (+41/–),
  `raid-pillage-prizes` (+30/–), `builder-worked-tile-priority` (+24/–) and
  `opportunistic-war` (+23/–). The boundary is strict: +20/– remains off, and
  a second reading replaces this provisional clause with the two-column rule.

- **A negative record vetoes the columns (2026-08-22).** The operator: *we
  should default every gene to off that has Diff < 0.* No screen was re-run and
  no measurement moved; every gene's pooled on−off difference — the ranking's
  *Diff*, already printed there — is now recorded as `win_diff_pp` beside its
  win columns and vetoes the default when it is negative. **31 genes on, was
  34**: off go `war-economy` (columns +38/+8, record −0.78 pp),
  `siege-commitment` (+1/+3, −0.21 pp) and `apostle-promotion-by-role`
  (+14/+12, −0.06 pp). Nothing switched on: the veto is one-way. Each of the
  three is condemned by the same screen, `2026-08-20-p4`, where they read
  −3.84, −0.80 and −0.83 pp; their two newer screens are positive but smaller,
  and the pooled figure weights by games rather than by recency, so a repaired
  gene stays vetoed until its newer games outweigh its worst screen. That is a
  deliberate reversal of "an older bad screen is history, not a veto", which
  was the rule between 2026-08-22's two directives. **This moved the incumbent**
  every Elo result recorded against the 33- and 34-gene genomes is filed
  against. `holy-lane-parity`, promoted by #2307 the same day, is untouched:
  its record is +1.08 pp.

- **One screen, and the war rows are gone (2026-08-22).** The operator's
  directive above collapsed the instrument to a single shape and this ledger to
  a single measurement per gene. `docs/gene_ledger.json` lost its `war` block,
  its `deciding_regime` and its per-source `regime`; it gained the screen's own
  profile and a `shape` on every source. **No win column and no default moved**
  — the war regime never supplied a column — so the deployment genome is the
  same 33 genes. What changed is seven verdicts that had been decided at war and
  now read `unresolved` (`barbarian-scouts-are-scouts`, `blind-objective-strength`,
  `peacetime-deterrence`, `housing-districts`, `housing-research`,
  `inquisition-on-threat`, `settler-site-agreement`) and `holy-lane-parity`,
  whose `conflict` flag was the war screen's `share hurts` disagreeing with the
  native win reading. Verdicts do not decide defaults, so nothing shipped moved
  with them. The four war sources — `p2`, `p3b`, `s3`, `s8` — are dropped from
  the ledger; their analysis files stay under `docs/gene_screens/` as history.
  ⚠ Every remaining source is `legacy`: 60×38 Pangaea. The current defaults
  stand on that instrument until the first standard screen re-prices them.

- **Ten more genes left the code (2026-08-21).** A second application of the
  directive behind the #2235 cull — the bottom of `GENE_HEURISTIC_RANKING.md`
  leaves the repository — removed `holy-lane-parity`, `camp-reach`,
  `wonder-prereq-reach`, `ranged-line-of-sight`, `housing-buildings`,
  `muster-at-command-radius`, `barbarian-walls-one-tier`,
  `idle-walkers-close-the-pipeline`, `suzerain-cards` and `siege-role`, with
  their `live_without_*` arms and the `advanced_holy_lane`,
  `advanced_holy_lane_v0` and `advanced_wonder_reach` arms that set their
  fields. **Every one was already held off by the ledger**, so the deployment
  genome is unchanged and every screen's "off" arm is what now ships; what is
  gone is the ability to turn them on. `holy-lane-parity` and `siege-role`
  are measured `hurts` at war; the other eight sit inside their screen's noise
  band on wins and are recorded as directive removals, not measured harms.
  ⚠ The band quoted at the time, ±110/10k, was the on−off **difference**'s band
  read against a **column**, which is half that difference — see the correction
  below. The eight are inside the corrected ±56 band too, so the reading stands;
  what does not is calling anything up to ±110 noise.
  `recon-flight` followed a day later (#2271) — see below.

- **The noise band was quoted at twice its scale (2026-08-22).** The ranking's
  win columns are `(win_on − chance) × 10,000`, and a foldover puts the on and
  off arms symmetric about chance — so a column is **half** its screen's on−off
  difference and carries half its error. The ±110/10k the ranking header quoted
  (and #2266 used to justify eight removals) is the difference's 80%-power band:
  correct for `win_delta_pp`, twice too wide for the column printed beside it.
  Nothing about a screen changed; the sentence judging it did. The header now
  derives each native screen's own band from that screen's own errors —
  `2026-08-22-p10` resolves **±51**, `2026-08-21-p7` ±56, the single-gene
  `2026-08-21-s7` ±29 — and `tools/genes.py::column_se` owns
  the arithmetic, next to the `wins_per_10k` it halves, so the printed band and
  the printed column cannot drift apart. What this changes in practice: a column
  between ±51 and ±110 used to read as noise and does not. `holy-lane-parity`'s
  +63 in P10 is the live case — see #2299.

- **The removal ledger is priced on native screens again (2026-08-22).** #2235
  deleted its eight genes' rows out of `2026-08-19-p2`, `2026-08-20-p3b` and
  `2026-08-20-p4`; #2266 left its ten "as played", which is the policy. The
  eight rows are restored (306 lines, additions only, every surviving row
  byte-identical), so every gene in *Removed from the code* is now priced on a
  **native** screen at the same 1-in-6 chance base. Before this, `siege-muster`
  had no native row left and was listed at **+5** from a 4-player *war* screen
  where chance is 1-in-4 — a number that read as "removed while helping" and is
  really −26 at p4. `tools/genes.py` filters unregistered tags, so the
  deployment ledger is byte-identical either way.

- **`holy-lane-parity` defaults ON (2026-08-22).** The operator took the call
  #2299 left open. Its direct Pangaea confirmation enters the ledger as
  **legacy history**, not a second standard-shaped screen; its columns are
  `[+63 prior, +99 last]`, both positive, and the rule defaults it on:
  **34 genes, was 33**. Exactly one ledger row changed and exactly one default
  moved. ⚠ This **moves the incumbent** every recorded Elo result is filed
  against — the deployment genome now plays a gene it did not play, so
  `--deployment-comparison` diverges from the previous head by design. It is
  the first gene to be culled, restored and promoted; the round is
  `docs/eval/2026-08-22-holy-lane-parity-direct-confirmation.md`.

- **`holy-lane-parity` came back, and its direct arm confirms it (2026-08-22).**
  The first gene to return from a cull. #2266 removed it on **−27** from the
  four-gene `s6` screen — whose column band is **±64**, so that was a null and
  not a reading. P10's binary predates the cull by 1h43m, so P10 priced the gene
  after its code was gone: **+63 at z +3.48**, past P10's family-wise bar of
  3.403 and the only such reading among the nineteen genes in the removal
  ledger. #2299 restored the code and ran the arm the cull never got to —
  1,200 map pairs on seeds 110M, every other treatment held at the deployment
  genome, all 2,400 games complete, 7,200 treated-seat pairs:
  **+99 wins/10k, z +4.05, 95% CI [+51, +147]**, `HELPS **`, against a run that
  resolves ±68. Two independent instruments on two disjoint seed windows now
  agree. Score share is null (+0.08 pp, z +1.23) and cost is nil
  (+0.49% ± 0.31% per turn). ⚠ Following the P9 precedent the direct screen was
  initially a note, not a ledger source, so the gene came back into the ranking
  **off**. The operator's later call records it as legacy history: both columns
  are positive and the gene defaults on at **rank 1**, without mislabelling a
  60×38 Pangaea result as the standard screen. `docs/eval/2026-08-22-holy-lane-parity-direct-confirmation.md`
  holds the numbers and the two things it does not settle (850 is an upper
  bound, not a tuned value; the historical war regime reads `share hurts` at z
  −2.26).

- **`recon-flight` leaves production too (2026-08-21).** It was held out of
  the cull above because `promoted_policy_envoy` turns it on, as one leg of
  the recon quartet promoted at +35 Elo (#1923). The operator's reading is the
  right one, and it is this document's own instrument that answers it: a
  screened gene's arms are drawn on a seat built from `AdvancedAi::new()`, so
  **every screen already played "production with it" against "production
  without it"** — 15,000 native seat-pairs and 5,844 war ones, and it read
  negative on all four axes (native −0.52 pp win / −0.03 pp share, war
  −0.55 / −0.24) without ever resolving. `docs/eval/README.md`'s rule finishes
  it: a composite gate licenses the composite, never its parts, and the ledger
  had already unpicked three of the quartet's four legs for deployment. The
  **frozen rating anchor is untouched** — `advanced_v1` is `legacy()`, which
  never routed through `promoted_policy_envoy`, and
  `advanced_v1_plays_the_same_game_it_always_did` stays green. Against that
  anchor over the same 60 maps, production reads +47 Elo-equivalent with the
  flag and **+58 without** — no detectable regression, at a resolution
  (±102) far too coarse to call it a gain.

- **The operator's view of the same seat-pair data** is `GENE_HEURISTIC_RANKING.md`
  at the repository root — every screenable gene ranked by wins added per
  10,000 six-player on-arm seats, each from the latest native screen that measured
  it, with the war figure and the ledger's default beside it. It is generated
  (`python3 tools/genes.py write`) and
  `tools/test_genes.py` fails when it is older than the
  ledger's sources; regenerate it in the same change that adds a source.

⚠ Two consequences to know. A `live_without_<gene>` arm for a gene the
ledger already holds off is identical to `live` — the screen is that gene's
instrument now. And a treatment PR no longer ships its flag on: it ships it
into the universe, screens it (a few hundred pairs resolve ±3 pp), and the
ledger turns it on when its native win columns clear the rule, provisionally
including a first reading above +20.

## Removing a gene

`python3 tools/silent_genes.py` lists the genes that are on and can never act,
because the gene they live inside is off (`--default` for the default genome
alone). A reselection that turns a parent off leaves its children on: they are
the first candidates here, or a reason to look at the parent again.

The batch rule's one action the tool cannot take itself: a gene that reads
below −10 in all three batch columns leaves the gene pool. `python3
tools/genes.py write` records it under `rules.removals_due` (its default is
off meanwhile), and both `genes.py check` (CI) and
`gene_ledger::tests::no_gene_is_due_for_removal` (`cargo test`) fail naming
it until the code is cut — so the PR that enters the batch also cuts the gene,
or a coordinated cull PR lands first. Cut the gene to its **off** behaviour:
the registry row in `src/ai/advanced/genes.rs`, the enable/disable toggles in
`treatment_flags.rs`, the field and its constructor init, every branch it
gates, the module if it is the gene's alone, its tests, and
`docs/gene_screens/fires/<tag>.json`; then `python3 tools/genes.py write` and
`python3 tools/eval_manifest.py --write`. Its rows in past screens stay as
played, and `docs/GENE_RANKING_EVIDENCE.md` lists it under *Removed from the
code*. The same recipe retires the third-best version of a full family
(*Versioning a gene*, step 6).

**The big cut (2026-12-17).** Over that day and the next the pool went from
1,258 genes to 828. 178 of the 194 in #8209 and the 93 in #8236 had gained no
wins, pooled over the last 33 published 10,000-game batches, and no seat
played the 115 in #8247; the other 28 went in smaller changes. Tournaments
marks it on the chart of the default genome.

## A Δ of exactly zero is a gene that never fired, not a null

A now-retired host-only gene (2026-08-20) first screened
**+0.0 [+0.0, +0.0]** on both axes over 204 pairs: every pair's two games
ended identically. That is not "no effect" — a gene with any reach at all
moves at least the score share of some game — it is the signature of a gene
whose code path is never entered in the regime the screen plays. The cause
was structural: its first cut lived only on the parallel unit planner, and
the only thing that installs a `WorkPool` is the interactive `civvis --jobs`
CLI; every evaluator, `gene_screen` included, and the live decider run units
serially. The repaired gene carries a serial leg and the next 41 pairs already
differed. Read the interval's width before the sign: a zero-width interval is
a fires-check failure, and the fix is in the gene, not in more pairs.

### And since 2026-08-23 a gate says so, instead of four documents

That paragraph was written down here; `treatment_flags.rs` wrote the same
warning from the other direction — an `ENGINE_REPAIR_TREATMENTS` tag whose
enable is missing from the bundle is off in **both** arms, "the two arms play
byte-identical games", and *"three tags reached the tables before this line and
burned 30 games saying nothing"*; `battle_bench`, `doctrine_arena` and
`gene_census` each implement a fires-check for their own instrument (so did
the retired `ai_eval`). What
none of that was, was a **gate**. Nothing stopped a tag reaching the three gene
tables with no evidence it fires, and nothing failed when a committed screen
contained a zero-width row. `competition-victory-points` is in the tables today
and cannot fire at all: `native_competitions` is `false` in `GameOptions` and no
screen sets it.

`tools/gene_fires.py --max 0` is that gate, wired into `cargo-test` beside
`civvis_inert.py --max 0`, which is the ratchet it is modelled on. It discovers
the gene set exactly the way `gene_table()` does — every screenable row of the
registry, so a new gene reaches the gate without touching the tool — and reads
each gene's own rows out of
`docs/gene_screens/**/*.json`. Its historical statistical rule accepts a row
with a non-zero contrast or standard error. A single-gene probe holds all
unscreened genes at baseline, but its independent draw does not hold the
world and player seat fixed across arms:

```bash
target/ci/gene_screen --games 6 --jobs 6 --genes <tag> \
  --start-seed <seed> --out target/<tag>.jsonl
target/ci/gene_screen --analyze target/<tag>.jsonl \
  --json docs/gene_screens/fires/<tag>.json
```

Make the record before the first push that has the rule in the registry: ten
seconds of games once `gene_screen` is built. The pre-push hook names a rule
that lacks it, with these commands filled in (`gene_fires.record_advice`). A
push without it is red at this gate whatever else it holds: on 2026-12-26 that
was 47 of 80 red gate runs in six hours, 36 of them with nothing else red.
Since 2026-12-28 the gate's five Rust jobs therefore begin with the question
(`gene_fires.py --added-since`, in `.github/actions/rust-gate-scope`) and stop
there, so such a push gets no Rust results at all. That step judges only rules
the pull request adds, by the files it brings. A rule that was here before, and
whatever it cannot tell, it leaves to `--max 0`.

The current independent treatment draw requires care: a nonzero contrast can
come from different seeds or seats even when the candidate changes no action.
The gate retains acceptance of historical statistical artifacts, but that
acceptance alone is not a causal activation check. Use matched worlds or
same-input action comparisons for a new candidate.

For captured Native-adapter proposals, a JSON artifact under `fires/` may use
`kind: "captured_native_action_pairs_v1"`, a `tag`, an `archive` object with a
repository-relative `path` and SHA-256, and `members` naming raw result JSON
records in that archive. Each record contains `complete: true` and `reads`;
each read contains `complete: true`, its captured input's positive `bytes`
and SHA-256, and exactly two `arms` named `off` and `on`. The raw arms carry
the executed `argv`, zero `exit`, observed `genome` and `payload.orders`.
The gate reads the archive without extracting files, checks its hash, and
requires the observed treatment/forced sets and arguments to differ only by
the named gene (disposable mirror directory names may differ). At least one
actual order list must differ. Failed/incomplete queries, unrelated genome
changes and journal-only differences cannot satisfy it. These records count
proposals, not played seats, and carry no win estimate or ledger rating.
The captured-input digest binds the two recorded queries; this artifact does
not independently rerun the controller or attest a Native host effect.

Six games is enough, because the question is qualitative. ⚠ Look at the score
share as well as wins: `coupled-expansion`'s probe read a win Δ of exactly zero
and a share Δ of +0.29 pp — a gene that fired and did not change who won, which
is firing. Those probes are **not ledger sources**: they set no profile of their
own, they are six games, and `tools/genes.py` takes its sources by name.

### ⚠⚠ A probe's win Δ is not a measurement of the gene

The question a probe answers is *did it fire*. Its win column answers nothing —
and until 2026-08-25 it could answer something false with great confidence.

With `--genes <tag>` only that gene varies, so a gene that does not fire plays
both arms as **the same game**. Each game still has exactly one winner, and
whether that winner drew the gene is a coin flip per game. When none of them
did, the treated arm has no events at all, and the clustered estimator answers
with a two-point interval instead of refusing.

A gene whose predicate was edited to `return false` unconditionally — it cannot
fire, by construction — reported:

```text
gene_screen --games 12 --jobs 6 --genes <tag> --start-seed 99000000
  16/56   0.0%  21.4%  -21.4pp z-18.21  [-23.7, -19.1]  -21.4±1.2  HURTS **
```

A family-wise `HURTS **` verdict at |z| eighteen on an interval two points wide,
for a no-op. What exposed it: the same block had already produced that identical
number for two real implementations with **opposite** semantics, and two other
seed blocks of the same gene read `+0.0` and `-7.4 (z -0.66)`.

`Seats::empty_arm_floor` now puts a floor under the error whenever one arm of a
binary outcome has no events: the ordinary difference-of-proportions error times
the design effect of the seats sharing a game. It **widens** rather than
refuses, so the difference is still reported, and it can only ever make a row
less significant. The block above now reads `z -1.60`, `[-47.8, +4.9]`, `~`;
blocks with events in both arms are untouched to the digit. A gene that wins
every game it is drawn into also empties an arm, and that one is real — it keeps
its error, which `an_empty_arm_loses_its_precision_unless_the_effect_is_overwhelming`
holds along with the artifact.

Score share is continuous and never had this problem; it remains the half of a
probe worth reading. **Two disjoint blocks that agree beat one that does not**,
and a standard screen beats both. If two implementations with different
semantics give the same number, the number belongs to the block, not the gene.

### ⚠⚠ A starred verdict needs the power to back it

The `read` column's bars are **significance** bars — `|z| ≥ 2` for a flag, the
family-wise bar for a starred one, both at α = 0.05. A run's **resolving power**
is a different quantity: 2.8 standard errors, which is `|z| = 2.8`. Whenever a
single gene is screened the family-wise bar is 1.96, so the significance bar is
*below* the power bar and a row could be starred while sitting under the
smallest effect its run could find — the regime where a significant estimate is
most likely to be inflated.

`docs/gene_screens/fires/defensible-sites.json` is the exhibit, written on
2026-08-25:

```text
win_delta_pp +42.9   win_resolves_pp 57.1   read "HELPS **"
```

A forty-three point difference, a family-wise verdict, and a run that cannot
resolve anything under fifty-seven.

Readings in `2.0 ≤ |z| < 2.8` now keep their flag and gain a word — `helps *
(thin)` — and `**` is reserved for readings that clear both bars. **Nothing is
suppressed**: the difference is still computed and still printed. Seven
committed rows lose a star under the new rule, six of them six-game fires
probes, which is the point. No ledger number moves (`tools/genes.py check` is
clean), because the ledger reads the estimates rather than this string.

⚠ `tools/genes.py`'s own `share_verdict` still flags at a plain `|z| ≥ 2` with
no star and no power term. It is a different and milder convention on one axis,
it feeds the generated ranking, and it is left alone here rather than moved in a
PR that claims neither that file nor the tables it writes.

### ⚠⚠ A twelve-game probe resolves ±28.6 pp. Read that number first.

`--analyze` prints a `resolution:` line, and it is the first thing to read:

```text
12-game, 1 gene   resolution: this run resolves a win Δ of ±28.6 pp at 80% power
90-game, 9 genes  resolution: this run resolves a win Δ of ±10.3 pp at 80% power
```

**A Δ smaller than its own run's resolving power is inside that run's noise**,
whatever its sign, and however many blocks agree on that sign. Sign agreement
across three small samples of a null is ordinary.

This is not hypothetical. Nine genes were written between 2026-08-24 and -25,
each probed at one to three twelve-game blocks, and each shipped quoting its
probe's Δ. Every one of those readings — from +22.2 pp to −21.1 pp — was inside
±28.6. Re-measured together on one ninety-game screen, 540 seats, ~135 on-seats
each:

| gene | probe said | 540-seat screen |
|---|---:|---:|
| `conversion-majority-alarm` | +22.2 pp (z +2.03) | **+0.2 pp** (z +0.04) |
| `diplomatic-lane-forecast` | +18.5 pp | **−0.8 pp** (z −0.22) |
| `unchosen-war-keeps-the-lane` | +12.6 / +1.1 / +7.4 | +2.5 pp (z +0.64) |
| `domination-city-count` | +2.7 / +8.9 / +5.9 | +3.8 pp (z +0.91) |
| `rival-suzerainty-alarm` | +12.5 / −2.3 | +2.8 pp (z +0.78) |
| `science-chain-alarm` | +2.7 / +13.1 | +1.4 pp (z +0.38) |
| `culture-lane-forecast` | −5.4 / +4.4 | −2.1 pp (z −0.58) |
| `congress-counter-leader` | −21.1 / +24.4 | −0.9 pp (z −0.25) |
| `frontier-massing-alarm` | share +3.79 / +3.46 | **−9.0 pp (z −2.98)** |

Eight of nine came back indistinguishable from zero, and the one that resolved
did so negative. **The probes were not measuring these genes.**

The `resolution:` figure now travels with the artifact as well as the terminal:
`--json` writes a top-level `resolution` block and a per-gene `win_resolves_pp`
and `share_resolves_pp` beside each Δ, so a committed
`docs/gene_screens/fires/*.json` can be read honestly on its own.
`a_reading_carries_the_smallest_delta_its_run_could_resolve` holds the
arithmetic against the printed line.

### ⚠⚠ Do not read a probe's win Δ as a measurement of the gene

The question a probe answers is *did it fire*. Its win column answers nothing,
and until 2026-08-25 it could answer something false with great confidence.

With `--genes <tag>` only that gene varies, so a gene that does not fire plays
both arms as **the same game**. Each game still has exactly one winner, and
whether that winner happens to have drawn the gene is a coin flip per game. When
none of them did, the treated arm has no events at all: every game's cluster
score comes out the same, the sandwich estimator has no between-cluster
variation left to work with, and the standard error collapses *toward zero*
instead of blowing up.

This is what that looked like. A gene whose predicate was edited to
`return false` unconditionally — it cannot fire, by construction — reported:

```text
gene_screen --games 12 --jobs 6 --genes <tag> --start-seed 99000000
  16/56   0.0%  21.4%  -21.4pp z-18.21  [-23.7, -19.1]  -21.4±1.2  HURTS **
```

A family-wise `HURTS **` verdict, at |z| eighteen, on an interval two points
wide, for a no-op. The same block had already produced that identical number for
two real implementations with **opposite** semantics, which is what exposed it;
two other seed blocks of the same gene read `+0.0`.

Both places this could be reported now withhold precision when an arm has no
events — the per-gene contrast reports the raw difference with an infinite error,
and the OLS-adjusted column reports nothing — so the row reads `~`, which is
what it is. `an_arm_with_no_wins_reports_no_precision_and_not_a_verdict` holds
it. The guard is specific to a binary outcome with an empty arm, so score share,
which is continuous, is untouched and remains the half of a probe worth reading.

**Two probe blocks that agree still beat one that does not**, and a real screen
beats both. A six-game block that reads `HURTS` should be re-run on a disjoint
seed range before anybody believes it — and if two implementations with
different semantics produce the same number, the number is the block's, not the
gene's.

A gene that cannot be made to fire takes a waiver in
`tools/gene_fire_waivers.json` with the reason, in the shape
`tools/inert_waivers.json` uses — except that the reason is enforced, and a
waiver goes **stale** the moment its gene is proven or leaves the tables, which
fails the same ratchet. The list can only shrink.

## The toggles no screen can reach, and why each one is not a gene

`docs/EVAL_STATUS.md`'s *Genome coverage* deliberately publishes an over-count:
it makes no attempt to separate a behaviour worth pricing from host-only
plumbing, so the number is a ceiling on the debt rather than a floor. A ceiling
nobody has examined is the same shape as the defect the section exists for, so
since 2026-08-23 every toggle on that list carries a line saying why it is not a
gene, in `docs/genome_reach_debt.json`, and
`tools/test_genome_reach_debt.py` requires the file to cover **exactly** the
computed list — a toggle that gains a gene row must lose its entry, and a new
unreachable toggle must gain one. The residual is examined work.

The count went **165 / 100 reachable / 65 unreachable → 166 / 114 / 52** when
fourteen of them became opt-in genes — eighteen rows were written and the fires
gate above refused four on their own probes. What the remaining 52 are:

| group | n | why not a gene |
|---|---:|---|
| `bundle` | 6 | It turns a group of other genes on. `gene_screen` already builds its treated seat from `enable_engine_repairs_universe`; a row would vary everything inside it and file the sum under one tag. |
| `host-only` | 11 | Cannot fire on a native board, each with its reason already recorded beside its row in the registry (`Kind::HostOnly`). A now-retired host-only gene is the founding example of the paragraph above. |
| `live-bridge-row` | 16 | **Screenable would mean withheld.** It is a live gene, so an opt-in row flips `ledger_default_on` from `None` to `Some(false)` and `apply_gene_ledger` takes it out of the live bridge. Its host-only classification is an argument about which rivals the weights were bred against, not a claim it cannot fire — so the move it wants is the one `culture-coverage` made, out of `FIRAXIS_ONLY_TREATMENTS` into an `ENGINE_REPAIR_*` half, taken deliberately with the bridge change owned. |
| `production-on` | 6 | Production ships it ON, so its door is `Kind::Production` — and that row is **not** neutral: `apply_gene_ledger` disables every production treatment whose `ledger_default_on` is `Some(false)`, which is exactly a screenable tag with no ledger row. Adding it would switch a shipped behaviour off; `open_water_navy` alone was promoted at +61 Elo-equivalent (200 pairs, seed 8700000, CI +21..+109, PASS on the corrected-gate matrix; see `AdvancedAi::promoted_policy_envoy`). It needs its first screen row before it can have a gene row. |
| `configured-on` | 5 | On in `AdvancedAi::configured` but not in `promoted_policy_envoy`, so `production_and_opt_in_rows_are_real` rejects the row as written, and it carries the same hazard as the group above. |
| `infrastructure` | 2 | No decision content: a cache lifetime, and a controller-wide mode that is itself an aggregate over genes that already exist. |
| `already-on` | 2 | `adjacent_camp_clear` and `barbarian_heretic_hunt` are on in `BasicAi::new`, so an opt-in row would be on in both arms and screen as exactly inert. |
| `does-not-fire` | 4 | A gene row was written for it here and `tools/gene_fires.py` refused it: a single-gene probe over 12 map pairs left both arms byte-identical. The row was removed rather than shipped to return a zero-width interval. |

⚠⚠ **A `host-only` row is also a statement about what you cannot repair.** A
gene whose value depends on a `Kind::HostOnly` behaviour firing is inert on this
screen for the same reason that behaviour is: `seat_with_genome` builds from
`enable_engine_repairs_universe()`, which is the repair halves only, so no
host-only flag is ever on in a screened seat. Worked example, 2026-08-24:
`docs/AI_GAPS.md` records a ★★★★★ live defect where the `beyond_loyalty_reach`
veto refuses 115–213 settle sites a run and idles settlers for 45–112 turns,
and names the repair — steer recon at the unexplored plots inside the vetoed
disk. `frontier_loyalty` is `Kind::HostOnly`, so **the veto never fires on the
board this screen plays**, a gene answering its question would return a
zero-width interval, and `tools/gene_fires.py --max 0` would refuse it. Check
the `Kind` of every behaviour your gene *depends on*, not only of the gene you
are adding; the evidence for that repair has to come from the live seat
(`civvis_orders --without`) instead.

⚠ The `production-on` and `live-bridge-row` rows are the finding worth
carrying out of this: **making a shipped behaviour screenable is not a
measurement-only change.** Under the pinned policy, its initial on/off state
must be chosen explicitly rather than inferred from an absent measurement.
That remains a genome decision for the operator, not a side effect of a row.

## The precision-weighted posterior, published beside the batch rule's answer

A threshold in column units is not a threshold in evidence. The retired
deployment rule exposed three things about the repository's own numbers:

1. **The bars are not derived from the errors.** Each screen's 80%-power band
   is in the table at the foot of `GENE_HEURISTIC_RANKING.md` and they differ by
   more than three to one — p10 ±51, p7 ±56, p4 ±60, s6 ±64, h1 ±68, s7 ±29,
   s2 ±101. A fixed +15 / −10 / +20 bar therefore decides the same reading
   differently depending only on which screen happened to price the gene, and
   #2294's single-column +20 bar sits **below every band in that table**.
2. **"Prior" is not a replication.** The two columns come from screens that
   differ in baseline (`p4` at `repairs` against `p7`/`p10` at `best`), in build
   and in shape, so "both columns positive" is not two independent
   confirmations. #2283/#2284 measured the consequence directly: five of seven
   lane genes changed sign on disjoint seeds and every flag regressed toward
   zero as the sample grew.
3. **The veto weights by games, not by precision or recency**, and it fires on
   the *sign* of a difference that carries no error at all. All three genes it
   removes are condemned by the same 2026-08-20 `p4` screen while every later
   reading is positive, and `war-economy` needs roughly 48,000 more pairs at its
   P10 margin merely to climb back over zero.

`tools/genes.py::pooled_posterior` answers all three with one estimator:
a **random-effects (DerSimonian–Laird) inverse-variance pool** of every screen's
on−off difference, on the win column's own scale, each screen weighted by its
own standard error, with the between-screen disagreement estimated as `τ²` and
carried in the interval rather than assumed away.

```text
wᵢ  = 1 / sᵢ²                    ȳ  = Σ wᵢ yᵢ / Σ wᵢ        Q = Σ wᵢ (yᵢ − ȳ)²
C   = Σ wᵢ − Σ wᵢ² / Σ wᵢ        τ² = max(0, (Q − (k−1)) / C)
wᵢ* = 1 / (sᵢ² + τ²)             m  = Σ wᵢ* yᵢ / Σ wᵢ*      se = √(1 / Σ wᵢ*)
```

`yᵢ` is `column_estimate(win_delta_pp)` and `sᵢ` is `column_se(win_se_pp)` —
both **half** the on−off difference, because a foldover holds the two arms
symmetric about chance, so `yᵢ / sᵢ` reproduces the screen's own `win_z`
exactly and the pooled figure reads directly against the win columns beside it.
The ledger records `posterior_pp` and `posterior_se_pp` per gene at six decimal
places, and the ranking prints the 95% interval and `P(effect > 0)`. Those
figures are synchronized evidence for future operator selection, not a
deployment call.

⚠ `τ` is the load-bearing term, not a refinement. When two screens agree to
within their errors it is zero and the pool is the ordinary inverse-variance
one. When they do not — a `legacy` Pangaea reading against a `standard`
continents one — it widens the interval instead of averaging two worlds into a
confident wrong answer. `POSTERIOR_SHAPES` says which shapes the published pool
admits, and `GENE_HEURISTIC_RANKING.md` prints legacy, standard and pooled side
by side so the choice is made on the numbers.

### Historical switch analysis (retired)

This section records the earlier threshold and posterior discussion so past
tables remain interpretable. `AUTHORITY`, the column threshold, and the
pooled-*Diff* veto are no longer configuration or deployment behavior, and
neither is the 2026-08-24 operator-pinned list that replaced them. The
current policy is the batch rule documented above (*The gene ledger*), under
the names the operator pins on and holds off; no statistical setting can throw
a switch or move a default. Read the remaining analysis as evidence about the old
selection processes, not a current decision procedure.

⭐ **First, the thing the switch is not.** The columns rule reads the *newest*
screen that priced each gene, so the moment the standard sources landed the
deployment shape became the deciding instrument — **99 of 101 priced genes, and
33 of the 33 that ship ON, are decided by a `standard`-shape screen today.**
The genome is already chosen by the shape the game ships in. `AUTHORITY` and
`POSTERIOR_SHAPES` choose which *estimator summarises* those screens, not which
*shape decides*; the deployment-shape question this section used to defer has
already been answered by the sources, quietly, through the win columns.

**It moves one gene, and the deployment shape says that gene is nothing.**
Rebuilding the ledger under all six combinations of the two dials (#2385):

| `AUTHORITY` | `POSTERIOR_SHAPES` | genes on | moves vs shipped |
|---|---|---:|---:|
| `columns` **(in force)** | `standard, legacy` | 33 | – |
| `columns` | `standard` | 33 | 0 |
| `posterior-veto` | `standard, legacy` | 34 | 1 |
| `posterior-veto` | `standard` | 34 | 1 |
| `posterior` | `standard, legacy` | 34 | 1 |
| `posterior` | `standard` | 34 | 1 |

Two things fall out of that grid and neither was obvious in advance.

**`POSTERIOR_SHAPES` decides nothing today.** Standard-only and pooled ship the
identical genome under every authority — 0 moves in both rows. The scope dial
changes *how 15 genes read*, and for `war-economy` it changes the reading
completely (standard-only +118 ± 16 on the 23,622-pair screen, against −7 ± 63
pooled with the retired Pangaea screens, τ ≈ 124), but the columns rule already
ships that gene on, so nothing moves. **The whole delta between the two
authorities is the veto**, and `posterior-veto` produces it on its own: the
pooled estimate never overrides a column call it did not already agree with.

**The one gene the veto re-admits is `siege-commitment`, and it is the ledger's
clearest null.** Five screens have priced it, 180,912 seats, every one `~`:

| screen | shape | seats | win Δ pp | win z | share z |
|---|---|---:|---:|---:|---:|
| `p4` 2026-08-20 | legacy | 26,892 | −0.803 | −1.87 | +0.27 |
| `p7` 2026-08-21 | legacy | 30,000 | +0.053 | +0.13 | +0.92 |
| `p10` 2026-08-22 | legacy | 35,148 | +0.011 | +0.03 | +0.73 |
| standard 10k 2026-08-22 | **standard** | 47,244 | +0.119 | **+0.38** | −0.08 |
| standard 41,628 (#2374, report-only) | **standard** | 41,628 | −0.199 | **−0.55** | +0.61 |

The two deployment-shape readings straddle zero with opposite signs, and the
23,622-pair screen's own three replication tranches flip sign inside one run:
+0.20 (z +0.42), −0.26 (z −0.54), +0.94 (z +1.19). Its pooled `Diff` is
negative in every source combination (−0.10% today, −0.12% with the 41,628-seat
screen added), which is what the shipped veto fires on.

⚠ **The flip is an artifact of which screens are in the ledger this week.**
Enter the 41,628-seat standard screen as a *source* rather than report-only and
`columns` ships 36, `posterior` + standard-only ships 36, and **the flip table
is empty** — `siege-commitment` reads −10 in the last win column and both rules
hold it off. So throwing the switch today would ship one default ON that the
next screen takes straight back off.

**The rule that decided: a negative pooled `Diff` vetoes a default-on.** The
only thing either posterior authority does today is override that veto for a
gene whose deployment-shape record is +0.38σ and −0.55σ across 88,872
standard-shape seats. That is a default the numbers do not carry, and it is the
same shape of mistake as the one this section's own history records —
`governor-victory-lanes` shipped on a single +46 column and cost −237 wins per
10,000 on-arm seats (95% CI [−267, −206], 23,622 pairs).

**The arm was run anyway, and it is `~`.** A pre-registered single-gene arm at
the deployment shape — `gene_screen --genes siege-commitment --games 600
--target-games 600 --start-seed 191000000 --jobs 4`, seeds 191000000+, disjoint
from every window in the ledger (141M whole-genome, 150M `g1`, 168M 10k, 169M
41,628) — was stopped at **28 of 600 games, 168 of 3,600
pre-registered seats (4.7%)**, and the tool labels it `⚠⚠ PARTIAL SCREEN`
accordingly. It reads **+6.8 pp (91 on / 77 off), win z +1.23, 95% CI
[−4.1, +17.6]**, share +1.33 pp at z +1.65 — **`~`, unresolved**, on a run that
resolves only ±15.5 pp at 80% power. That interval contains **both**
deployment-shape readings above (+0.119 and −0.199) and discriminates neither;
it is consistent with every number in the table and with zero. ⚠ It was stopped
because the box was running at a load average of 78–150 on 18 cores with up to
13 concurrent `gene_screen` processes; win and share figures are counts and are
unaffected by that, but no wall-clock or per-game cost figure from this run is
quotable and none is published.

⚠ **A direct arm cannot settle this gene.** `python3 tools/genes.py boundary`
sizes it at **788,779 seat pairs** before the interval clears zero. This
binary prints its own 80%-power resolution per run — ±34.8 pp on 6 games — and
it falls as 1/√games, so a **600-game arm resolves ±3.5 pp** and even the
1,200-game equivalent of #2344's 600 *map pairs* resolves **±2.5 pp**. Against
a gene reading +0.119 pp that is **29× the effect**, and it is **4.0× wider**
(600 games) or **2.8× wider** (1,200 games) than the 23,622-pair screen already
in the ledger, whose own band is **±44 in column units** — the figure the band
table at the foot of `GENE_HEURISTIC_RANKING.md` prints — i.e. ±0.88 pp on the
on−off difference. ⚠ Both figures above are quoted on the **difference** scale,
which is what `gene_screen` prints; a column is half of it (#2300), so the arm
comparison is ±175 against ±44 in column units and the ratio is the same either
way. Do not compare one scale to the other. The confirmation the priority list
asks for is a *weaker* instrument than the source it would supplement. That is
the arithmetic reason the answer here is "the evidence is already in", not "run
more games".

### Using this evidence now

The selection changes when the batch rule re-reads a new batch, or when the
operator adds or drops a name in `OPERATOR_DEFAULT_ON` or
`OPERATOR_DEFAULT_OFF`. Read the win, *Diff*,
posterior, shape and lane evidence together to understand a flip and to decide
where to spend games: a straddling interval is a reason to run more games,
never a reason to edit an unpinned default by hand, and never an automatic
fallback to the former column rule.

## Two stages, and why not a partial foldover

The efficient plan is **two-stage**: the whole-genome screen ranks and a
single-gene run (`--genes tag`) resolves. Both are efficient, at different
jobs, and the arithmetic that says so is already in the repository's screens.
Do not re-derive it into a partial or blocked screen — randomising a subset of
the genes while holding the rest — which is neither stage. (The figures below
were measured on the foldover batches of 2026-08-20..22 and are stated in
that design's matched seat pairs — two seats each; the conclusion does not
depend on the pairing.)

**Stage one — the whole-genome screen RANKS.** `p10` priced 75 genes at ±51
each on 17,574 seat pairs. Spend the identical budget as 75 single-gene screens
and each gets 234 pairs; even at the best single-gene pairing gain this
repository has measured (`s7`'s 3.32× against `p10`'s 1.09×), 234 pairs resolve
**±145**. That is 2.84× wider than ±51, and because error falls with √N it means
**8× the games** to reach the same resolution per gene. Every game informs every
gene, which is the whole reason the screen exists.
`tools/test_genes.py::test_the_eight_times_figure_is_the_screens_own_arithmetic`
recomputes those three numbers from the ledger's own screens, so this paragraph
cannot go stale while the screens under it move.

**Stage two — a single-gene direct arm RESOLVES.** Once aimed, a single-gene
screen resolves far tighter *per pair*, because a foldover cancels only what its
two arms play in common and one gene left flipping leaves most of the game
identical: `s7` reads ±29 on 6,000 pairs at a 3.32× pairing gain, against
`p10`'s 1.09× (#2302). So the screen says *which* genes are still in doubt and
a direct arm settles them.

`python3 tools/genes.py boundary` is stage two's worklist. It
lists every gene whose posterior interval straddles zero, ranked by the expected
value of one direct arm read against the gene's **shipped** state — so a gene
the evidence likes that the rule holds off has the whole effect to buy, and one
the genome already plays has only the chance of a reversal — and prints, per
gene, how many matched seat pairs an arm needs before the combined interval
clears zero. It ends in a `--genes a,b,c` list sized to one batch. The arm's
precision is taken from the widest single-gene arm the repository has actually
run (`2026-08-22-h1`, 24.3 per-column SE at 7,200 seat pairs), which is the
conservative end: a gene that rarely fires cancels far more and resolves
tighter.

⚠ What is **not** efficient is a partial foldover — randomising a subset of the
genome and holding the rest fixed. It pays the whole-genome screen's residual
(every randomised gene's draw is in every other gene's error) without pricing
the whole genome, and it does not buy the direct arm's cancellation either,
because the arms still differ in many genes. `s6` is the measured example: four
genes over 6,000 pairs resolves ±64, *wider* than one gene over 7,200 (`h1`,
±68) is close to and far wider than one gene over 6,000 (`s7`, ±29). Rank with
everything or resolve with one; the middle is the expensive place.

## A `~` on a later screen is not a refutation: `buildings-before-projects`

#2385's disjoint-seed replication pass flagged three genes that the standard
screen had just promoted. Two shrank and held; the third stopped clearing the
bar:

| gene | 23,622-pair screen | 41,628-seat screen (disjoint) | #2385's read |
|---|---:|---:|---|
| `war-economy` | +2.354 pp, z +7.50 | +1.560 pp, z +3.76 | replicates, smaller |
| `air-surge` | +2.151 pp, z +6.99 | +1.315 pp, z +3.17 | replicates, smaller |
| `buildings-before-projects` | +1.228 pp, z +3.95 | +0.385 pp, z +0.92 | **`~`** |

That third row was called out as *"a `columns`-rule promotion worth a direct
arm"* on a gene that ships **on**. It was followed up in #2393, and the answer
is that **no arm is owed, the default is right, and the flag was a statement
about the second screen's power rather than about the gene.** The general rule
it establishes is at the bottom of this section; the arithmetic is why.

### What the whole record says

Six six-player whole-genome screens have priced this gene — the four ledger
sources plus the two `standard` batches #2374 entered as *reporting* batches
(seeds 168000000–168001666 and 169000000–169006937, disjoint from each other
and from the 141000000 discovery window):

| screen | shape | seats | win Δ pp | win z | share Δ pp | share z |
|---|---|---:|---:|---:|---:|---:|
| `p4` 2026-08-20 | legacy | 26,892 | +0.461 | +1.07 | +0.232 | +3.37 |
| `p7` 2026-08-21 | legacy | 30,000 | +0.520 | +1.33 | +0.141 | +2.12 |
| `p10` 2026-08-22 | legacy | 35,148 | −0.046 | −0.13 | +0.161 | +2.52 |
| standard 10k 2026-08-22 | **standard** | 47,244 | +1.228 | +3.95 | +0.282 | +4.89 |
| standard 10,002 (#2374) | **standard** | 10,002 | +0.919 | +1.10 | +0.159 | +0.93 |
| standard 41,628 (#2374) | **standard** | 41,628 | +0.385 | +0.92 | +0.060 | +0.70 |

**Five of six positive on the win axis, six of six positive on share.** The
two disjoint deployment-shape replications both read positive. Nothing in the
record points down.

### The replication does not contradict the discovery — it lacked the power

Two numbers settle it, and both are one line of arithmetic on figures already
in the artefacts:

- **The two readings are not distinguishable.** +1.228 ± 0.311 against
  +0.385 ± 0.417 is a difference of **+0.843 ± 0.520, z +1.62, p = 0.105**.
  The shrinkage is inside noise, and it is the winner's-curse signature
  `docs/EVAL_INTEGRITY.md` §4 predicts for a figure selected on promotion.
- **The 41,628-seat screen's power against the effect it was testing was
  22–26%.** At `win_se_pp` 0.417 it had 84% power against the discovery
  estimate (+1.228 pp) — which is why its failure to reproduce that *size* is
  informative — but only **26%** against the six-screen pooled difference
  (+0.552 pp) and **22%** against the post-discovery estimate (+0.492 pp).
  A `~` at 22% power is the expected outcome of a true positive effect, not
  evidence against one.

### The ranking already prints the resolved answer

`GENE_HEURISTIC_RANKING.md`'s main table pools **every** screen that priced a
gene, reporting batches included. Its row for this gene reads on 16.91%
(n = 108,278 on-arm seats) against off 16.35% (n = 82,636), *Diff* +0.55%,
posterior **+28 [+7, +49]** wins per 10,000 on-arm seats, **P(>0) = 99.6%** —
an interval that **excludes zero**.

⚠ **The ranking prints two different posteriors for the same gene, and the
distinction is what made this look like an open question.** The main table
pools `load_display_sources` — ledger sources *plus* the report-only batches,
six screens here — while the evidence table, the shapes-apart table and
`boundary` all pool `load_sources`, the four authoritative sources alone. That
is deliberate: the deployment ledger stays byte-for-byte tied to its own
sources, and report-only data refreshes the display without moving a default.
The consequence for a reader is that the same generated file says
**`+28 [+7, +49]`, 99.6%** on one line and **`+28 [−0, +57]`, 97.4%** on
another, and the second is the one printed beside the pinned selection. Read
the main table's posterior for *what the evidence says* and the evidence table
for *what the ledger's sources say*; for this gene the gap between them is
precisely the two disjoint standard screens #2374 held back.

Pooled over the three deployment-shape screens alone (98,874 seats), the gene
reads **+0.926 ± 0.239 pp, z +3.88, 95% CI [+0.458, +1.394]**, with
heterogeneity Q = 2.63 on 2 df — the three screens agree. The unselected half
on its own (the two #2374 batches, 51,630 seats, neither run to price this
gene) reads **+0.492 ± 0.373 pp, 95% CI [−0.239, +1.223]**: positive,
unresolved alone, and containing both the pooled figure and the discovery
estimate. Share pools to **+0.209 ± 0.046 pp, z +4.54** over the three
standard screens.

### The default at the time was on; the historical rules also agreed

Rebuilt from the ledger's own recorded sources, with no file edited:

| sources | `wins_last_10k` | `wins_prior_10k` | pooled *Diff* | `columns` |
|---|---:|---:|---:|---|
| as it ships (4 sources) | +61 | −2 | +0.606% | **on** |
| + the 41,628-seat screen entered | +10 | +61 | +0.540% | **on** |
| + both #2374 batches entered | +10 | +24 | +0.552% | **on** |

The pooled *Diff* is positive in all three, and the posterior over all six
screens excludes zero above. Those former-rule readings agreed with the
selection of the day; today the gene's three batch columns decide it (+8 /
+5 / −12 at the time of writing reads **off**: two positive of three, mean
+0.3).

### Sizing: nothing affordable resolves it on its own

This is the same question #2385 asked of `siege-commitment`, and the answer
has the same shape for a different reason. There, a 600-game arm was **4×
wider** than the screen already in the ledger, so the confirmation would have
been a weaker instrument than its own source. Here the arm is not wider — on
the bound `boundary` sizes from it is the *same* instrument — and the effect
is simply smaller than one batch of it resolves:

| instrument | `win_se_pp × √pairs` |
|---|---:|
| direct arm, from `g1` — `boundary`'s conservative/widest bound | **46.9** |
| this gene on the 23,622-pair whole-genome foldover | **47.8** |
| this gene on the 41,628-seat independent screen | 60.2 |

⚠ **This gene's own cancellation gain is unmeasured**, and 46.9 is a bound
rather than a reading: `direct_arm_constant` takes the *widest* single-gene arm
the repository has run, because a rarely-firing gene cancels more and resolves
tighter. So the pairs below are an **upper bound on n**, and the honest range
is wide — at `h1`'s 1.28× (#2302) 80% power against the unselected estimate is
15,064 games, at `p10`'s 1.09× it is 20,774, and at `s7`'s 3.32× — the best
this repository has measured — it falls to 2,239. Structurally this gene is at
the `h1` end: it is a production-queue rule that applies in every city holding
a district and a buildable building, so the two arms of a foldover diverge in
nearly every game and there is little to cancel. That is an argument, not a
measurement, and the sizing below deliberately uses the bound `boundary` uses:

| target effect | z ≥ 1.96 | 80% power | vs one standard batch |
|---|---:|---:|---:|
| discovery +1.228 pp | 1,869 games | 3,819 games | 0.4× |
| standard-shape pool +0.926 pp | 3,286 games | 6,714 games | 0.7× |
| six-screen *Diff* +0.552 pp | 9,249 games | 18,897 games | 1.9× |
| unselected +0.492 pp | 11,643 games | 23,789 games | **2.4×** |

And what an affordable arm resolves, against an effect of about +0.5 pp:

| arm | 95% half-width | narrowing of the pooled standard-shape interval |
|---|---:|---:|
| 172 games (`boundary`'s size, below) | ±4.05 pp | **0.7%** |
| 600 games (#2385's pre-registered size) | ±2.17 pp | **2.3%** |
| 3,600 games | ±0.88 pp | 11.6% |
| 23,789 games (80% power at the bound) | ±0.34 pp | 40.8% |

A 600-game arm is 4.4× wider than the effect and moves the standing interval
by 2.3%. The confirmation is, again, a weaker instrument than its own source.
And even at the *pooled* effect size, 80% power needs 18,897 games — nearly
two whole standard batches, and 31× the 600-game arm #2385 pre-registered.

⭐ **The part that does not depend on the unmeasured cancellation gain**: there
is nothing left for an arm to resolve at *any* size. The three deployment-shape
screens already pool to z +3.88, the ranking's all-screen posterior already
excludes zero, and the gene already ships on — so the only thing an arm can buy
is the chance of a reversal, which is what `buys +0.0` says. Even if this gene
turned out to cancel like `s7` and a 2,239-game arm reached 80% power, it would
be 2,239 games spent to re-confirm a call no rule in the repository disputes.
**Nothing runnable settles this gene on its own, and the three deployment-shape
screens already in the repository settle it together.**

### ⚠ `boundary`'s `needs` column read without its `buys` column is a trap

`python3 tools/genes.py boundary` prints **516 seat pairs — 172 games — for
this gene**, the smallest number in the table. That is not a cheap
confirmation. `arm_pairs_to_resolve` answers "how big an arm tips the
*combined* interval **if the arm reproduces the current pooled mean**", and
this gene's ledger posterior sits at z = 1.94, a hair under the line, so
almost any positive reading tips it. An arm of that size resolves **±4.05 pp**
— **8× the effect it would be used to certify**. Running it and reporting the
combined interval would be manufacturing a significance, with a tool's
blessing, out of 172 games of noise.

The tool already says so in the next column: **`buys +0.0`**. `--boundary`
sorts on the expected value of the arm against the gene's *shipped* state, and
a gene the evidence already likes that the genome already plays has only a
reversal to buy. `buildings-before-projects` sits 76th of 84 on that ordering.
**Read `buys` first; `needs` is only meaningful for a row `buys` has already
put near the top.**

### What did change: the size, not the sign

The +61 win column is a **discovery estimate**: it is the reading that
flipped this gene on, so it is selected on having passed, and §4's
`E[observed | gate PASS] > true effect` applies to it in full. The honest
deployment-shape figure is **+45 [+16, +73]** per 10,000 on-arm seats pooled
over the three standard screens, and the honest *unselected* figure is
**+25 [−12, +61]**. The +61 should not be quoted as this gene's effect size,
and §4's corollary — a replication that refutes a documented *size* must land
in the document that carries the size — is discharged by this paragraph.

### The rule, so the next agent does not repeat the pass

> **A single later screen reading `~` refutes nothing until its power against
> the pooled effect is stated.** Before calling a gene a failed replication,
> compute three things from artefacts that already exist: whether the two
> readings differ by more than their errors, the later screen's power against
> the *pooled* effect rather than against the discovery estimate, and the
> pooled reading over every screen that priced the gene. Only when those
> disagree with the shipped default is an arm owed — and then size the arm
> against the pooled effect, never against the discovery estimate, because
> sizing on the number selected for being large is how a confirmation ends up
> too small to confirm anything.

The two-line check for any gene, costing no games:

```sh
python3 tools/genes.py boundary | grep '<tag>'      # read `buys`, then `needs`
grep '`<tag>`' GENE_HEURISTIC_RANKING.md      # all-screen posterior, P(>0)
```

⚠ Applied to #2385's other two rows: `war-economy` and `air-surge` both
replicate at significance on the disjoint window, so neither was ever in
question. This section is only about the row that did not, and its conclusion
is that the row was mis-read, not that the gene was mis-shipped.

## Pre-registered: how a lane gene is judged

⚠⚠ **Fixed before the next screen, deliberately, so the axis is not chosen
after the numbers arrive.**

At the standing 250-turn Online clock, science and diplomatic victories land at
median **t283 and t285** — past the clock — so they are 1–2% of endings and
`docs/VICTORY_GENES.md` records **science 0/8** and **diplomacy 1/8** for
exactly that reason. A science or congress gene therefore **cannot pay through
the win axis at all**: the seat it would have carried to a science victory shows
up as a score win or a score loss instead. Judging such a gene by its win column
is not a strict test, it is a test of nothing.

**Who is a lane gene.** Discovered from the code, never listed: every gene whose
flag field `src/ai/advanced/victory_lane.rs` reads
(`tools/genes.py::lane_tags`). A gene joins the set by being a
lane gene, not by being written into a list that is complete the day it is
written.

**The rule, pre-registered.**

1. **The deployment choice is explicit.** A lane gene is on only when the
   pinned deployment genome names it, exactly like every other gene. Nothing
   below promotes anything automatically. `docs/GENOME.md` records what
   happened the one time selection ran on a correlate, and
   `docs/eval/README.md`'s rule stands: a screen's `*` is where to point an arm.
2. **The secondary axis is score share**, printed as *Share Δpp (z)* in
   `GENE_HEURISTIC_RANKING.md`'s lane table (the main ranking table keeps only
   `P(>0)` of the pooled columns). Its verdict is the screen's own `*`
   convention on that axis:
   `helps *` at share z ≥ 2, `hurts *` at ≤ −2, `~` otherwise.
3. **A lane gene whose share reading is `hurts *` is a removal candidate even
   with a positive win column.** The share axis is continuous and resolves an
   edge at a fraction of the games a win count needs; a lane gene that loses
   score share while its win column sits inside the band is losing, and the win
   axis at this clock cannot see it.
4. **A lane gene whose share reading is `helps *` with a win column inside the
   band is a candidate for a direct arm, never a promotion.** It is on the
   `--boundary` list like anything else.
5. **A lane gene resolved on neither axis after two screens goes to the bottom
   of the ranking with everything else** and is culled on the standing
   directive. Being hard to measure is not a reason to keep a gene; it is the
   reason its lane needs a clock it can finish on.

⭐ The former genome's own worst row is the case for this.
`governor-victory-lanes` read win z **+2.46** and share z **−15.92** on `p10`
— a recorded `conflict` — and #2294's single-column clause promoted it on the
+46 win column because the rule reads the win axis only. The first
standard-shape screen's **win** axis reads it at z **−15.37**, within half a
sigma of what the legacy **share** axis had already said. The 2026-08-24 cull
subsequently removed the gene under the explicit negative-Diff threshold;
`docs/gene_ranking_notes.md` carries the historical numbers.


## ⭐ THE CONTESTED FIELD (2026-08-24): a screen with something to deny

The screen above draws every seat's genome from one controller and reads a gene
as seats-on against seats-off. It is a good instrument for what it measures and
**structurally blind to what actually beats us**:

| ending | the standard screen | the live seat, against Firaxis' AI |
|---|---:|---:|
| diplomatic | 0–1% | **32 of 74 rival wins** — 19.6% of terminal games |
| culture | 11–18% | **27 of 74** |
| religious | 28–48% | 8 |
| domination | 0% | 0 |

Diplomatic and culture take **83% of every early loss on the live seat**, and
in the fieldless screen they barely happen. So every **denial** gene in the
tables has been priced against a field that never threatens the thing the gene
denies. That is not a hypothesis about the instrument; it is a mistake already
on the record. `congress_counter_leader`'s own field doc declines the
`world_leader` veto because a census found *"no diplomatic victory in 40 games.
There is no headroom there to take"* — a census taken headless, in a regime
where diplomatic victories do not happen at all, while on the live seat
diplomacy is the single largest killer. Two counter flags are off on that
reasoning.

`--contested` is the instrument that can ask the question. **It is an added
mode, never a redefinition**: `gene_screen --games N --out rows.jsonl` still
plays exactly the screen this document opens with, every recorded column keeps
comparing, and a contested batch is refused as a ledger source.

### What it does

| leg | contested | the screen |
|---|---|---|
| majors | 6 | 6 |
| **pinned pursuers** | **2 — one `diplomatic`, one `culture`** | none |
| measured seats | **4 drawn genomes** | 6 drawn genomes |
| **native scored competitions** | **on** | off |
| map, size, city-states, speed, clock, lanes, civ shuffle | unchanged | unchanged |

A pinned seat is `AdvancedAi::new()` — the deployment genome, the rival the
agent actually meets — handed to `AdvancedAi::retarget(lane)`. That is the same
call the rollout planner and the retired `live_target_<lane>` arms used, so the
pursuit is the controller's real victory-lane behaviour and not a label:
`victory_focus` resolves to the assigned lane, and the congress ballot, the
Great Person race, the policy deck, the culture spending pass and the space race
all read it. A pinned Diplomacy seat is also the only kind of seat that scores
`world_leader` outcome A **on itself** at 1,000 — the branch that nominates an
empire for the +2 Diplomatic Victory Points that decide that lane.

Three properties are load-bearing and each is a test:

1. **The pinned seats are not measured.** No row is written for them. They are
   the threat, not the observation, and mixing a pursuer's row into a denial
   gene's arms would price the gene on the seat it is not for.
2. **The pinned positions rotate with the game index.** Seat position is not
   neutral on this board — the note on `--stock-civs` records seats 0 and 2
   winning twice as often as seat 3 whoever sat there — so a fixed pin would
   confound the field with the chair.
3. **The field is constant across the batch.** It draws no genome, so it adds
   no variance to any gene's contrast.

⚠ A fourth was **tried and reverted**. Seating the pursuers with the seven
victory-lane opt-ins — the deciders that read the raced lane, all of which ship
off — is the obvious way to make a pursuer race properly, and it measured
*worse*: the pursuers held their own lane's lead in 4 of 35 games against 8 of
27 for the deployment genome, and neither field ever won a game.
`--contested-field-genes lanes` keeps it behind a flag;
`CONTESTED_FIELD_GENES` in `gene_screen.rs` carries the arithmetic.

### The two boards are the same maps, seat for seat

`draw_genome` is keyed on `(start_seed, game, players, seat)` and the map on the
seed, and none of those move when a field is pinned. So a contested batch run at
the same `--start-seed` as a fieldless one is **the fieldless batch with two of
its six seats replaced**: the same maps, the same civilizations, and the four
measured seats carrying the same drawn genomes they carried without the field.
Nothing else differs, which is what makes a before/after census a measurement of
the field rather than of two unrelated batches.

### Why native competitions come with it

⚠ **The diplomatic lane needs a route to 20 points to exist at all.** A native
CIVVIS game's Diplomatic Victory Points come from the congress (±2 from the
Modern era), three wonders that 31 of 32 diplomatic games finish none of, and
two Future-era tree nodes worth 1 each. The competition sources that pay through
the whole second half of a real game — and that make the live board's diplomatic
victories land at a median of turn 234 — are `Game::native_competitions`, which
**ships off**. Pinning a seat to a lane it has no route to finish is the
cosmetic version of this feature, so `--contested` turns the flag on.

This needed no engine change: `native_competitions` is a field on `Game` that
`civvis simulate --native-competitions` already sets, and the screen sets it the
same way. It also gives `competition-victory-points` the first regime it can
fire in — see the debt recorded at the bottom of `GENE_HEURISTIC_RANKING.md`.
`--native-competitions` without a field is available on its own, and the census
below is the reason to reach for it.

### ⚠⚠ It is refused as a ledger source, and that is the whole safety property

A contested batch differs from the standard screen in **no map leg at all** —
same players, map, size, city-states, speed, clock, lanes and civ shuffle. Two
header legs are what tell them apart, `contested_field` and
`native_competitions`, and both `shape_of` in `gene_screen.rs` and `FIELDLESS`
in `tools/genes.py` refuse on them. Without that check a contested batch would
read `standard` and pool with the ledger, re-pricing a hundred genes against a
board none of them was measured on.

⚠ The leg is `contested_field`, not `field`. Every header the retired paired
designs wrote already carries a `field` — the name of the agent the treated seat
played against — and nine of them are recorded sources; naming the new leg
`field` reclassified all nine and `tools/genes.py check` reported drift on the
ledger's own history. The gate caught it; the name is the fix.

### The standard screen still plays the same games, checked rather than argued

Fieldless, `pinned_seats` pins nobody and `native_competitions` is set to the
`false` it already was, so nothing about a standard game changes. That is an
argument, and the repository's rule is that an argument is not a measurement, so
it was run: `origin/main`'s `gene_screen` and this one, built from the same tree
and the same lockfile, played the same **6 games** — seeds 77000000..77000005,
bare defaults, `--genes strike-opening` — and every one of the 24 fields both
binaries write was compared on all **36 rows**. **0 rows differed.** The rows do
gain five new columns, all `#[serde(default)]` end-of-game reads that no
simulation consumes.

### What the rows carry now

`dvp` and `rival_dvp` (this seat's Diplomatic Victory Points and the best other
major's, against the 20 a diplomatic victory needs), `tourists` and
`rival_tourists` (visiting tourists, what a culture victory is decided on) and
`domestic` (this seat's domestic tourists — the bar a culture pursuer has to
clear, because `check_culture_victory` has no fixed threshold). All
`#[serde(default)]`, so every earlier file still analyses, and the census that
reads them prints on a fieldless batch too — so the screen's own answer to *"was
anybody even racing?"* is visible beside the contested one rather than argued.
The analysis JSON carries the same counts in an `endings` block, so a committed
artifact proves its own census instead of leaving it in a terminal transcript.

### `--analyze --denial`: the axis a denial gene is actually read on

The win column answers *"does this seat win more"*. A denial gene is not for
winning more; it is for stopping somebody else winning, and on a six-player
board those are different numbers — a denial that works hands the game to one of
the four empires that are not us about four times in five, and the win column
cannot tell that from nothing happening. `docs/FIDELITY.md` records the live
seat losing 107 of 299 terminal games to a rival's victory, **15 of them while
leading on score**; that is the axis those games live on.

`--denial` prints, per gene, the change in how often the seat **lost** to a
rival's victory of each kind that actually ended games in the batch, estimated
exactly like the win column — seats-on minus seats-off, errors clustered by game
— so it is read with the same bars and the same warning: a hundred genes at
|z| ≥ 2 flag about 4.5 of them by chance.

### What it can and cannot see

**Can.** Whether a gene changes how often the seat loses to a rival's culture or
diplomatic victory, on a board where those endings actually happen; whether a
gene helps or hurts a seat that is under that pressure; and — for the first time
— `competition-victory-points`, whose branch no fieldless screen can enter.

**Cannot.**

- **It is not the ledger.** No column here moves a default. The explicit pinned
  deployment genome (`docs/gene_ledger.json`, `tools/genes.py`) is unchanged,
  and this board is refused as a source by construction. What
  a contested reading is for is deciding whether a gene deserves a direct arm,
  and for catching the opposite error: a gene declined on a census taken where
  the lane it denies cannot complete.
- **It does not make the field an equal.** A pinned seat trades the adaptive
  planner for one lane, and `assess` still returns `Expansion` for it while it
  is short of cities — measured at 19.7% of a diplomatic seat's turns and 20.6%
  of a culture seat's (`src/ai/advanced/victory_lane.rs`). In the census below
  the pursuers won **0 of 62** contested games across both field genomes. They
  are lane-shapers, not stronger players, and a reader should size their effect
  from the census rather than from the intent.
- **It cannot price a gene that has no gene row.** `congress_counter_leader` —
  the flag whose own doc carries the "no headroom" finding — has no `enable`/
  `disable` pair and no row in `src/ai/advanced/genes.rs`, so `gene_screen`
  cannot vary it at all, on any board. Registering it is a separate change to
  the registry and is the obvious follow-up. `congress_counter_votes` is
  screenable and is what this round priced.
- **Four measured seats, not six.** A contested game yields two thirds of the
  rows a fieldless one does at very nearly the same price; the cost section
  below turns that into the number to budget from.

### The census: what changed on the board

⚠ Read the n before the percentages. These are **tens of games**, taken on a
host shared with the rest of the fleet at one-minute load averages between 65
and 130, and they fix directions and orders of magnitude — not rates. Arms A, B
and C are the same 74×46 continents board at Online's 250-turn clock with the
same five congress genes screened, all started at `--start-seed 92000000`, so
their maps and their measured seats' drawn genomes are identical and only the
two rival chairs and the competitions move. Arm D moves one further leg — the
clock — and runs on its own seeds, 94000000..94000023.

| arm | games | score | religious | culture | **diplomatic** | science |
|---|---:|---:|---:|---:|---:|---:|
| **A** fieldless — *the standard screen* | 35 | 66% (t250) | 14% (t170) | 11% (t224) | **0%** | 9% (t243) |
| **B** fieldless + native competitions | 30 | 60% (t250) | 20% (t236) | 13% (t224) | **3%** (t245) | 3% (t247) |
| **C** contested — two pursuers + competitions | 27 | 37% (t250) | 44% (t206) | 11% (t223) | **4%** (t246) | 4% (t243) |
| **D** contested at a **400**-turn clock | 24 | 0% | 25% (t182) | **25%** (t238) | **8%** (t305) | 42% (t276) |

Games in which **some empire reached the 20 Diplomatic Victory Points** a
diplomatic victory needs: **A 0 of 35 · B 1 of 30 · C 1 of 27 · D 2 of 24** — the `endings` block of
each artifact carries the same counts, so the table can be checked against its
own evidence rather than trusted.
The best total any empire reached in arm A was **19**.

Three things fall out of that table, and the third is the one that was not
expected.

**1. Native competitions are what open the diplomatic lane, and the pins are
not.** Arm A never reaches 20 points in 35 games and never ends
diplomatically. Arm B — the same 30 maps, the same measured seats, *no field at
all*, competitions on — crosses 20 and produces this instrument's first
diplomatic ending. Arm C adds two committed pursuers on top and produces the
same 1 game in 27. ⚠ At **tens of games** the pins' contribution is
**unresolved**, not zero, and saying otherwise would be the exact error this
mode exists to correct — but nothing here yet shows the pins buying a
diplomatic ending that the competitions had not already bought. **For a
diplomatic-denial question today the cheaper instrument is
`--native-competitions` with no field**: it measures six seats a game instead
of four, on a board where the lane completes.

**2. The pins do change the board, and one of the changes is a bias.**
Religious endings run 44% in arm C against 14% in arm A. That is what pinning
two of six empires out of the faith race does — the remaining four contest it
against two seats that will not, and the pursuers' cities are conversion
targets. A religious-denial gene must therefore not be priced on a contested
field, and any gene read there should be read against arm B rather than arm A.

**3. The 250-turn clock is what binds the diplomatic lane, not the content.**
Arm D moves one leg — the clock — and the diplomatic ending lands at **turn
305**, fifty-five turns past the standard clock, while culture triples to 33%
and score endings vanish. `docs/FIDELITY.md` records a rival's diplomatic
victory on the live seat landing at a median of turn 234 and never before 202;
natively the same lane lands at a median of t285. A 250-turn screen sees the
**edge** of this lane, and a longer clock is the only thing that shows the whole
of it. ⚠ That is a description of what the instrument can see, **not** a
proposal to move the standard screen: 250-turn Online is the operator's
standing regime and a game that reaches the clock is a score victory.
### The first denial gene priced on a board that threatens something

`congress_counter_votes` backs the ballot opposing the empire closest to
winning with everything the treasury can spare. It ships **off**, and the
reasoning that keeps its sibling off is the sentence in
`congress_counter_leader`'s field doc: the `world_leader` veto *"already lands
95–98.5% of the time with **no diplomatic victory in 40 games**. There is no
headroom there to take."*

⚠ **`congress_counter_leader` cannot be priced by this or any screen.** It has
no `enable`/`disable` pair and no row in `src/ai/advanced/genes.rs`, so
`gene_screen` cannot vary it on any board. Registering it is a separate change
to the registry and is the obvious follow-up; `congress_counter_votes` is the
screenable half and is what was measured.

Every board, same gene, same five-gene draw, seats and interval beside each
number:

| board | seats | win Δ | 95% CI | z | Δ in *lost to a rival's diplomatic victory* |
|---|---:|---:|---|---:|---|
| A fieldless (the screen) | 210 | +7.0 pp | [−2.6, +16.7] | +1.42 | **no such column — 0 games ended that way** |
| B fieldless + competitions | 180 | +1.5 pp | [−8.7, +11.7] | +0.29 | −0.87 pp (z −0.88), base 2.8% |
| C contested | 108 | −0.0 pp | [−15.9, +15.9] | −0.00 | −2.50 pp (z −1.03), base 2.8% |
| C′ contested, lane-gene pursuers | 140 | −7.1 pp | [−21.0, +6.7] | −1.01 | (no diplomatic ending in this arm) |
| the ledger's standard screen (#2362) | 23,622 | −0.25 pp | — | −0.83 | — |

**Every one of those is unresolved and every interval contains zero.** Nothing
here promotes or demotes anything, and a reader who takes the +7.0 pp as a
result would be repeating the mistake this section is about. What the table
does establish is the thing the brief was written to test:

- **On the standard screen this gene has no denial axis at all.** Not a small
  one — *none*: the column cannot be computed, because in 35 games no seat ever
  lost to a rival's diplomatic victory and no empire ever reached 20 points.
- **On a board where the lane completes, the axis exists and its sign is
  denial** on both such arms (−0.87 and −2.50 percentage points), at a base
  rate of 2.8% that tens of games cannot resolve.

So the *"no headroom"* finding does **not** survive as evidence — not because
the gene was shown to help, but because the census that produced it could not
tell "no headroom" from "no lane", and the control now says which it was. Two
counter flags are switched off on that reasoning, and the instrument that can
re-ask the question exists as of this document. **What it needs is n**: at the
2.8% base rate these arms produce, resolving a denial of a third of that lane
at 80% power needs on the order of ten thousand seats, which is one overnight
batch on a quiet host and not a claim anybody should make from thirty games.
### Cost: 1.18× a game, 1.76× a measured seat

Measured as **CPU seconds** (`user + sys`, not wall clock), 12 games an arm,
the full default screened gene set, `--jobs 8`, the two arms back to back on
the same seeds (91000000..91000011):

| arm | CPU-s per game | CPU-s per **measured seat** |
|---|---:|---:|
| fieldless | 38.6 | 6.44 (6 seats a game) |
| contested | 45.4 | **11.35** (4 seats a game) |
| | **+17.6%** | **+76.4%** |

⚠ **The per-seat number is the one to budget from.** A contested game costs a
fifth more and yields two thirds as many rows, so a contested seat costs
**1.76× a fieldless one**. Arm B — `--native-competitions` with no field —
keeps all six seats and is the cheap way to buy the diplomatic lane.

⚠ **Provenance for the numbers themselves.** Taken on `mbp-m5-max-128` with the
one-minute load average moving between **19.9 and 38.0** across the two arms
(recorded in `target/screens/cost.load` at run time), on a host shared with the
rest of the fleet. CPU time is far less sensitive to scheduling than wall clock
and both arms were measured minutes apart under the same conditions, so **the
ratio is the reusable number**; the absolute figures are **not** comparable
with the ~52 CPU-s/game recorded earlier in this document, which was a
different commit on a quiet host. 12 games an arm is a cost probe, not a cost
census.

### The artifacts

Every number above is read out of a committed analysis, and each carries its
own `endings` block, its build stamp and its pre-registered size:

| arm | file under `docs/gene_screens/` |
|---|---|
| A fieldless control | `2026-08-24-fieldless-control-for-the-contested-field.json` |
| B competitions, no field | `2026-08-24-native-competitions-without-a-field.json` |
| C contested | `2026-08-24-contested-field-pursuers-on-the-deployment-genome.json` |
| C′ contested, lane-gene pursuers | `2026-08-24-contested-field-pursuers-with-the-lane-genes.json` |
| D contested at 400 turns | `2026-08-24-contested-field-on-a-400-turn-clock.json` |

Arm A reads `"shape": "standard"` and should — it **is** the screen, played on
35 games as the control, and that is exactly what makes it a valid "before". It
is a 210-seat partial run of a 360-seat pre-registration and says so; nobody
should record it as a source. The other four read `"shape": "legacy"`, and
`tools/genes.py` refuses each of them at the write path — the contested three on
`contested_field`, arm B on `native_competitions` alone.

## ⭐ Rotating victory masks: `--victory-mask rotate:N` (2026-08-25)

The standard screen leaves all six lanes live in every game. On this board
science and diplomatic victories land past the clock (median t283 and t285)
and religious conversion decides most of the games that end early, while the
live Civilization VI ladder loses **diplomatic 32 : culture 27 : religious 8 :
science 4 : domination 1**
(`docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md`).
So a gene for a lane nobody finishes is priced on a board where its lane never
decides anything, and a gene for the lane that does decide is priced against a
board where that lane is always open. Restricting `--victories` was tried for
the war genes and became a second regime whose columns never pooled with the
six-lane ones; it is a probe.

The mask is the version of that idea the ledger can hold. **Per game,
deterministically from the game seed, `rotate:N` closes N of the five real
conditions (science, culture, religious, diplomatic, domination); score is on
in every game — it is the clock.** The C(5,N) N-subsets are enumerated once in
a fixed order and the game on `seed` plays subset `seed % C(5,N)`, so a
consecutive seed window plays every mask an equal number of times and every
lane is closed in exactly N/5 of the games. `rotate:2` — the intended use — is
ten masks at a tenth each, every lane open in 60% of games.

| leg | what a rotating batch records |
|---|---|
| header `victories` | the **batch-level** set, all six — unchanged |
| header `victory_mask` | `rotate:2` |
| header `victory_mask_games` | the games this segment pre-registered per mask, from its seed window, before the first game |
| row `victories_off` | the lanes this seat's game closed, sorted (`["culture","science"]`); absent on an unmasked row |

**It is the standard shape.** `shape_of` in `gene_screen.rs` and `tools/genes.py`
read `victories` as the batch-level set, and across a rotating batch every lane
is live and every game still ends on score at the clock, so the batch pools
with the ledger like any other; `tools/genes.py` records `victory_mask` on the
source as provenance, not as a leg. A `--victories` restriction is a different
world and stays a probe. The mask cannot be combined with a contested field (a
pinned pursuer would chase a closed lane in some games), and a rotation must
leave at least one real lane open every game.

**Reading it.** `--analyze` prints a *Victory masks* section (and writes
`victory_masks` into the `--json` summary): games per mask, games per lane
open/closed, and for every lane gene **its win Δ with its own lane OPEN against
CLOSED**, each estimated on the subset exactly as the main table is (clustered
by game; the two subsets share no game, so the difference's error is the root
sum of squares). Which lane a gene is read on comes from the registry's own
words: `lane-congress-ballot`, `lane-congress-favor` and
`competition-victory-points` → diplomatic; `lane-culture-spending` → culture;
`lane-space-race` → science; `holy-lane-parity` → religious; the remaining
`lane-*` genes (`lane-great-people`, `lane-policy-deck`, `lane-commit`)
substitute whichever lane the seat is racing at one decider, so they are read
on all five. A Δ that is larger open than closed is the lane paying; one that
is the same either way is the gene paying through score share or not at all.

The 10-game fires run (`--games 10 --jobs 8 --victory-mask rotate:2`, seeds
26081900..26081909) played each of the ten masks exactly once —
`culture+diplomatic×1 · culture+domination×1 · culture+religious×1 ·
culture+science×1 · diplomatic+domination×1 · diplomatic+religious×1 ·
diplomatic+science×1 · domination+religious×1 · domination+science×1 ·
religious+science×1` — every lane open 6 / closed 4, and the analysis read
`standard`. Ten games price nothing; the split is a reading for a batch of
thousands.

### ⭐ An explicit cycle: `--victory-mask cycle:MASK,MASK,...` (2026-12-11)

`rotate:N` can only close every N-subset at equal shares, so it closes
Science, the lane the live seat races, as often as Diplomatic. `cycle:` names
the masks instead. The game on `seed` plays entry `seed % count`. Each entry is
the lanes it closes, joined with `+`, and `none` closes nothing. A repeated
entry weights its mask. The intended use mirrors Home's three 6P Elo columns,
which are the live Lv 8 testing kinds:

```
gene_screen --victory-mask cycle:none,diplomatic,diplomatic+religious ...
```

That is a third of the games with every lane open, a third with no
Diplomatic, and a third with no Diplomatic or Religious. Why, read from the
continuous batch of 2026-12-11 (20,340 seats, all lanes open in every game):

- A Diplomatic victory ended 28.5% of the games, and a Diplomatic-lane seat
  won 32.5% against 16.7% by symmetry. The live 6P testing kinds turn
  Diplomatic off in two of three columns, and the 12-08 improve arm plays only
  the no-Diplomatic, no-Religious kind. So more than a quarter of the screen's
  selection pressure went to a race those games never hold.
- Genes that act only with Diplomatic off (`army-edge-raids-the-neighbour`,
  the closing-ballot and statue-road reads, and others) never fired:
  `raid_wars` was 0 on every row. The screen could not price them at all.

A seat whose drawn target is closed in its game plays as an unassigned seat
(`active_victory_target` filters by the game's conditions), as it would live.
A cycle must have at least two entries, every lane must be open in at least
one entry, and no entry may leave only score open. So every lane stays live
across the batch, and a cycling batch keeps **the standard shape**, exactly
as a rotation does. `victory_mask` is provenance, not a field leg
(`DEPLOYMENT_FIELD` in `tools/genes.py`), so a cycling batch pools with the
ledger and raises no `field_drift`. The header records the cycle's id with
each mask's lanes sorted (`cycle:none,diplomatic,diplomatic+religious`).
`victory_mask_games` pre-registers the games per mask, and every row carries
its own `victories_off`, so `--analyze`'s *Victory masks* section reads a
cycling batch the same way it reads a rotation. The continuous batch decides
the mask per batch, never mid-batch, because a batch's segments must share a
header. It plays this cycle unless its `--victory-mask` says otherwise
(`tools/continuous_batch_scheduler.py`, `VICTORY_MASK`).

### Who wins, by the lane a seat was dealt: `endings.by_target` (2026-12-11)

Every `--analyze --json` report records, under `endings`, each dealt
lane's seats, wins, win share and the victories those wins came by
(`by_target`). The lane is the one `--target-mix` dealt the seat, and
`civvis` is the unassigned seat that picks its own. Once a victory mask
closed a lane in some game, the report also records the same figures within
each mask (`by_mask_target`). The Tournaments page shows the newest report's
table ("Who wins, by the victory a seat aims for", `beta/self_play_page.py`),
a column for each mask.

Over the 125,000 seats of the 12-08 to 12-11 batches, against 16.7% by
symmetry, the lanes won:

| Lane | Win share | Note |
|---|---:|---|
| Diplomatic | 33.4% | |
| Unassigned | 22.1% | 652 of its wins Diplomatic |
| Science | 19.7% | |
| Culture | 14.2% | |
| Domination | 10.9% | every win by Science |
| Religious | 10.6% | |
| Score | 6.0% | |

So a gene's pooled verdict mostly reflects the lanes that already win.

### Each gene within each mask: `genes_by_mask` and `--analyze --mask KEY` (2026-12-11)

A masked batch's `genes` table pools its masks, and they are different games.
With Diplomatic and Religious Victory closed, the live Lv 8 six-player kind,
Science ended 244 of the first 291 games of batch `20261211T212733Z-0d0b`. The
runner-up held four or more space projects in half of them, and the winner's
median lead was 6 techs. With every lane open, Science ends about half of the
games. A gene that pays only where the live seat plays can read flat in the
pool.

- The `--json` report carries `genes_by_mask`: per mask key (`none`,
  `diplomatic`, `diplomatic+religious`), that mask's `games`, `seats`,
  `overall_win`, and per gene `n_on`, `n_off`, `win_delta_pp`, `win_se_pp` and
  `win_z`. Each is the same cluster-aware contrast as `genes`, run on that
  mask's games alone. It is `null` for a batch no mask touched.
- `--analyze ROWS --mask diplomatic+religious` keeps only the games that
  closed exactly those lanes, so every table (the gene table, `--by-civ`,
  `--denial`) reads that kind of game alone.

With the three-mask cycle, a third of each batch is the live kind. At 10,000
games a batch, a gene on in 75% of seats resolves about ±1 pp inside one mask
per batch.

## ⭐ The majors' rung: `--difficulty` and `--difficulty-rotate` (2026-08-25)

The difficulty is the AI handicap every major seat plays with — the yield,
combat, experience and era-boost bonuses of `data/difficulties.json` — and
every screen so far played the engine's Prince default while the live
Civilization VI verification ladder plays Emperor and above. Two flags now
name the majors' rung, and the barbarian seat keeps its own rung
(`SCREEN_BARBARIAN_DIFFICULTY`, Deity) whatever the majors play. New normal
games use the sixth named rung, Emperor, as the barbarian default; tournament
games still use their explicit Deity setting. New headers record
`barbarian_difficulty` and analysis refuses to merge segments with different
recorded barbarian rungs. Historical headers without that field remain
explicitly unrecorded, not retroactively labeled Deity. Keep existing
Immortal batches separate from new Emperor-default batches.

`--barbarian-difficulty RUNG` (2026-12-26) plays the Barbarians at another rung,
for a probe that stands for a table below Deity. A batch played with it is a
probe: the ledger does not take it. At the filmed Hot Seat tables, which play
Prince, 30 of our seats lost 0.83 Builders and 0.17 Settlers each to Barbarians
in a whole game. The same line-up on 80 simulated maps had lost 3.97 and 0.62 by
turn 151 with Deity Barbarians, and 2.70 and 0.48 with Prince ones, which also
killed half as many of our units (1.7 against 3.4 a seat).

**What the Deity rung means changed on 2026-12-13.** Until then it set the
raid band and the spawn rate, and the Barbarians fought with the first half of
the leading seat's technology count: on a board of six Prince seats, whose
leader knows 30 technologies at Online turn 100, that is Ancient and early
Classical units where a live Deity table's camps raise Musketmen and Line
Infantry. The rule is now the shipped one, a technology is
theirs once half the majors know it, and the Deity rung adds the clock of a
live Deity table (`barb_field_techs` in `data/difficulties.json`), because no
major on a tournament board plays Deity. On the same 24 seeds a seat's units
lost to Barbarians went from 3.1 to 8.6 a game and its Science at turn 150
from 151 to 131; a live Deity game costs the seat 7.2
([DEITY_FIELD.md](DEITY_FIELD.md)). The header's `barbarian_difficulty` reads
`deity` on both sides of the change, so a gene whose value depends on the
Barbarians (`builders-work-through-raiders`, for one) is compared across that
date by the header's `build`, not by the rung.

The majors' flags remain independent:

- `--difficulty emperor` — one rung for every game; the header records
  `difficulty: "emperor"` and every row carries `difficulty`.
- `--difficulty-rotate king:1,emperor:2,immortal:1` — a weighted list drawn
  **per game from the seed**: the weights are laid end to end and the game on
  `seed` takes the rung at `seed % total`, so a consecutive seed window plays
  each rung in exactly its share (250 / 500 / 250 of a thousand games for that
  list). The header records `difficulty_rotate` and `difficulty_games` (the
  games this segment pre-registered per rung, from its seed window, before the
  first game); each row carries the rung its game played.

Both are **provenance, not a shape leg**: `shape_of` in `gene_screen.rs` and
`tools/genes.py` do not read them, and `tools/genes.py` records `difficulty`
and `difficulty_rotate` on the source (`RECORDED_WHEN_SET`, written only when
present, so every record made before them stays byte-stable). A row without
the field was played at the Prince default and `--analyze` reads it so.

**Reading it.** When a batch rotated (or its rows carry more than one rung),
`--analyze` prints a *Difficulty rungs* section and writes `difficulty` into
the `--json` summary: games per rung in ladder order, and **the top ten genes
by |win Δ| read on every rung separately** — the same subset estimate as the
main table, clustered by game. A gene whose sign holds on every rung pays at
every handicap; one that flips is a gene for one rung.

## ⭐ The rival mix: `--rivals firaxis-mix` (2026-08-25)

The standard screen's opposition is the other drawn genomes, so every effect
is averaged over random opposing genomes from the same controller — the right
instrument for "does this gene help against the ecosystem", and a blind one
for "does it help against a rival that is not us". With `--rivals firaxis-mix`
**one major seat per game plays a fixed opponent instead of a drawn genome**.
Its chair rotates with the game index (as a contested pin does, so no position
is always the rival) and its kind rotates per game from the seed, one third
each:

| kind | the seat |
|---|---|
| `legacy` | `AdvancedAi::legacy()`, the frozen anchor |
| `firaxis-mix` | the **stock** agent (`AdvancedAi::new()`: the six `Production` genes and `Weights::default().city_target` 4 — ⚠ *not* the deployment genome since #3749, 2026-09-24, whatever this row said before) retargeted at one lane drawn in the shares the live Civilization VI ladder lost to in August — **diplomatic 32 : culture 27 : religious 8 : science 4 : domination 1** (the Hall of Fame census, `docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md`); 72 consecutive firaxis-mix games play each lane exactly its share |
| `random` | a genome with every screened gene on at one half, drawn by the screen's own draw — under `--deployment-genome`, where nothing is screened, exactly the deployment genome |

**The rival seat is not measured.** Its row is written with `kind: "rival"`
(and `rival_mix` naming the kind, `rival_target` the lane a firaxis-mix rival
pursued), so every estimator — all of which read `kind == "game"` — skips it;
every measured row of the game says `rival_mix: "measured"`. The header
records `rivals: "firaxis-mix"` and `rival_games` (games pre-registered per
kind), and `target_seats` counts measured seats only (five a game). The mix is
provenance on the source, not a shape leg (`RECORDED_WHEN_SET` in
`tools/genes.py`); it cannot be combined with a contested field.

**Reading it.** `--analyze` prints a *Rival mix* section (and `rival_mix` in
the `--json` summary): games and rival wins per kind — the anchor's and the
lane-pursuer's own win rates are a census of the opposition — and **every gene
past the family-wise bar read on the three kinds apart**, with `agree` when
every kind's sign is the whole batch's and `SPLIT` when a gene pays against
one rival and not another.

### ⭐ Handicapped rivals: `--handicap rivals --rival-chairs N` (2026-09-08)

`--difficulty emperor` hands the rung's bonuses to **every** major alike,
because the screen declares no seat human — six equally boosted seats, which is
not what the live Civilization VI seat meets: there *we* get nothing at Emperor
and every rival AI gets +16% science/culture, +40% production/gold and the
bonus start units. The recipe for that shape is

```
gene_screen --games N --difficulty emperor --rivals firaxis-mix --handicap rivals --rival-chairs 5 --out rows.jsonl
```

`--handicap rivals` puts every measured seat in `GameOptions::handicap_exempt`
(a set of its own, not `human_seats`, which is a person's chair everywhere
else), so only the rival chairs play with the rung; `--rival-chairs N` seats
`N` consecutive rival chairs from the rotating rival index (at most
`players - 1`, so one measured seat against five handicapped rivals in a
six-player game), every chair of a `firaxis-mix` game drawing its own lane
slot so the batch still plays each lane its share. Both need `--rivals`; the
default `--handicap all` is the batch as it was. **The rival chairs are
unmeasured** (`kind: "rival"`, as above), and the header records `handicap`
and `rival_chairs` beside `rivals` — provenance `tools/genes.py` records on
the source (`RECORDED_WHEN_SET`) and `--analyze` refuses to merge across.

**Read such a source on its own.** `wins_per_10k` in `tools/genes.py` prices a
win column against the 1-in-`players` a seat takes by chance, and
`column_estimate`'s docstring says when that column and the on-off difference
coincide: only while the arms are symmetric about chance, which every all-seats
self-play source is. One measured seat against five Emperor rivals is not —
both arms sit far below 1/6, as the single-seat probe `2026-08-20-s2` did — so
a win column from a `--handicap rivals` source is a statement about the seat
against handicapped rivals, **not comparable to the self-play columns** beside
it; the on-off difference (`win_delta_pp`, what the posterior reads) is the
statement about the gene. The arithmetic is deliberately unchanged.

### ⭐ The faithful field: `--rivals firaxis-faithful` (2026-10-31)

**Why.** The mix's three kinds are three different opponents, and only one of
them looks like the live Immortal field. On the 49-game Immortal culture screen
of 2026-10-30 (`--rivals firaxis-mix --handicap rivals --rival-chairs 3`, 4p
50x32) the measured seat won **12/17 against the stock `firaxis-mix` chair,
4/16 against `legacy` and 0/16 against `random`** — which under
`--deployment-genome` is the deployment genome. The live Lv 7 seat won 0 of ~20
culture seats. Per-turn rival means against the 4p Tiny live census (53
Immortal Pericles seats, 2026-10-30):

| rival mean | t80 cities / pop / production | t80 wonders | t150 cities | t150 science |
|---|---|---:|---:|---:|
| live Immortal | 6.0 / 45 / 134 | 3.7 | 9.3 | 214 |
| stock (`firaxis-mix`) | 3.3 / 22 / 76 | 0.2 | 4.3 | 90 |
| `legacy` | 3.3 / 23 / 75 | 3.4 | 4.8 | 134 |
| deployment genome (`random`) | 8.5 / 55 / 281 | 4.3 | 11 | 299 |

The stock chair never passes five cities and leaves the wonders to us (our
native culture wins held a median 13.5; the live seat holds 0–1 to turn 175).
Its lane draw is blocky too: `firaxis_mix_target` indexes a 72-slot sequence by
`seed / 3`, so 96 consecutive seeds all play the diplomatic lane, and every one
of that screen's 51 `firaxis-mix` chairs did.

**What it seats.** Every rival chair of every game — no rotation — plays the
deployment genome, each gene at its ledger default read from the registry
(`faithful_genome`), not from the table `--live-genome` rewrites, and built by a
constructor that takes no genome (`faithful_rival_seat`): nothing an arm drew
reaches the opposition. Each chair's lane is hashed from (seed, chair) over
`LIVE_IMMORTAL_LANES` — **science 390 : culture 59 : religious 6 : own choice
50**, what beats the live seat on the six-player Small Deity games with every
victory on (technology 390, culture 59, religious 6 of 455 rival wins,
2026-11-20..12-11; re-fit 2026-12-15 from the first fit's 9 : 6 : 4 : 2 of 19
Immortal Tiny wins, whose religion chairs won the proxy by religion in 6-9 of
30 games against live Deity's 1%) — so a short batch already plays the census
and the chairs of one game split. An own-choice chair is not retargeted. Rows say `rival_mix:
"firaxis-faithful"` and `rival_target` (`own-choice` for an untargeted chair);
the header says `rivals: "firaxis-faithful"`, so `tools/genes.py` records it
and `--analyze` refuses to merge it with a `firaxis-mix` source.

**The live shape.** Since 2026-10-31 the live lane is six players on Continents
`MAPSIZE_SMALL` — 74x46 and 9 city-states (`CIV6_MAP_SIZES` in `crates/civvis-rules/src/setup.rs`,
`(6, 9)` in `tools/civ6_play.py`) — which is **the screen's own default board**,
so no shape flag is needed:

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --difficulty immortal --target-mix diplomatic --deployment-genome --trace --out rows.jsonl
```

(`--difficulty deity` for the 30% Deity rung; drop `--deployment-genome` and
add `--genes …` to screen.) The Lv 7 corpus above was 4p Tiny Pangaea —
`--players 4 --rival-chairs 3 --width 60 --height 38 --city-states 6 --map
pangaea` — for re-reading it.

**The live duel** (2026-12-22). `--rivals` seats a two-player game too: one
rival chair and one measured seat, which changes chairs with the game index.
It asked for three players until then, so the live 2-player setup (Pangaea
Duel, only Conquest and Score on) had no screen, while the live seat stood at
2 of 40 there against RHAI v5. The recipe:

```
gene_screen --players 2 --width 44 --height 26 --city-states 3 --map pangaea \
  --turns 250 --victories domination,score --target-mix domination \
  --rivals firaxis-faithful --handicap rivals --rival-chairs 1 \
  --rival-mod rhai-5-live --rival-live-yields --rival-host-tactics \
  --rival-luxury-sales 60 --rival-peace-rate 65 --rival-war-pace 120 \
  --difficulty king --trace --out rows.jsonl
```

**The rival's wars, 2026-12-27.** In a duel the chair opens wars on a clock
fitted on the 64 live duels against v5, and 120 plays it as it stands
([the numbers](gene_screens/rival_war_pace.md#a-duel-has-its-own-clock-2026-12-27)).
Before, King duels saw almost no war opened in turns 110 to 139. Rows from
before that day are another field: do not pair them with new ones.

**Corrected on 2026-12-25.** The recipe here before had neither
`--rival-live-yields` nor the live army, and its rival made about twice what a
real one does. Medians at Emperor, 40 games a column against the 28 live RHAI
duels of December (these screen games had the goal `civvis`):

| Emperor | Live | Before | Now |
|---|---:|---:|---:|
| The rival's Science, turn 50 / 100 | 31 / 94 | 66 / 193 | 38 / 111 |
| The rival's Production, turn 50 / 100 | 77 / 250 | 182 / 689 | 92 / 298 |
| The rival's military strength, turn 100 | 1,070 | not read | 1,014 |
| First war, turn | 86 | 58 | 76 |
| Our wins | 0 of 28 | 0 of 40 | 1 of 40 |

**Corrected again on 2026-12-27: read this first.** Half of the 128 "live RHAI
duels" the duel's rival was fitted to were against RHAI 3.2.8 (`rival_mods`
says `rhai`), half against v5 (`rhai-5`), and v5 is far stronger. The rival's
army is now read from the 64 v5 duels alone. It also settles at their pace,
where it stopped at ten cities, and makes their Production and Culture a citizen
(`rival_army`'s `DUEL_ARMY`, `rival_cities`' `DUEL_CITIES`, `rival_yield_curve`'s
`RHAI_IN_A_DUEL`; `tools/rhai_rival_size.py --duels`). Means at Emperor, 100
games a column on the same maps, against 13 live duels, 10 of them still played
at turn 150:

| Emperor, turn 100 / 150 | Live v5 | Before | Now |
|---|---:|---:|---:|
| The rival's cities | 14.2 / 18.6 | 10.2 / 11.6 | 12.0 / 16.2 |
| The rival's army | 1,349 / 2,121 | 1,040 / 1,856 | 1,272 / 1,990 |
| The rival's Production | 299 / 1,018 | 293 / 548 | 293 / 875 |
| The rival's Science | 114 / 286 | 111 / 219 | 106 / 237 |
| Our wins | 0 of 13 | 15 of 100 | 14 of 100 |

At Deity (40 games against 24 duels) the rival holds 14.4 cities at turn 100 and
20.3 at turn 150 (live 16.3 and 21.9, before 10.9 and 12.7) and makes 1,687
Production at turn 150 (live 1,657, before 1,025). At King, where only 7 duels
were read, it runs ahead: 177 Production at turn 100 against 147.

Rows from before and after this must not be compared, and every "live" figure of
a duel further down is a mean over both versions. Against v5 alone the live seat
won 3 of 7 at Prince, 2 of 7 at King and none of 50 from Emperor up.

**The rival's army and wonders (2026-12-26).** In a two-player game
`rhai-5-live` now keeps the army of a live duel's rival and races for wonders as
it does (`rival_army`'s `DUEL_ARMY`, `rival_wonders`). It read its army off the
six-player tables before, and at King it hardly built a wonder, so the seat won
most of the games that went to the tally. King, against 15 live duels:

| King | Live | Before | Now |
|---|---:|---:|---:|
| The rival's wonders, turn 100 / 150 / 200 | 4.3 / 9.1 / 13.8 | 0.2 / 1.5 / 4.8 | 5.0 / 10.9 / 17.2 |
| The rival's army, turn 50 / 100 / 150 | 220 / 583 / 901 | 316 / 785 / 1,197 | 239 / 669 / 1,042 |
| Our wins | 5 of 15 (33%) | 189 of 300 (63%) | 380 of 900 (42%) |

**The seat's opening (2026-12-26).** Until this date `rhai-5-live` gave the seat
its Deity opening at King, Emperor and Immortal too: Oligarchy first and four
Archers (`outgunned-seat-opens-armed`), where the live seat takes the Classical
Republic. The rule asks for a rival 4 Combat Strength above us, and it read the
rung's own 1 to 3 together with the 3 this mod adds. Every King and Emperor
figure above this line and in the next two tables is from such games. Deity
games were right. With the live seat's own opening it wins 278 of 600 at King
(46%) and 13 of 300 at Emperor (4%).

**Screen at King.** The seat wins 19 of 300 at Emperor (6%) and 0 of 60 at
Deity; live it won 0 of 28 and 0 of 45. A King game costs about 6 core-seconds.
Production decides: with a free share added to every city for the whole game,
the seat wins at Emperor

| Free Production | Wins at Emperor |
|---|---:|
| none | 19 of 300 (6%) |
| +25% | 15 of 60 (25%) |
| +50% | 35 of 60 (58%) |
| +100% | 55 of 60 (92%) |

**Read a defence at Emperor, not at King.** The rival opens every war here, 2.2
a game at King and 2.4 at Emperor. How the capital falls is right at Emperor:

| Losses by Conquest, Emperor | Live, 22 | Screen, 264 |
|---|---:|---:|
| No other city lost before | 23% | 17% |
| One or two lost before | 41% | 48% |
| Three or more lost before | 36% | 35% |
| Cities we still hold at the end, median | 6 | 6 |

Saving the capital is not yet a win. On 300 King maps our cities trained
soldiers from turn 110 until the rival's army was at most 0.9 of ours. That cut
those losses from 121 to 82 (z -4.8) and left the wins at 125 against 128.
The 52 saved games stood at 65% of the rival's Score, and 6 of them were won.

**Saving the capital and growing first is one (`duel-grows-first-then-guards`,
2026-12-26).** That army (from turn 110), no Walls to turn 60 and one city
building the Colosseum from turn 85 each did what they should and won no
clear number of games alone. Together, on maps none of them had been tried on:

| | Without | With | z |
|---|---:|---:|---:|
| King, wins of 600 | 278 | 321 | +3.9 |
| King, our capital taken | 204 | 111 | -7.2 |
| Emperor, wins of 300 | 13 | 17 | +1.3 |
| Emperor, our capital taken | 267 | 234 | -4.6 |

Those games were played with a test version. The rule as merged, on 1,000
further duels:

| | Without | With | z |
|---|---:|---:|---:|
| King, wins of 600 | 346 | 358 | +1.1 |
| King, our capital taken | 185 | 122 | -5.5 |
| Deity, wins of 200 | 6 | 3 | -1.3 |
| Deity, our capital taken | 183 | 179 | -1.2 |

So it saves the capital, and wins between 2 and 7 more King games in 100; half
of the King maps were played on the live rule list of 2026-12-26, where it won
178 of 300 with and without. Without early Walls a few more capitals fall before
turn 110 (King 4 to 8 of 1,200, Emperor 19 to 27 of 300, Deity 27 to 37 of 200).

In the first set, of the 81 King games it turned into wins, 42 had been lost on Score and 39 by
conquest; 38 went the other way.

⚠ Still off:

- At Prince the seat wins 50 of 60, live 9 of 15.
- At King 367 of its 520 losses are conquests (71%), live 2 of 10. Do not judge
  a rule that defends the capital at King.
- At Emperor the rival still holds two cities fewer than a live v5 at turns 100
  and 150, and four fewer at turn 175 (17.4 against 21.8).
- Give the goal `domination`, as the live duels had. `civvis` and `science`
  turn into Score here, and a Score seat orders 2.2 Holy Sites by turn 60,
  where 105 live duels for Domination had 0.01.

**`--trace`** writes every major's economy at turns 10–100 by tens, 125, 150,
175, 200 and 225 onto its row as `trace` (cities, population, the five yields
with the rung's handicap, tourism, domestic and foreign tourists, techs,
civics, wonders, districts, and whether the seat was handicapped) — what the
live `events.jsonl` state rows read for a rival. Rows are byte for byte
unchanged without it.

**`--journal SEED[,SEED]`** (2026-11-02) writes the measured seat's reasoning
for those seeds — every `think!` line at Decision depth or above (all topics
since 2026-12-25, policy cards, purchases, settling and faith among them), as
`t<turn> p<player> <topic> <headline> | <detail>` — to `<out>.journal.<seed>.txt`. The journal is drained every turn,
so the ring never drops one, and recording changes no decision: seeds
30700000–04 of a seat-paced King Domination batch replayed byte for byte. To
replay one game of an earlier batch, repeat its `--start-seed`, `--games` and
`--jobs`: the rival chairs rotate with the game index. Its first read found
King Domination seats losing to culture racers while "the Conquest counter is
barred: we are declared friends".

Since 2026-12-15 the seat `--live-genome` pins writes its journal too. Every
seat but a rival chair does; before, the pinned seat wrote nothing, so a
calibrated Deity proxy run, whose only non-chair seat is the pinned one, came
back with an empty journal. The first read with it found a Deity seat that had
its Harbor at t96 and Civil Engineering at t124 but never started the Statue
of Liberty: a rival declared at t125, and the war hold kept the Statue claim
shut until its four points would win outright.

**Uncalibrated, it is stronger than live.** The deployment genome
over-delivers on width and science against the live field (above), so an
uncalibrated faithful source is a harder opponent than live Immortal: on the 6p
Small board its rivals won by science at t134–153, where the live Lv 7 field's
technology wins came at t175–226. The two knobs below hold it down. The
deployment chairs cost more than the stock chair: 3.0 s/turn against 1.27 on
the same host, about 2.3x per game. And ⚠ `Game::domestic_tourists` is not
floored at zero, so a seat whose people mostly visit others reads negative
natively (seen in a trace at −12); the host never does. Engine-side, noted
here only.

#### ⭐ Calibrated to live: `--rival-rung -2 --rival-pace` (2026-10-31)

⚠ Every percentage in `data/difficulties.json` went up one step on 2026-12-24, to
what real games pay. The rung numbers in this file are the older ones: `-2` here
is `-3` now, and `-1` is `-2` (`docs/CHEAT_SCALE.md`).

Two opt-in knobs, both for `--rivals firaxis-faithful` only, and both needed:

- **`--rival-rung RUNG|-N`** sets `GameOptions::ai_yield_rung`, so the
  handicapped rival chairs play a lower rung's **yield bonus**
  (`ai_yield_pct`), named outright or `N` rungs below each game's rung.
  Every discrete grant stays on the game's rung: the bonus start units (the
  Immortal Settler), combat strength and experience — the rows
  `DebugGameplay.sqlite` says the live AI receives. Only the percentage moves,
  because the measured difference is conversion: the live Firaxis AI turns its
  +60% Production into a rival that holds 22.9 Production a city at turn 80;
  the deployment genome turns it into 32.5. Needs `--handicap rivals`.
- **`--rival-pace`** caps every faithful chair's planned city count at the
  live field's rival mean — 4 / 5 / 6 / 7 / 9 / 10 / 11 cities at turns 40 /
  60 / 80 / 100 / 150 / 175 / 225 — with chair 0 of each game (which rotates)
  allowed two more, the live best rival's margin
  (`src/ai/advanced/rival_pace.rs`). The cap stops settling; it never razes,
  and conquest is untouched. At `--difficulty king` the cap follows the live
  King field instead (2026-11-01): 2 / 4 / 4 / 5 / 7 / 8 / 10 cities at the
  same turns, the rival mean of 17 live 6p Small King games. See the King
  re-fit below.
- **`--seat-pace`** (2026-11-01, opt-in) caps every *measured* seat's planned
  city count at the live seat's own curve: 3 / 4 / 5 / 6 / 8 / 9 / 10 cities
  at the same turns, where our live seat runs on every rung within a city
  through turn 100 (King 2.7 / 4.0 / 5.1 / 6.0 / 7.9 / 8.8 / 10.1). Unpaced, a
  measured seat holds 9–10 cities at turns 100–150 and a King Culture seat
  makes 2–3x live's Culture at turn 150. Use it for absolute win-rate reads of
  genes that do not change expansion; never to screen a gene that does, since
  the cap masks it. Paired deltas do not need it.

Measured at Immortal on the default 6p Small Continents board, 6 games a
setting, seeds 31100000–05, `--deployment-genome --trace`, against the live
Immortal rival mean (4p Tiny Lv 7 census of 2026-10-30, 53 seats; the first 6p
Small seats of 2026-10-31 agree within ~10% through turn 100). Each cell is
the rival mean over live as cities / Production / Science, then techs minus
live's:

| setting | t60 | t100 | t150 | rival wins |
|---|---|---|---|---|
| uncalibrated | 1.64 / 1.94 / 1.65, +1 | 1.49 / 2.97 / 2.21, +10 | 1.19 / 2.93 / 2.29, +21 | science t134–153 |
| game rung King (whole board, a probe) | 1.20 / 0.75 / 0.46, −7 | 1.34 / 1.20 / 1.13, −6 | 1.12 / 1.30 / 1.47, +0 | science t157–202 |
| `--rival-pace` only | 0.96 / 1.47 / 1.49, +3 | 0.99 / 2.14 / 1.53, +6 | 1.03 / 2.14 / 1.85, +14 | science t148–166 |
| Emperor economy + pace | 0.98 / 1.18 / 1.16, −0 | 0.97 / 1.66 / 1.38, +2 | 0.97 / 1.46 / 1.43, +6 | science t145–181 |
| King economy (units, boosts too) + pace | 0.90 / 0.74 / 0.62, −6 | 0.97 / 1.00 / 0.98, −4 | 0.96 / 1.08 / 1.21, −2 | science t177–194 |
| **`--rival-rung -2 --rival-pace`** | **0.92 / 0.93 / 0.88, −3** | **0.96 / 1.24 / 1.07, −0** | **0.97 / 1.15 / 1.24, +3** | **science t163–188** |
| `--rival-rung -3 --rival-pace` | 0.90 / 0.68 / 0.61, −5 | 0.94 / 0.86 / 0.89, −4 | 0.91 / 0.78 / 0.95, −4 | science t178–194 |

(The uncalibrated, King-probe, Emperor-economy and King-economy rows played
`--target-mix diplomatic`, the lane of the day; the others the four lanes the
live seat now plays, `science,culture,religious,domination`. The rival chairs
draw their own lanes either way.)

`--rival-rung -2 --rival-pace` is the only setting with every cell inside
±25% of live at all three marks. Width alone leaves the per-city economy at
1.4–1.7x live; a lower rung alone leaves the width at 1.34x at turn 100 and
the science at 1.47x at 150; moving the Settler and the boosts with the
percentage (King economy) starves the opening (Science 0.62x at turn 60).
Its rivals' science wins land at t163–188, median 176, against live's
t175–226: three of six inside the window, three a few turns early, which is
what five rival chairs racing (6p) rather than live's three (4p) should do.
At `-3` the wins move into the window and the opening falls out of band. A
calibrated 6p game took 54–100 s at `--jobs 2` on a loaded fleet Mac.

#### ⭐ Rivals on the real economy: `--rival-live-yields` (2026-12-23)

**Use this field at Deity with the Diplomatic victory off.** It replaces the
three-knob calibration below for the standard AI:

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-rung -2 --rival-pace --rival-host-tactics --rival-war-pace 100 \
  --rival-live-yields --rival-space-floor 57 --rival-victory-pace 700 \
  --rival-lanes science:100 \
  --difficulty deity --victories science,culture,domination,score \
  --deployment-genome --trace --out rows.jsonl
```

**Why.** A `firaxis-faithful` chair plays our deployment genome, so every gene
that becomes a default for us reaches the opposition the same day. The fit
below was made on 2026-10-31. By 2026-12-23 its Deity rivals still had real
citizens (76 a rival at turn 100 against 79) and made 1.5 times the real
Production. They launched at a median turn 160, where 11 real games were lost to
a launch at a median turn 195. Our Science seat won none of 216 games there.

**What it does** (`GameOptions::ai_yield_curve`,
`src/game/rival_yield_curve.rs`). Once a world turn the Production, Science,
Culture and Tourism of all handicapped rivals are summed and set against what that many
citizens make in the real game at this level and turn. One factor for the whole
field then closes half of the gap. A rival that plays better still out-produces
its neighbours, and one that loses a city loses what its citizens made. A new
default can change *how* rivals play, not how much the field makes.

The curves are the median real rival's `public_stats` a citizen, from
six-player Online games against the unmodded AI of 2026-12-04 to 12-23: 24 at
Deity, 8 at King, 21 at Prince. Emperor and Immortal are read between King and
Deity. **Only Deity has been checked against real games.**

`--rival-victory-pace` now prices the laser stations too: half of 54 real
launches from Emperor up flew at one light-year a turn to the end.

The first launch of each space project by any rival, and the winning launch
(quartiles), Deity, Diplomatic and Religious off, 75 to 99 maps a row, main of
2026-12-23. The real row is the standard AI: 24 games for the projects, 15 for
the launch and Culture columns, where a game that ended another way counts as
"not launched yet".

| Field | Satellite | Moon | Mars | Exoplanet | Launch win | Culture wins by t200 |
|---|---|---|---|---|---|---|
| **Real** | 133.5 | 140.5 | 157.5 | 173.5 | **185 / 195 / 197** | 15% |
| The three knobs below | 139 | 144 | 149 | 156 | 164 / 167 / 172 | 59% |
| `--rival-live-yields` alone | 122 | 127 | 142 | 156 | 167 / 172 / 178 | 24% |
| + floor 57, pace 500 | 135 | 146 | 158 | 169 | 175 / 182 / 188 | 24% |
| + the lanes above | 136 | 148 | 159 | 171 | 177 / 183 / 188 | 8% |
| **+ pace 700 (the field above)** | **138** | **151** | **163** | **177** | **183 / 189 / 196** | **10%** |

**The Culture race (2026-12-24).** The lanes above were
`science:85,culture:5,own-choice:10` for a day. #8827 then sent a seat that picks
its own victory to Culture, and those chairs, one rival in nine, took 24 of the
field's 38 Culture wins. The cause under it: a chair here plays one lane, so on
turn 150 a Science chair made 110 Tourism a turn and a Culture chair 640, where
the middle half of real rivals make 160 to 395. The curve now holds the field's
Tourism a citizen as it does the yields (`TOURISM` in
`src/game/rival_yield_curve.rs`, 373 six-player Online games since 2026-12-01),
and every chair plays Science. Deity, Diplomatic off, 75 maps a row; the real
row is games against the standard AI:

| Field | Culture wins by t150 / 160 / 170 / 180 / 200 | Best rival's share of the visitors it needs, t150 | t175 |
|---|---|---|---|
| **Real** | 2 / 3 / 7 / 9 / 12% | 21 / 28 / 36% | 30 / 36 / 48% |
| The day-old lanes, no Tourism curve | 25 / 36 / 41 / 54 / 58% | 12 / 24 / 63% | 25 / 40 / 76% |
| `science:100`, no Tourism curve | 0 / 0 / 0 / 2 / 4% | 10 / 12 / 18% | 22 / 32 / 44% |
| `science:98,culture:2` with the curve | 7 / 8 / 9 / 19 / 19% | 22 / 25 / 32% | 36 / 41 / 57% |
| **`science:100` with the curve (the field above)** | **0 / 0 / 3 / 10 / 14%** | **22 / 25 / 30%** | **36 / 42 / 56%** |

Do not add `own-choice` back: what it plays follows our newest default.

Mean rival economy at turn 50 / 80 / 100 / 125 / 150 / 175:

| | Production | Science | Culture |
|---|---|---|---|
| Real | 106 / 168 / 250 / 377 / 536 / 644 | 64 / 112 / 149 / 198 / 275 / 337 | 50 / 102 / 157 / 234 / 382 / 516 |
| The field above | 99 / 166 / 233 / 394 / 531 / 667 | 64 / 105 / 150 / 200 / 268 / 351 | 55 / 107 / 153 / 244 / 406 / 541 |

⚠ Still off: the Moon and Mars come 6 to 10 turns late, the median launch 6
turns early, and the rivals know about 4 fewer technologies at turn 100. Files
made on this field do not merge with older ones (`--analyze` refuses).

**Rivals that play RHAI follow RHAI's own curve (2026-12-24).** With
`--rival-mod` set, `--rival-live-yields` holds the field to what RHAI v5.222 makes
a citizen: the median of 38 live six-player Deity games of 12-20 to 12-24.
From turn 40 a RHAI citizen makes less Science and Culture than the unmodded AI's,
and from turn 50 more Production (a third more at turn 100).
Prince has its own reading since 2026-12-24, the median of 39 filmed games
([the check](CHEAT_SCALE.md#--rival-mod-rhai-5-live-rivals-that-fight-as-hard-as-the-live-ones)).
Between them the unmodded AI's yields are moved by what RHAI changes at Deity.
Without the option the simulated RHAI rivals are far too rich, and they win
about 30 turns early. Measured on `rhai-5-live` at war rate 525, 48 maps, 200 turns,
the same maps in both rows (seeds 956000000+). Mean rival at turn 40 / 60 / 80 /
100 / 150 (ended: no game lasted that long):

| | Production | Science | Technologies |
|---|---|---|---|
| Live RHAI | 92 / 171 / 275 / 478 / 846 | 35 / 67 / 112 / 153 / 276 | 14 / 24 / 32 / 40 / 60 |
| Without the option | 137 / 283 / 529 / 721 / ended | 50 / 152 / 288 / 433 / ended | 14 / 25 / 36 / 49 / ended |
| **With it** | 102 / 188 / 285 / 483 / 938 | 41 / 75 / 117 / 164 / 305 | 14 / 22 / 30 / 37 / 60 |

| | Seat alive t80 | Alive t100 | Cities lost by t100 | Wars on us by t100 | Median rival win | First Science win | Our wins |
|---|---:|---:|---:|---:|---:|---:|---:|
| Live RHAI | 79-83% | 64-67% | 2.03 | 1.9-2.0 | t153 | t149 | 3 of 38 |
| Without the option | 77% | 56% | 2.92 | 2.62 | t125 | t108 | 0 of 48 |
| **With it** | 83% | 65% | 2.38 | 2.48 | t162 | t131 | 4 of 48 |

Survival to turn 100 (z +1.4) and cities lost by then (z -1.9) both moved towards
live, neither beyond chance on 48 maps. Of the results read without the option, those
two are the most usable. Win rates, score shares and anything after about turn 110
are not.

⚠ Still off with it: about 0.5 wars and 0.35 lost cities too many by turn 100, the
median rival win 9 turns late, and one Science win 18 turns before the first live
one. The simulated rivals also sell our seat more luxuries than live ones do.

**RHAI's Culture race (2026-12-26).** The field of RHAI kept the Tourism its chairs
made, because RHAI's had not been read. It now has (`RHAI_TOURISM` in
`src/game/rival_yield_curve.rs`: 46 live six-player Deity games of 12-16 to 12-24,
the rivals' Tourism over the rivals' citizens, the median game), and at Deity the
field follows it as the unmodded field follows `TOURISM`. A RHAI citizen draws 0.82
Tourism a turn at turn 100 and 2.39 at turn 150, about four fifths of the unmodded
AI's; the chairs made 0.32 and 1.03. Tourism decides one thing, a Culture victory.
Live RHAI won on Culture in 5 of 46 whole games (turns 109, 126, 143, 154 and 160,
all with the Diplomatic victory off, our seat alive and weak each time) and the
chairs in none of 200 while our seat lived. Below Deity RHAI's Tourism is unread
and the field keeps its own. `rhai-5-live-whole` with our seat playing as a live
seat (see below), 200 maps a row, seeds 942000000+, one build of `8b76fdd595`
with and without it:

| 200 maps, whole games | Live, 46 games | Before | **Now** |
| --- | ---: | ---: | ---: |
| Tourism a turn a rival makes, turn 100 / 125 / 150 | 79 / 158 / 283 | 29 / 62 / 128 | **63 / 132 / 289** |
| The visitors the nearest rival has, of those it needs (median game), turn 100 / 125 / 150 | 11% / 20% / 29% | 3% / 8% / 14% | **10% / 21% / 33%** |
| Games where it has half or more, turn 125 / 150 | 8% / 28% | 0% / 1% | **1% / 20%** |
| A rival has won on Culture by turn 125 / 150 / the end, our seat alive | 2% / 7% / 11% | 0% / 0% / 0% | **0% / 0% / 2%** |
| Our seat wins | | 107 | **98** |
| Rivals win by (our seat dead or alive) | | Science 77, Diplomacy 14, Culture 1, Religion 1 | **Science 88, Diplomacy 6, Culture 7, Religion 1** |

`python3 tools/rhai_culture_race.py --rows FILE` prints the live rows and any batch
played with `--trace`. A live game ends when our seat dies and a simulated one plays
on, so the tool counts a simulated Culture win only while our seat is alive.

The rivals now draw the visitors live ones do. Their Culture wins stay rarer
than live, because the live winners ran away with 14 to 24 cities and the largest
chair holds 16.5 at turn 150: 7 of 200 games end in a rival's Culture
victory, on turns 146 to 190.

**A rival runs away with the Culture race in three Deity games of ten (2026-12-28).**
The rivals of a game were dealt unlike each other and each game a level of its own
(#11689), and still a rival had won by Culture by turn 150 in none of 300 simulated
games, where live RHAI had in 11% (55 games, 6 such wins in all). The typical game matched; the
runaways were missing. The live winners held 14 to 24 cities, and their Tourism took
off at about turns 70, 75, 80, 122 and 133. So a tenth of the games each is dealt a
start on turn 70, 100 or 130: from it, over 30 turns, the rival that makes the most
Culture goes up to 3.5 times its Tourism. In the other games the field makes 0.75 of
the curve's (`RUNAWAY_STARTS`, `RUNAWAY` and `NO_RUNAWAY` in
`src/game/rival_yield_curve.rs`). `rhai-5-live-whole` with `--rival-victory-pace 280`
and the live Diplomatic list, 300 fresh maps from seed 989500000, `956613d341`
against the change:

| 300 maps | Live | Before | **Now** |
| --- | ---: | ---: | ---: |
| Nearest rival's share of its visitors, turn 125, middle game / upper quarter / upper tenth | .20 / .35 / .49 | .25 / .33 / .41 | **.21 / .32 / .46** |
| The same, turn 150 | .32 / .53 / .67 | .34 / .46 / .64 | **.30 / .43 / .65** |
| Tourism a turn a rival makes, turn 125 / 150 | 160 / 285 | 151 / 320 | **143 / 309** |
| A rival has won by Culture by turn 130 / 150 / 160 / 170 | 8 / 11 / 20 / 20% | 0 / 0 / 0 / 1% | **4 / 8 / 9 / 11%** |
| A rival has won by Science by turn 150 / 160 / 170 | 7 / 16 / 33% | 1 / 7 / 24% | **2 / 9 / 26%** |
| Our seat wins, every leader | | 160 | **140** |
| Our seat wins, as Canada, on the same maps | | 268 | **243** |

⚠ **The upper quarter is a little further from live than it was**, .43 against .46
where live has .53, and the change was to bring it nearer. The other six marks set
beforehand hold. Live's own upper quarter on turn 150 is read from 23 games (.35 to
.67, nine times in ten). Milder and more common runaways (2.5 or 3 times, in four or
five games of ten; 100 maps each) bring it to between .55 and .60, but the middle game
then stands 14 to 35% too high, the Tourism 26 to 32%, and a rival has won by Culture
by turn 150 in 1 to 3%.

**A bench seat lost games to its own war on the Culture leader.** A bench seat
refuses friendship with a rival that runs away with the Culture race and goes to
war with it at a quarter of the race (`culture_leader_war.rs`); a live seat does
neither. With the rivals' Tourism at the live rate that war cost a bench seat 24
of 200 whole games (105 to 81: it won only before on 35 maps and only after
on 11). Its own declarations rose from 0.15 to 0.42 a game, and on those 35 maps
it lost 4.1 cities where it had lost 1.0. So `rhai-5-live-whole` passes
`--assigned-lanes-stay` since this change, the measured seat plays the rules a
live seat plays, and the rows above are played that way. With the flag the
Tourism costs our seat 9 of 200 games, which is within chance (107 to 98: 28
maps won only without it, 19 only with it), and 7 games end in the loss the
change is there to bring, a rival's Culture victory. With the Tourism on, the
flag is worth 17 games (81 to 98: 12 maps won only without it, 29 only with
it). Without the Tourism the flag changes nothing (105 and 107).

#### ⭐ Luxuries as a live seat gets them: `--rival-luxury-sales PCT` (2026-12-24)

**Off by default, and in no profile yet.** Without it our seat buys a luxury on
nearly every trade turn, every quote is accepted, and rivals sell it more on
their own turns. At turn 80 it held 3.9 bought luxuries in the RHAI field,
where a real Deity seat held 0.6. Its cities had Amenities to spare that a real
seat never has, so rules about Amenities look weaker here than in Civ VI.

**What it does** (`GameOptions::ai_luxury_sale_pct`,
`src/game/rival_luxury_sales.rs`). The measured seat may buy a luxury from a
rival chair only while one of its cities is short of Amenities, as the live
order does. The rival agrees on PCT percent of the seat's trade turns. Sales by
our seat are not touched.

**No rival calls our seat with a deal of any kind.** The simulator settles a
rival's quote without asking the other side. In 48 RHAI games rivals charged our
seat for Open Borders 12 times a game by turn 90, and for a Great Work, Horses,
Iron or Niter about 3 times. By turn 80 its deals cost it 22 Gold a turn. All 285
deals the live seat signed by turn 101 were its own asks (87 six-player Deity
games, 2026-12-20 to 12-24): it answers no trade offer a rival opens. Our seat
against RHAI on 96 maps to turn 100, with 60, among seats still alive:

| Turn 40 / 60 / 80 / 100 | Net Gold a turn | Production | Science |
|---|---|---|---|
| **Real games** | 9.0 / 10.1 / 15.4 / 37.6 | | |
| Open market | 4.6 / 5.2 / 2.5 / 14.1 | 27 / 43 / 71 / 91 | 9 / 21 / 44 / 58 |
| With 60 | 6.2 / 8.0 / 10.9 / 18.2 | 28 / 42 / 60 / 83 | 9 / 20 / 36 / 52 |

At turn 80 the changes are z 4.6 for Gold, −3.3 for Production and −3.3 for
Science. ⚠ Gold is still short of a live seat's from turn 80 on.

**Use 60 against RHAI and 40 against the unmodded AI:** the share of our asks
each accepted from turn 80 to 125 in the ledger's games of 2026-12-20 to 12-24.
Nothing else was tuned. Our seat at Deity, in the trace as `luxuries_bought`,
`luxuries` and `amenity_balance` (its cities' Amenities over what they need,
summed). The real rows are 27 games against RHAI and 17 against the others; the
others are the unmodded AI and CIVVIS AI fix. The field rows are 60 maps, the
open RHAI one 90. They predate the rule on rivals' calls; the 96 maps above read
0.4 / 0.5 / 0.6 bought at turns 60 / 80 / 100 with it. The RHAI rows were made without `--rival-live-yields`:

| Turn 60 / 80 / 100 / 125 | Bought | Kinds held | Amenity balance |
|---|---|---|---|
| **Real, RHAI** | 0.4 / 0.6 / 1.2 / 1.8 | 2.2 / 2.6 / 3.5 / 3.7 | 2.0 / 0.8 / −1.1 / −2.8 |
| RHAI field, open market | 1.5 / 3.9 / 3.9 / 1.7 | 3.3 / 6.2 / 6.2 / 4.6 | 5.8 / 11.8 / 9.0 / 2.6 |
| RHAI field, 60 | 0.2 / 0.5 / 0.5 / 0.6 | 2.1 / 3.1 / 3.3 / 2.9 | 2.3 / 0.8 / −1.0 / −3.4 |
| **Real, others** | 0.3 / 0.5 / 1.1 / 2.9 | 2.4 / 3.7 / 4.7 / 5.7 | 3.7 / 3.5 / 0.1 / −1.7 |
| `--rival-live-yields` field, open market | 1.3 / 3.4 / 3.3 / 0.8 | 3.5 / 6.3 / 6.8 / 4.6 | 6.5 / 12.1 / 6.8 / −5.3 |
| `--rival-live-yields` field, 40 | 0.2 / 0.5 / 0.3 / 0.1 | 2.5 / 3.4 / 3.9 / 4.1 | 2.6 / 0.5 / −2.6 / −4.9 |

**What it changes.** On those 60 maps, 40 left our seat 2.9 less Production of
78 at turn 80 and 5.4 less of 116 at turn 100 (z −1.3 and −1.5), and 2.0 less
Science of 42 at turn 80 (z −2.0). With no luxury trade at all, 200 pairs lost
10.5 Production of 124 (z −5.6) and 7.3 Science of 79 (z −6.3) at turn 100. The
RHAI field says nothing here: about half of our seats are out by turn 100.

⚠ Still off: from turn 100 the seat buys too little. It closes one deal every
six turns, whatever it is for, and a live seat sends several asks at once. Files
made with the option do not merge with files made without it.

#### ⭐ Recalibrated to the live finish: `--rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175` (2026-10-31)

**The recommended faithful field is now** rung −2 + pace **plus** these three
knobs:

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-rung -2 --rival-pace \
  --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 \
  --difficulty immortal --deployment-genome --trace --out rows.jsonl
```

**Why.** Under rung −2 + pace the rival *economy* matches the live 6p Small
Continents Immortal field through t175. Against met rivals' `public_stats`
from the 10-31 live games, cities run 0.95–1.01x, production 0.91–1.20x,
science 0.94–1.19x and techs −2 to +4. The rivals still *win* about 20–28
turns early: Science at a median t181 against live t199–200, Culture at t173
against t169 (-8e's harness rows read t141). So every uncapped verdict on a
gene that pays back after ~t150 was under-credited.

The cause is the race, not the economy:
- **The tech leader runs ahead.** Leader techs at t125 / t150 read 54 / 66
  against live 49 / 59.
- **The native racer beelines the space branch.** Its first satellite comes
  at ~t124 knowing ~50 techs. In 24 live seats the first rival satellite came
  at a median **t152 knowing 59.5 techs**.

The three knobs act on the handicapped rival chairs only, never on a measured
seat and never in a live game (every option defaults to `None`):

- **`--rival-late-science PCT`** (`GameOptions::ai_late_science_pct`): from
  Online turn 100 (`AI_LATE_SCIENCE_FROM_STANDARD` = 150 standard), a rival's
  Science, bonus included, is PCT percent of what it was.
- **`--rival-space-floor TECHS`** (`GameOptions::ai_space_tech_floor`): no
  rival may start a space project (Earth Satellite, Moon Landing, Mars Colony,
  Exoplanet Expedition) before it knows TECHS techs.
- **`--rival-victory-pace PCT`** (`GameOptions::ai_space_project_cost_pct`):
  the four space projects cost a rival PCT percent. (Since 2026-12-23 the
  laser stations too.) Alone this is weak: at
  200% the finish moved t181 → t179, because the rival pours its production
  in. It only bites once the floor gates the start.
  Against a RHAI chair (`--rival-mod`) with `--rival-live-yields` PCT is the middle
  price: since 2026-12-27 each rival is dealt its own for each project
  (`src/game/rival_space_prices.rs`).

`--trace` also writes **`project_turns`** on every row: the first turn each
major landed each space project. The table below is read from it
(`scratchpad recal/projgaps.py` reads a winner's chain from the file).

Measured at Immortal, 6p Small Continents, `--target-mix
science,culture,religious,domination`, seeds 31100000+, 12 games a setting
unless noted. Each cell is the median turn of the Science winner's satellite /
Moon / Mars / Exoplanet / win, and the median Culture win:

| setting (on top of rung −2 + pace) | sat / moon / mars / exo / win | culture win |
|---|---|---|
| none (the previous recommendation) | 124.5 / 128 / 143.5 / 156.5 / 181 | 173 (n 2) |
| `--rival-victory-pace 200` | 128 / 134 / 155 / 162 / 179 | 149 (n 1) |
| `--rival-late-science 75` | 136 / 140 / 156 / 164 / 185 | 171 (n 3) |
| late-science 75 + `--rival-space-floor 62` | 153.5 / 158.5 / 166 / 170 / 187.5 | 173 (n 2) |
| **late-science 75 + floor 62 + `--rival-victory-pace 175`** | **161 / 168 / 174.5 / 181 / 192** | **175 (n 4)** |
| live (19 Technology losses, -8e) | 158 / 165 / 179 / 188 / 200 | 169 (n 11) |

With the three knobs:
- the winner's chain is within ~3–8 turns of live at every stage;
- on the same seeds the game ends 7 turns later on average (184.7 against
  177.7);
- the rival mean techs sit within 2 of live at t150 and t175.

The rival mean Science per turn reads 0.76 / 0.87 / 0.82x live at t100 / 150
/ 175. That is the cost of matching the tech count and the leader, which drive
the race.

⚠ **These are rival-only clock knobs.** A file's absolute end turn is not
comparable across calibrations: a later end is the rivals finishing later,
not our seat doing better. Paired deltas inside one calibration (end turn,
survival, score share) remain valid, since both arms share the knobs. Every
header records all three, the calibration line names them, and `--analyze`
refuses to merge files that differ on any of them.

**Verdicts decided on the previous calibration, to re-read.** They were all
measured with rung −2 + pace only, uncapped unless noted, and all
under-credit late payoff:
- the stage-1 Campus/Plaza claims re-arm (-f6 Culture, n 9–12);
- -f6's culture-target lane check and `culture-keeps-every-border-open`;
- -8b's `opening-builder-after-the-first-settler` (#4244: Culture n=12, end
  turn +3.4 ± 4.8 without it) and #4287 `deck-prices-growth` (Culture and
  Science n=12 each, survival ≈ 0, Culture production +10% at t150);
- -8e's `land-grab-outlasts-the-opening` disarm (#4282);
- -3b's Religion-seat knockout of its own ten armed genes (n=21, neutral).

#4287 and the Campus claims are the most likely to move under 7+ more turns of
payback.

**Re-reads on the recalibrated field so far** (uncapped, n=12, seeds 29800000+
unless noted):
- **#4287 `deck-prices-growth`** (-8b, Culture): end turn +1.5 ± 3.5, share
  +0.41 ± 0.35 pp, production +2% and Science +5% at t150. It won 1 game in each
  arm, the first measured-seat wins seen on the faithful field. This agrees with
  the old read; the gene stays armed.
- **#4282 `land-grab-outlasts-the-opening`** (-8e): the old t150 Science and
  production *cost* disappeared, since it was an artefact of games ending early.
  Production now reads +3% at t150 and +8% at t175, with +1.3 and +1.9 cities.
  Survival and end turn are still neutral (−0.5), so the gene stays disarmed. The
  verdict was a misleading cost and is now an honest null.

#### ⭐ At Emperor (Lv 6): the same flags with `--difficulty emperor` (2026-11-01)

The live lane moved to Emperor on 10-31 after 153620Z. The recommended Emperor
field keeps every flag above and changes only the difficulty:

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-rung -2 --rival-pace \
  --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 \
  --difficulty emperor --deployment-genome --trace --out rows.jsonl
```

`--rival-rung` counts from the game's difficulty, so at Emperor rung −2 gives
the rivals Prince yields. The fit is against the 6 live 6p Small Continents
Emperor games of 10-31 (met rivals' `public_stats`, 10–17 rivals a mark). Seeds
were 31100000+, with 8 games at rung −2 and 12 at rung −1. Each cell is the
harness rival mean over the live rival mean at t60 / t100 / t150 / t175:

| rung | production | Science | techs (difference) | rival Science win |
|---|---|---|---|---|
| **−2** | **0.83 / 1.04 / 0.90 / 0.89x** | 0.63 / 0.69 / 0.85 / 0.99x | −4.2 / −2.5 / −4.1 / −4.2 | 8 of 8, median t209.5 |
| −1 | 1.04 / 1.64 / 1.27 / 1.25x | 0.84 / 0.84 / 1.19 / 1.21x | −2.3 / +0.8 / +1.9 / +2.4 | 8 of 12 at t187; Culture 4 at t156 |

The live Emperor rival finishes so far are two Technology wins, at t188 and t218,
too few to separate the rungs on the finish. Production separates them cleanly,
and rung −2 matches it. Under rung −2 the rivals run about 4 techs behind live,
so the Emperor field is **mildly lenient**: late payoff is slightly
over-credited. Paired deltas are fine. Refit once a dozen live Emperor games have
finished.

⚠ **The religion race closes later in the harness than live.** The first trace
mark at which a 4th major has a religion is a median t85 at rung −2 (t90 at rung
−1). Live, the 4th religion is founded at a median t65.5 at Emperor (n=4) and
t48.5 at Immortal (n=54); these come from our seat's `founded_religions`, per
-43. So a deadline fitted on the harness would over-pray live. Fit religion-race
timing to live data, and read the harness for founding-rate deltas only.

**What a calibrated source measures.** The measured seat lost all six games
to a rival science win, ranked 6th of 6 in every one, kept every city it
founded (one lost in one game) and ended on 10–14% of the table's score.
At Immortal the win column is at or near zero and carries almost no signal in
a batch of hundreds; read a gene by **how late the rival finish comes**
(`turn` on the measured row), **score share** and **rank**, and by the seat's
own techs and science at turns 100 and 150 in `--trace`.

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-rung -2 --rival-pace --difficulty immortal \
  --target-mix science,culture,religious,domination --genes … --out rows.jsonl
```

Both knobs are recorded on the header (`rival_rung`, `rival_pace`), so
`tools/genes.py` writes them onto the source and `--analyze` refuses to merge
a calibrated file with an uncalibrated one.

#### ⭐ At King (Lv 5): the King city curve (2026-11-01)

The live lane moved to King on 11-01. At `--difficulty king`, `--rival-pace`
now holds the faithful chairs to the live King field's city curve (#4317):
2 / 4 / 4 / 5 / 7 / 8 / 10 cities at turns 40 / 60 / 80 / 100 / 150 / 175 / 225.
That curve is the rival mean of 17 live 6p Small King games (2.4 / 3.8 / 4.5 /
5.4 / 6.9 / 8.0 / 9.8). The other flags are unchanged. `--rival-rung -1` and
`-2` are the same at King, because no rung at or below Prince has a yield
bonus:

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-rung -1 --rival-pace \
  --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 \
  --difficulty king --deployment-genome --trace --out rows.jsonl
```

Rival means against the live King field (met rivals' `public_stats`) at t100 /
t150 / t175. Each batch is 12 games on seeds 31200000–11 with the live genome
(the why.log header of 2026-11-01, 523 genes), on the culture / religious /
domination mix:

| field | cities | production | Science | techs | rival Science win (median) | our wins |
|---|---|---|---|---|---|---|
| live King | 5.4 / 6.9 / 8.0 | 84 / 172 / 237 | 77 / 135 / 174 | 30.2 / 44.4 / 51.0 | t237 (13 games) | 2 of ~17 non-Science seats |
| Immortal curve | 6.2 / 8.5 / 9.5 | 119 / 267 / 358 | 63 / 127 / 203 | 28.3 / 41.6 / 49.5 | t225 (9 of 12) | 0 of 12 |
| **King curve** | **4.6 / 6.5 / 7.5** | **112 / 230 / 307** | **65 / 129 / 190** | **29.6 / 42.0 / 49.6** | **t227 (8 of 12)** | **0 of 12** |

The King curve brings production from 1.41–1.55x live down to 1.29–1.34x.
Science and techs are within 16% of live at every mark. A faithful city still
out-produces a live Firaxis King city: about 36 production at turn 150 against
25. Rivals settle about 0.7 cities under the cap, so the King curve leaves
them 10–15% under live on cities. That gap is accepted, because raising the
cap would raise production further.

`--rival-victory-pace` hardly moves the rival finish. At 175 / 210 / 250 on
the Immortal curve, rivals won Science at a median t225 / t226 / t227. A rival
launch is tech-gated, not production-gated, so the King refit leaves it at 175.
The harness finish is still about 10 turns early against live.

Our measured seat is too strong too. Unpaced, it holds 9–10 cities at turns
100–150 against the live seat's 6 and 8, and a King Culture seat makes 2–3x
live's Culture at turn 150 (-f6). Paired deltas stay valid. For absolute
win-rate reads of genes that don't change expansion, see `--seat-pace`.

## ⭐ The drift meter (2026-08-25)

Every `--analyze` now prints, under *how the games ended*, the batch's share
of games ended by each condition — **by game**, not by seat — beside two live
columns: the **live loss census**, how the live Civilization VI seat's games
ended when a rival won (diplomatic 32 : culture 27 : religious 8 : science 4 :
domination 1, the Hall of Fame census in
`docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md`,
hard-coded as `LIVE_LOSS_CENSUS`), and the **live ladder** column read from
`docs/civ6_ladder.json`'s `attempts[].victory_type` when that file is readable
from the working directory (every finished live game, ours included;
`VICTORY_DEFAULT` and unfinished attempts are not endings). The same table is
`drift` in the `--json` summary. A lane the batch never ends on is a lane its
genes cannot pay through on the win axis; that is the reading the meter is
for, and `--victory-mask` and `--difficulty` are the two knobs that move it.

## What it is not

- Not `gene_census`, which asks whether a continuous `Weights` gene moves an
  outcome at all. The genes here are the boolean treatment flags.
- Not a verdict on its own. A screen's `*` is where to point a single-gene
  run (`--genes tag`) on disjoint seeds; an explicit operator edit to the
  pinned ledger (`docs/gene_ledger.json`, `tools/genes.py`) is what moves a
  default.
- Not the deployment regime. Firaxis-only flags are excluded by construction;
  the live ladder (`docs/CIV6_LADDER.md`) prices those.

## Tactical genes are priced in the arena first (2026-08-26)

A gene whose whole effect is on how units fight cannot be read by this
screen: a whole game resolves about fourteen kills, and the 35,148-seat
reading that removed `joint-tactics` (−0.104 pp) sat beside an arena result
of 99.6 % and a doubled exchange ratio. For such a gene the arena is the gate
— `battle_bench` and `doctrine_arena` with the seat written `advanced+<gene>`,
on the curriculum and on a captured engagement file, healing off and on — and
this screen is the no-harm check afterwards. `docs/DOCTRINE_ARENA.md` ("The
gate for a tactical gene") states the reading.

#### ⭐ Wars at the live rate: `--rival-war-pace PCT` (2026-11-04)

At Standard speed the calibrated field was nearly peaceful: 0.00-0.06 cities
taken per measured seat by turn 220-250, against 0.69 for the live Gran
Colombia seat (a war declared on it in 96% of live games by turn 250). With
`--rival-war-pace PCT` the rival chairs roll the live-fitted declaration hazard
(-5f's 10-turn logistic: proximity, soldiers near our cities, denouncement,
friendship, power ratio) once a turn against each measured seat, with its odds
at PCT percent. The draws come from a keyed hash rather than the game's RNG.
The rows gain `war_starts`, `rival_war_turns`, `cities_lost_100` and
`cities_taken_100` (also with `--trace`). See
[gene_screens/rival_war_pace.md](gene_screens/rival_war_pace.md).

At `--difficulty deity` the chairs add the Deity opening rush (2026-12-15).
The logit gains `OPENING` (+2.1, about eight times the odds) through raw
turn 45. The live 6-player Deity ladder had a rival at war with our seat by
turn 45 in 21% of games, against 3% in the proxy without the term. Later
turns were already in step. See `src/rival_war_pace.rs`.

#### ⭐ The field races for the Great Prophet (2026-12-16)

A faithful chair plays our deployment genome, and that genome keeps most of
the field out of the Prophet race: `prophet_race_enabled_for` closes it to a
Science seat (78% of the chairs), and at Immortal and Deity
`immortal-skips-the-prophet-race` closes it to every seat not aiming at
Religion. Firaxis's AI races on every lane. So the proxy's third and fourth
religions came 17 and 29 turns behind the live field's, and a measured
Religion seat never lost the race. Every faithful chair now races
(`AdvancedAi::set_rival_races_for_the_prophet`, set in `faithful_rival_seat`;
no flag). Religion founding turns, the Deity recipe on the Religion lane with
Diplomatic off, seeds `2026121599000..029`:

| Religion | Live 6P Deity (165 games) | Proxy before | Proxy now |
|---|---|---|---|
| 1st | t21 | t26 | t25 |
| 2nd | t30 | t33 | t30 |
| 3rd | t37 | t54 | t33.5 |
| 4th | t50 | t79 | t38.5 |

The measured Religion seat still founded in 27 of 30 (live: 15 of 22). On the
Science lane with Religious and Diplomatic off (the live Science lane's shape),
the same binary with and without the racing field ended our games 0.7 turns
apart (standard error 3.1), with 7 and 6 of 30 lost to Culture; the live
lane's losses end at a median t182, 5 of 33 to Culture. See
`src/ai/advanced/rival_prophet_race.rs`.

**Each chair at its own time (2026-12-24).** Racing from the first turn, all
five chairs finished a Holy Site at t19 and the slots were gone by t34, so a
measured Deity Religion seat founded in 58% of 141 games. The live seat, whose
own race runs on the same turns (Holy Site t19, religion t30), founded in 95%
of 40 with the Religious victory on. Each chair now draws the turn its Prophet
is due from the live field's own spread and enters the race 17 turns before it.
On about 119 maps a level and setting:

| | Live | From the first turn | 14 turns before | 20 turns before |
|---|---|---|---|---|
| Deity: our seat founds | 95% | 58% | 96% | 96% |
| Deity: religions 1 to 4 | t23, t32, t41, t48 | t28, t31, t33, t34 | t31, t36, t39, t73 | t31, t35, t37, t43 |
| King: our seat founds | 96% | 91% | 97% | 99% |
| King: religions 1 to 4 | t28, t41, t48, t65 | t33, t40, t42, t45 | t34, t45, t51, t56 | t33, t45, t48, t52 |

A Religion-seat reading taken on this field before 2026-12-24 has about two
Deity maps in five on which the seat founded nothing and could hardly win.
Played out on 90 Deity maps with 17 turns, the Religion seat won 16 where it
had won 6 (12 maps gained, 2 lost); the Science seat won 3 and 3, and games
ended on the same turns.
