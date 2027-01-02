# Culture under pressure in the Arena

On 1,760 fresh maps, an unchanged attacker lost 58 Culture wins when
the table learned to defend earlier. On 2,400 more, giving only
CultureShock the new plan won it 48 more games by Culture. Those two
tests separate attack and defense.

When both changed, four-player CultureShock gained on controlled
rosters. The automatic Arena draw still produced few Culture wins,
especially with six players, the default. The opening there needs
its own test. The lineup, victory rules and Tourism formula stay the same.

## What changed

* **War.** After Nationalism a temporary Expansion or Recovery plan can
  interrupt Faith spending on Rock Bands. Keep the Culture plan unless
  a city is threatened and one of the seat's cities was attacked in the
  last four turns, including this one. Keep military targets, the
  threatened city's priority and the stored assessment.
* **Government.** Weigh Tourism lost to differing governments across
  known, living rivals. A mismatch between modern governments can cost
  40 percentage points. Count the largest domestic market twice because
  a visitor from there can also lower the threshold. Stay put if changing
  costs more. Keep the initial choice and the policy slot check. Exclude
  previous governments when looking for a match.
* **Defense.** An adaptive seat can prioritize Theater Squares and
  their buildings in safe cities to compete for Writers and raise the count of
  domestic tourists. A known rival the seat would oppose must have at
  least 12 at home and 40% more than the runner-up, including the defender.
  Wait for three visitors and a tenth of the runner-up's count,
  or one visitor when the domestic count is already double. Limit
  priority Theaters to one per Campus even after Flight. Allow one before
  the first Campus.

These choices apply to simulated planning seats with Culture enabled,
no teammate and at least two rivals. Live, mirrored and frozen seats,
duels and BBG keep their existing plans.

## Results on fresh maps

Compare `15a3a45c61` with `07baa98a4d` on the same kind of runner.
Pair the same maps, civilizations, seats, bonuses and settings. Choose
the plan on 9,088 maps, then test it on 8,660 new ones.

* The Arena uses automatic lineups on planet maps. At these ratings the
  top players filled three of four seats or four of six. Count every
  Culture victory, then count CultureShock only when drawn.
* Controlled rosters include CultureShock on every map. All seats get
  the revision here and in the Arena.
* On defense, measure how often a fixed, unannounced Culture attacker
  wins against the new defenders. Some tests give it a bonus.

Rows overlap. A gain means the event occurred when it had not before.
For eliminations and opposing wins a gain is bad. Changes are in
percentage points. Intervals use the differences within pairs.

| Event | Maps | Before | After | Gained / lost | Change [95% interval] |
| --- | ---: | ---: | ---: | ---: | ---: |
| Arena, any Culture winner | 3,900 | 116 | 124 | 53 / 45 | +0.21 [-0.29, +0.70] |
| Arena, CultureShock by Culture | 1,253 | 69 | 69 | 29 / 29 | +0.00 [-1.19, +1.19] |
| Controlled games, CultureShock by Culture | 3,000 | 192 | 217 | 113 / 88 | +0.83 [-0.09, +1.76] |
| 4 players across both fields, CultureShock by Culture | 1,708 | 185 | 220 | 106 / 71 | +2.05 [+0.53, +3.57] |
| 6 players across both fields, CultureShock by Culture | 2,545 | 76 | 66 | 36 / 46 | -0.39 [-1.09, +0.30] |
| CultureShock by Culture | 4,253 | 261 | 286 | 142 / 117 | +0.59 [-0.15, +1.33] |
| CultureShock eliminated | 4,253 | 246 | 222 | 94 / 118 | -0.56 [-1.24, +0.11] |
| Opposing player by Culture | 1,760 | 745 | 687 | 60 / 118 | -3.30 [-4.77, -1.82] |
| Opposing player by any means | 1,760 | 750 | 694 | 61 / 117 | -3.18 [-4.66, -1.70] |

With the full table on the new code, the clearest change was on defense.
Opposing Culture wins at four players fell from 430 to 399 in
880 games (−3.52 points [−5.75, −1.30]). The six-player count fell from
315 to 288 in 880 (−3.07 [−5.01, −1.12]).

On attack the four-player gain came from the controlled rosters.
CultureShock won exactly as many automatic starts as before at each
size. The apparent six-player loss and the small increase in the
Arena's total Culture wins both fit within sampling error.

## Separating attack and defense

In the first three rows only the announced Culture player can use
the change. Its opponents play the original plan. In the last three
rows one seat can answer the hidden attacker with the new defense.
The rest play as if assigned to a live game. This changes the field,
so compare each row to its own control.

| Event | Maps | Before | After | Gained / lost | Change [95% interval] |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4 players, CultureShock by Culture | 1,200 | 122 | 162 | 68 / 28 | +3.33 [+1.74, +4.92] |
| 6 players, CultureShock by Culture | 1,200 | 26 | 34 | 15 / 7 | +0.67 [-0.10, +1.43] |
| CultureShock by Culture | 2,400 | 148 | 196 | 83 / 35 | +2.00 [+1.12, +2.88] |
| Attacker by Culture | 2,400 | 1,558 | 1,541 | 105 / 122 | -0.71 [-1.94, +0.52] |
| Responder by any means | 2,400 | 316 | 314 | 60 / 62 | -0.08 [-0.99, +0.82] |
| Attacker by any means | 2,400 | 1,614 | 1,604 | 100 / 110 | -0.42 [-1.60, +0.77] |

The lone responder won 129 of 1,200 either way as MoonshotFactory
and 185 instead of 187 as JackOfAllTrades. This test did not establish
a reliable solo defense.

## Alternatives and combined results

On the development maps CultureShock won 298 of 4,742 starts by
Culture. An earlier Flight plan (`dda91af055`) won 336. Moving Steel
ahead of Radio in a major war after Flight and checking for recent
attacks (`a4a842b6a0`) won 328. The chosen version kept normal research,
limited the wartime change to Expansion and Recovery, and priced
the Tourism lost to each government. It won 345.

Against unchanged opponents, the Steel version won 219 of the 2,400
above, compared to 196 with the chosen plan. That difference was
inconclusive (−0.96 points for the chosen plan [−2.21, +0.29]).
These experiments compare complete plans. Their effects cannot be added.

### Development and confirmation combined

These counts include the games used to pick the plan. Each map counts
once regardless of how popular its settings are. The Arena rows cover
automatic games. The next five include controlled attacks. The last
four cover defense.

| Event | Maps | Before | After | Gained / lost | Change [95% interval] |
| --- | ---: | ---: | ---: | ---: | ---: |
| Arena, 4 players, any Culture winner | 2,400 | 154 | 162 | 61 / 53 | +0.33 [-0.54, +1.21] |
| Arena, 4 players, CultureShock by Culture | 418 | 61 | 64 | 23 / 20 | +0.72 [-2.36, +3.80] |
| Arena, 6 players, any Culture winner | 5,400 | 73 | 78 | 44 / 39 | +0.09 [-0.24, +0.42] |
| Arena, 6 players, CultureShock by Culture | 2,069 | 66 | 67 | 38 / 37 | +0.05 [-0.77, +0.87] |
| Arena, any Culture winner | 7,800 | 227 | 240 | 105 / 92 | +0.17 [-0.19, +0.52] |
| 4 players, CultureShock by Culture | 3,458 | 353 | 424 | 218 / 147 | +2.05 [+0.97, +3.13] |
| 6 players, CultureShock by Culture | 5,177 | 156 | 141 | 80 / 95 | -0.29 [-0.79, +0.21] |
| CultureShock by Culture | 8,995 | 559 | 631 | 328 / 256 | +0.80 [+0.27, +1.33] |
| CultureShock by any means | 8,995 | 571 | 643 | 325 / 253 | +0.80 [+0.28, +1.32] |
| CultureShock eliminated | 8,995 | 499 | 480 | 203 / 222 | -0.21 [-0.66, +0.24] |
| Attacker by Culture | 3,440 | 1,466 | 1,384 | 126 / 208 | -2.38 [-3.42, -1.35] |
| Attacker by any means | 3,440 | 1,476 | 1,400 | 127 / 203 | -2.21 [-3.24, -1.18] |
| MoonshotFactory by any means | 3,440 | 558 | 558 | 76 / 76 | +0.00 [-0.70, +0.70] |
| JackOfAllTrades by any means | 3,440 | 901 | 961 | 184 / 124 | +1.74 [+0.75, +2.74] |

JackOfAllTrades can occupy several seats. Its row counts a win by any of them.

### Check after integrating main

| Event | Maps | Before | After | Gained / lost | Change [95% interval] |
| --- | ---: | ---: | ---: | ---: | ---: |
| Any Culture winner in the Arena | 1,080 | 26 | 28 | 12 / 10 | +0.19 [-0.67, +1.04] |
| 4 players, CultureShock by Culture | 536 | 60 | 62 | 30 / 28 | +0.37 [-2.41, +3.16] |
| 6 players, CultureShock by Culture | 868 | 23 | 24 | 15 / 14 | +0.12 [-1.10, +1.33] |
| CultureShock by Culture | 1,404 | 83 | 86 | 45 / 42 | +0.21 [-1.09, +1.52] |
| CultureShock by any means | 1,404 | 85 | 88 | 45 / 42 | +0.21 [-1.09, +1.52] |
| CultureShock eliminated | 1,404 | 63 | 63 | 29 / 29 | +0.00 [-1.06, +1.06] |
| Opposing player by Culture | 720 | 438 | 412 | 38 / 64 | -3.61 [-6.35, -0.87] |
| Opposing player by any means | 720 | 438 | 416 | 39 / 61 | -3.06 [-5.77, -0.34] |

This is a separate set of 2,880 pairs at `508436a0cc` and `c3b416afe4`.
CultureShock drew 324 of the 1,080 Arena starts and played all 1,080
mixed maps. Its attack was close to even. In the 720 games with a
fixed attacker the defense again reduced both its Culture wins and
its wins overall.

### How the plan won and lost

For the first 96 mixed starts at each size, count pairs still playing
on turn 145. At four players (78 pairs) Rock Bands bought rose from
4.4 to 5.1 and visitors from 39.9 to 42.6. At six (82 pairs) bands
rose from 4.1 to 5.0 and visitors only from 44.7 to 45.3. A band
still has to reach a venue and play. In the first 96 six-player
defense games at level 1, the 74 pairs reaching turn 125 together
showed the attacker needed 91.8 visitors, up from 88.9 (+2.9 [1.9, 4.0]).

* **Three wars.** On mixed four-player seed `270114027`, both versions
  had 12 cities on turn 150. The control had adopted Democracy, bought
  three Rock Bands and attracted 50 of 95 visitors needed. The revision
  kept Monarchy, bought seven bands and had 89 of 91. It won on turn 151.
  The control lost to JackOfAllTrades by Diplomacy on turn 168.
* **A successful defense.** On six-player seed `270146031` the level 1
  attacker won on turn 152 with 105 visitors and 102 needed. Against the
  new defenders it had 94 with 115 needed on turn 152, when JackOfAllTrades
  won by Diplomacy.
* **A lost race.** On mixed six-player seed `270113035` the control
  won by Culture on turn 145. Both had bought seven bands by turn 140,
  but the revision had 59 visitors and needed 110, against 69 of 91 in
  the control. RunUpTheScore won by Science on turn 186.

### Checks outside the target games

At `15a3a45c61` and `07baa98a4d`, two 150-map blocks per profile
gave identical Deity outcomes. CIVVIS won 122 of 300 games on
`rhai-5-live-whole` and 164 of 300 on `rhai-5-live-science`. The
difference and standard error were zero on each. All 3,600 seat
records agreed, excluding times and row numbers.

Test the original pair and repeat after each integration. Each pair
matched on 4,404 decisions in 14 recorded Deity games, including 818
Culture decisions. Six recordings played from scratch and with memory
also agreed on 252 and 2,622 decisions. The replays overlap. They
cannot measure live win rates.

In each pair all 36 full exports matched on 12 duels, 12 team games
and 12 games with Culture disabled. The counts change as main changes.

| Before | After | Seat turns | Readings |
| --- | --- | ---: | ---: |
| `15a3a45c61` | `07baa98a4d` | 17,192 | 507 |
| `508436a0cc` | `c3b416afe4` | 17,392 | 512 |
| `e34327dccf` | `b949dd6e5d` | 17,392 | 512 |
| `cdc06908db` | `0b8382392d` | 17,672 | 519 |

The third pair also agreed on all 84 individual and 874 stateful
Culture decisions with the option to lead with Theaters enabled.
Theater Squares appeared in 27 and 173 replies. In the fourth pair's
six recordings they appeared in 29 and 171.

## Repeating the comparisons

Use `clock_export` at both named commits with the same runner type for
each pair. Play at Prince on Continents, Online, with all victories unless
specified. For example, the first block of automatic lineups runs with

```sh
cargo run --profile games --features developer-tools --bin clock_export -- \
    --field site --players 4 --start-seed 270124000 --games 360 --brief yes
```

For the Arena, `--field site` uses planet maps. Read the strategy in the
winning seat from `strategies::table(players, seed)`. Count every Culture
win and separately count wins by `tourist` on maps with that player.

For flat maps use `--field roster --roster FILE`. A roster has `agents`
mapping each label to itself and `tables` mapping the decimal seed to the
labels in seat order. Start a new Python `random.Random(seed)` for each
map. Insert `tourist` at `i % players` after drawing the other players,
with i starting at zero in each block.

* **Jack** fills every other seat with `jack`.
* **Mixed** calls
  `sample("jack siege moonshot holy swing tally forward foundry".split(), players - 1)`
  on the generator.
* **Defense** sets the agent for `tourist` to
  `{"name":"tourist","level":L,"live":true,"person":true}`.
  This fixes its controller and hides its plan from the table. The game
  still runs in the simulator. At level 0 take the first `players - 1`
  from `moonshot siege swing holy tally`. At levels 1 and 2 use one
  `moonshot` and fill the remaining seats with `jack`. Shuffle opponents
  with the generator. Compare each level to its own control.

In the table, each pair of numbers is **first seed / number of games**.

| Field | Players | Development | Confirmation |
| --- | ---: | --- | --- |
| Arena | 4 | 270124000 / 360 and 270354000 / 840 | 270820000 / 1,200 |
| Arena | 6 | 270126000 / 420 and 270356000 / 2,280 | 270824000 / 2,700 |
| Jack | 4 | 270111000 / 360 | 270710000 / 600 |
| Jack | 6 | 270112000 / 240 | 270712000 / 600 |
| Mixed | 4 | 270114000 / 360 | 270714000 / 900 |
| Mixed | 6 | 270113000 / 300 | 270716000 / 900 |
| Defense, level 0 | 4 | 270134000 / 320 | 270729000 / 250 |
| Defense, level 0 | 6 | 270136000 / 240 | 270730000 / 250 |
| Defense, level 1 | 4 | 270144000 / 320 | 270725000 / 410 |
| Defense, level 1 | 6 | 270146000 / 240 | 270726000 / 410 |
| Defense, level 2 | 4 | 270154000 / 320 | 270727000 / 220 |
| Defense, level 2 | 6 | 270156000 / 240 | 270728000 / 220 |

Development also has two blocks of 240 six-player maps. From 270115000
use Mixed with only Science, Culture, Domination and Score open. From
270116000 take `holy jack swing forward` in that order and sample one
more from `foundry tally moonshot siege`.

For the other 1,768 development maps, use Mixed starting at
`270467000 + 1000 * row`. The wins are CultureShock's. A uniform bonus sets
each agent to
`{"name":label,"level":bonus}`.

| Row | Players | Map | Speed | Bonus | Games | Culture wins before / after | Change [95% interval] |
| ---: | ---: | --- | --- | ---: | ---: | ---: | ---: |
| 0 | 3 | Continents | Online | 0 | 240 | 50 / 65 | +6.25 [+0.94, +11.56] |
| 1 | 8 | Continents | Online | 0 | 120 | 0 / 1 | +0.83 [-5.07, +5.20] |
| 2 | 4 | Continents | Online | 1 | 320 | 20 / 37 | +5.31 [+1.63, +9.00] |
| 3 | 6 | Continents | Online | 1 | 240 | 6 / 5 | -0.42 [-6.16, +5.11] |
| 4 | 4 | Continents | Online | 3 | 320 | 26 / 23 | -0.94 [-4.46, +2.59] |
| 5 | 6 | Continents | Online | 3 | 240 | 7 / 2 | -2.08 [-5.23, +0.88] |
| 6 | 4 | Pangaea | Quick | 0 | 180 | 12 / 10 | -1.11 [-9.68, +6.83] |
| 7 | 6 | Pangaea | Standard | 0 | 108 | 0 / 0 | +0.00 [-2.74, +2.74] |

### Additional checks

To let only CultureShock use the change, play 1,200 Mixed games locally
at each size, from 270914000 for four and 270916000 for six. In a test
copy of the revised build, add the following condition to
`plays_culture_free_for_all`. Only `tourist` announces Culture.

```rust
self.line_up.get(pid) == Some(&super::SeatPlan::PlaysFor(VictoryTarget::Culture))
```

To give only one responder the change, start four 600-game blocks at
`271240000 + 1000 * i`. Use the level 1 defense field. For i = 0 and 1
put MoonshotFactory first in the list to shuffle with four and six
players respectively. Set every JackOfAllTrades seat to `"live":true`. For
i = 2 and 3, exchange the first two names before shuffling and set
`"live":true` on every seat except that first JackOfAllTrades. Keep the
attacker in a person's seat with `"live":true` throughout.

For the comparison after integrating main, use `508436a0cc` against
`c3b416afe4`. Play four and six players in that order. Use local builds
for Arena (360, 720) and hosted runners for Mixed (480, 600), level 1
defense (180, 180) and level 2 defense (180, 180). Start the eight
blocks at `271110000 + 1000 * i`, with i starting at zero.

For each Deity profile run `gene_screen` with `profile_cli_args` from
`tools/deity_gene_screen.py`, `--deployment-genome` and `--live-genome`
with the 626 tags from `baseline_genome("live")`. Use two blocks of 150
games per profile. Start `rhai-5-live-whole` at 270541000 and 270641000
and `rhai-5-live-science` at 270542000 and 270642000.

### Replays

In a test copy of `clock_export`, add a local reading inside
`if faith_turn != Some(game.turn)` at multiples of five and one after the
turn loop. For the Culture player's index `p`, record
`game.players[p].government`,
`game.players[p].counters.get("purchased:rock_band")` (zero if missing)
and `game.foreign_tourists(p)`. The threshold is one plus the largest
`game.domestic_tourists(q)` over the other living majors. These readings
covered the first 96 maps of each Mixed roster and of the four-player
level 2 and six-player level 1 defense fields. The results agreed with the
hosted winners, victory types and finishing turns.

For each of these comparisons use 12 mixed maps, remove `--brief yes`
and give `clock_export` the option `--every 10`. Compare the entire JSON
result on each seed, including the readings for every seat.

| Players | First seed | Extra options |
| ---: | ---: | --- |
| 2 | 270940000 | None |
| 4 | 270942000 | `--teams 2` |
| 4 | 270944000 | `--victories domination,science,religious,diplomatic,score` |

Set `live_decisions.LEDGER` to `890a1a9b2539d1b039b8aaf3a0ffac8fa1f1bbff`
and call `live_decisions.fetch_games(directory, 2)` to get two games per
category. Replay the same 14 recorded games with both builds of
`civvis_orders` using `tools/live_decisions.py record` and
`compare`. Also run `tools/compare_deciders.py` on the captured events
with `--from-events --victory culture --victory science --victory domination --reach theater_square`,
both with and without `--whole-games`. These are checks for unplanned
changes in decisions. The replays overlap and cannot measure a win rate.
For the Theater trial repeat both comparisons with
`--victory culture --with culture-theaters-lead-the-campuses --reach theater_square`.

### How to read small changes

With at least 20 changed outcomes, take 1.96 times the sample standard
error of the paired differences on either side of the mean. For 1 to 19
changes, combine 97.5% exact binomial intervals for the probability of a
change and the fraction of changes that are gains. Use the extremes of
`change probability × (2 × gain fraction − 1)`. With none, the 95% upper
bound on either direction is `1 − 0.05^(1/n)` for n maps.
