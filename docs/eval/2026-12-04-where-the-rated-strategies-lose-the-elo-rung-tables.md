# Where the rated strategies lose the Elo rung tables

_2026-12-04 · `e4ad9d4ec8` (gene `every-lane-fights-the-conversion`, #6488)_

## What was asked

Where do the seven Deployment-chassis agents of the strategy Elo table
(`jack`, `siege`, `moonshot`, `tourist`, `holy`, `swing`, `forward`) lose their
tables against a level's stand-in, and what raises their rating against it
without fitting the fix to the tables that showed the loss?

## How it was measured

Strategy Elo rung tables (`strategy_elo`: four majors, Tiny, Online speed, 250
turns; `stock` with a level's handicap against three roster agents), played on
the CI runner. Every arm plays the same tables, so each comparison is paired.
An arm switches gene tags on for every Deployment-chassis seat at once, which
is what a deployment genome that held them would do.

- Seed 20261111 (the published log's): 56 Emperor, 36 Immortal, 8 King and 32
  Deity tables. Seed 20261204, dealt after the gene was written: 24 Emperor,
  32 Immortal and 32 Deity tables. 220 distinct tables. A table replays
  exactly when the code under it has not changed, so only distinct tables are
  counted.
- Arms: the deployment genome as it is; `every-lane-fights-the-conversion`
  alone (first seed, not Deity); that gene with `faith-war-at-match-point`,
  `faith-war-on-a-small-world` and `own-flip-faith-war-asks-no-power` ("the
  four"); those three without it (24 Immortal tables); the four with
  `culture-threat-early`, `campaign-weighs-the-tourism-leader`,
  `raids-cut-tourism`, `culture-denial-heist` and `no-free-passage` (second
  seed); and a Monument claim for every lane, written for this study and not
  merged (first seed, Deity and Immortal).
- 48 pool tables (four roster agents at Prince) for the gene and for the four.
- The harness (a per-seat trace every ten turns and the tag switch) is in the
  history of #6488 and #6555, commits `7e81663f70` and `eb4574c10c`; it is not
  on `main`. Intervals are 95%: paired table differences for win counts, a
  paired bootstrap of the table's own fit for Elo gaps.

Published log read first (`data/strategy_elo_games.jsonl`, 10,800 tables): the
stand-in won 191 of 720 King tables (172 Religious), 507 of 720 Emperor (348
Religious at a median turn 95, 133 Culture at 93), 1,194 of 1,440 Immortal
(670 Religious at 88, 461 Culture at 89) and 2,748 of 2,880 Deity (1,701
Culture at 58, 982 Religious at 77). The agents' own wins come at turns 135 to
195.

## What it measured

**They are converted at peace.** Of the Deployment seats that lost a traced
table to a Religious victory, 6 of 86 on rung tables and 2 of 47 on pool
tables were at war with anyone at the end. `CondemnHeretic` needs a war with
the spreader's owner, and the three answers the genome already deploys (the
faith war, the heretic hunt, the religious interception) ran on the
Domination lane alone.

**Tables our seven agents won, genome as it is → the four genes:**

| Rung | First seed | Second seed | Both |
| --- | --- | --- | --- |
| King | 5 → 6 of 8 | | 5 → 6 of 8 |
| Emperor | 21 → 33 of 56 (+21.4 pp ± 12.9) | 2 → 7 of 24 (+20.8 pp ± 16.6) | 23 → 40 of 80 |
| Immortal | 4 → 11 of 36 (+19.4 pp ± 15.3) | 7 → 10 of 32 (+9.4 pp ± 10.3) | 11 → 21 of 68 |
| Deity | 5 → 6 of 32 (+3.1 pp ± 6.1) | 1 → 2 of 32 (+3.1 pp ± 10.7) | 6 → 8 of 64 |

- Elo gap, the seven agents' mean minus the rung seat. First seed: Emperor
  −242 → −56 (+186, +92 to +311), Immortal −471 → −252 (+219, +102 to +419),
  Deity −503 → −427 (+76, −3 to +149). Second seed: Emperor −527 → −291
  (+236, +83 to +407), Immortal −386 → −274 (+111, +4 to +202), Deity −674 →
  −566 (+108, −222 to +336).
- The stand-in's 173 wins on the 220 tables became 143: Religious 110 → 51,
  Culture 56 → 72, Science 6 → 19.
- The gene alone, first seed, 100 tables below Deity: our agents 30 → 40
  (Emperor +12.5 pp ± 10.1, Immortal +5.6 pp ± 7.6). The other three without
  it, 24 Immortal tables: 2 → 3; all four on those tables, 8.
- By agent, 220 tables: `tourist` 6 → 9 of 66, `jack` 2 → 6 of 62, `forward`
  3 → 9 of 73, `siege` 4 → 9 of 67, `moonshot` 4 → 11 of 68, `swing` 6 → 12
  of 59, `holy` 20 → 19 of 68.
- Each agent's own Elo against the mean of the Emperor, Immortal and Deity
  rung seats, one fit over all 268 paired tables (220 rung, 48 pool), with a
  paired bootstrap of the change: `tourist` +130 (+39 to +238), `jack` +174
  (+88 to +299), `forward` +163 (+71 to +293), `siege` +192 (+108 to +293),
  `moonshot` +209 (+87 to +372), `swing` +205 (+100 to +340), `holy` −7 (−74
  to +58). The seven's mean: −431 → −278 (+152, +109 to +218).
- Pool tables (48): `holy` won 16 of the 20 it sat at, 12 with the gene and
  10 with the four; the other six agents won 31, 36 and 38. Religious endings
  23, 16 and 13.
- Cost, first seed, Emperor and Immortal: cities lost 41 → 55 (gene) → 93
  (the four), cities taken 84 → 131 → 195; Emperor median end turn 122 → 150.5
  → 175.

**What is left is the Culture clock.** With the four on, half of the
stand-in's remaining wins are Culture (72 of 143), and 39 of the 64 Deity
tables.

- Its visitors arrive in waves, one from each rival within a few turns of each
  other. Second seed, Deity, genome as it is: 18 Culture wins of 32. Nine
  came by turn 55 with 2 or 3 visitors, five at turns 62 to 70 with 6 to 10,
  three at turns 82 to 91 with 10 to 14 and one at turn 144, every one by a
  margin of one or two tourists. A wave takes one tourist out of each seat's
  pool, so the first is held only by a seat with 400 lifetime Culture when it
  lands; in the nine losses our best seat had 278 to 359.
- First seed, Deity: no table whose best seat had 400 lifetime Culture at turn
  50 was lost to a Culture victory before turn 99; 3 of 9 with 300 to 399 and
  4 of 9 under 300 were lost to one by turn 60.
- The threat reading does not see the first wave. It is foreign tourists over
  the largest other domestic count (`rival_culture_pressures`), which is 0
  until the turn the wave lands and the table ends.
- Passage and trade are not what feeds it early. At turn 50 our seats granted
  the stand-in open borders in 22% (Deity), 27% (Immortal) and 43% (Emperor)
  of seats, and it ran a trade route into 9%, 7% and 3% (33%, 27% and 40% by
  turn 90). Half our seats were its declared friends at turn 50.
- The five culture-denial genes on top of the four (second seed, 88 tables):
  our agents 19 → 21, the stand-in's Culture wins 41 → 35.
- A Monument claim for every lane (first seed): lifetime Culture +13% at turn
  50 and +16% at turn 70, Monuments in 82% of cities at turn 50 against 60%.
  Deity first-wave losses 7 → 4 of 32, and the stand-in won those tables by
  religion instead: our agents 7 → 8 of 56 without the four, 14 → 13 with
  them.

**`holy` does not gain.** With the four on it lost 41 tables to the stand-in:
31 on Culture, 6 on Religion, 4 on Science. In 19 of the 41 its own cities
held the stand-in's faith at the end, and in 37 it was at war with it at no
ten-turn mark.
The gene keeps the faith war and the interception closed on the Religion
lane.

Opening both on the Religion lane as well (a study switch on the four genes,
commit `7c55cc1a25` of #6568; second seed, the 116 rung tables `holy` sits at
among 140 Emperor, 140 Immortal and 100 Deity) changes what `holy` does and
not what it wins: 33 tables with the lane closed and 33 with it open (+0.0 pp
± 4.8; gained 4, lost 4; Emperor 19 → 20 of 41, Immortal 11 → 10 of 45,
Deity 3 → 3 of 30). It was at war with the stand-in in 45 tables against 8
and ended holding the stand-in's faith in 37 against 48, and it lost 100
cities against 58. With the lane closed the stand-in's wins on those 116
tables were 49 Culture, 18 Religious and 8 Science.

**What this does not measure.** The fleet's screen gives a gene to one seat in
four, alone; these tables give it to every Deployment seat at once. A seat
that fights the converter pays for a war the other seats also profit from, so
the two can disagree. The gene's six-game fires probe in the fleet's shape
read 0 wins in 9 seats with it against 6 in 27 without (−22 pp ± 38). In live
Civilization VI a rival Religious victory is 1 of the last 115 Lv 8 Deity
losses (`live_status.py`), so none of this is expected in the live win rate.

## What was decided

- **Shipped:** `every-lane-fights-the-conversion` (#6488), opt-in and off by
  default. It moves no gate; the faith-war family's own tests still decide
  each war.
- **Not decided here:** whether the rated agents carry it. The +30 tables of
  220 belong to the four genes together, and the gene alone to +10 of 100 on
  one seed; the three others read as nulls in the fleet's ranking because
  outside the Domination lane their war never opened. The reporting batches
  price each gene by itself and decide the deployment genome.
- **Withheld:** the Monument claim. It raised Culture and moved the first
  wave, and it did not raise wins.
- **Left as it is:** the Religion lane stays out of the gene's faith war and
  interception. Opening them gained `holy` nothing and cost it cities.
- **Unresolved:** Deity. Denying the Religious clock hands the stand-in the
  Culture or Science one (Religious 27 → 12, Culture 30 → 39 on 64 tables),
  and our own victories still come after turn 135. The first Culture wave is
  the nearest target: a seat needs 400 lifetime Culture by about turn 50, and
  a reading of the pressure before the first visitor lands.
