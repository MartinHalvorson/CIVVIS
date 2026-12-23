# Victory clocks fitted at every table, and for mirrored games

_2026-12-23 · follows `docs/eval/2026-12-22-victory-clock-self-play-fit.md` ·
followed by `docs/eval/2026-12-23-victory-clock-refit-later-games.md`, which
refits the table on more games and carries Settler; the figures here are of
the fit as it first shipped_

## What was asked

The operator asked for the turns-from-victory estimates to be made as accurate
as they can be. The first study fitted the clocks to the engine's own games
and shipped them at one table: six majors, Online speed, Prince. It left open
every other size, speed and difficulty, games mirrored from Civilization VI,
and the Domination and Score roads. This is those.

Four questions:

1. Can one fit read every table, and how close is it away from the stock one?
2. Where should it be published, and on what evidence?
3. How far out are the clocks of a mirrored game of Civilization VI, and does
   a fit of recorded games do better?
4. What can be said of the Domination and Score roads?

## How it was measured

**The engine's own games.** 3,426 games of the site's pool of agents, exported
by `clock_export` as in the first study:

- The 2,720 `site` games of the first study: 2,000 at the stock table, and
  720 at eight other shapes (four seats, eight seats, Standard speed, Deity,
  two other maps, two sets of victories switched off).
- A draw of tables: `tools/victory_clock_fit/play_tables.py draw`, batches 0
  to 96 and 300 to 356, four games a batch (three for batches 47 to 96), 566
  games. A batch is one shape drawn from its own number: two to twelve
  majors, the five speeds, the eight difficulties, seven maps, and one batch
  in five with Diplomatic or Diplomatic and Religious victory off.
- 140 games at shapes named one at a time (`play_tables.py shape`), to bring
  every size, speed and difficulty to forty games or more. They are listed at
  the end.

The draw and the named shapes were played on main at `11dadd2dff` with this
change's exporter; a seed plays the same game on the same engine. They ended by
Religion 1,594 times, Science 923, Culture 524, Diplomacy 384 and Domination
once (a duel). The 600 `screen` games of the first study are scored beside
them and never fitted on.

**Mirrored games.** 157 finished games of Civilization VI, played through
the live bridge in November and early December 2026 and kept whole, each
replayed turn by turn through the engine's mirror (`odds_export --replay RUN --every 5
--clock-growth 1.5`), which now writes the same readings a played game does.
In a mirrored game one seat is ours and every other is the game's own rival,
seen only through the figures the game publishes. 21 games had been given a
turn limit of their own (120, 248, 249 or 650 turns) and are left out: the
readings count on the speed's own limit. Of the 136 left, 90 are six-major
games (78 at Deity, 9 at Immortal, 3 at Emperor) and 46 are duels. They ended
by Science 59 times, Domination 27 (every one a duel), Diplomacy 22, Score
19, Culture 6 and Religion 3.

**One fit for every table.** The first study found that a fit made at one
table is lost at another: with four seats its Religious clock was 112 turns
out. So the table's shape is now three more readings of every regime (the
majors dealt, the logarithm of the speed's turn limit over Online's, and the
difficulty's rung), and one model for each regime is fitted on the games of
every table together. The model, the censored weights and the hidden units
are the first study's, unchanged. Nothing was tuned on these games.

**Scored five parts apart.** The games are split in five by a hash of the
seed. Every game is scored by clocks fitted on the other four parts, beside
the forecaster's own clocks for the same boards; the table that ships is
fitted on all of them. The measures are the first study's: the miss of the
winner's own clock on the road it won by, and the miss of the soonest clock
on the table against the turn the game really ended, each in turns of the
game, with a 95% interval from resampling whole games.

**The rule a fit is published by.** A size, a speed or a difficulty is
*carried* when forty or more of its games were scored and the fitted clocks
were the closer on them by both measures. A shape is published to when its
size, its speed and its difficulty are each carried, and each two of the
three were played together in eight games or more. That last condition is
waived for a kind of pair (a size with a speed, say) only when the games
show it is not needed, which the next paragraph tests. A road keeps its
fitted clock only if twenty or more games were won by it at a carried size.
The rule is worked again from the record by
`tools/test_victory_clock_fit.py`, and the engine's list of tables is checked
against the record by a unit test.

**Values never fitted on together.** For each two of the three axes, every
pair of values but the stock table's own was put whole into one of five
parts, and each pair's games were scored by clocks fitted on games none of
which had the two values together (each value alone they had). Fifteen fits,
each from two starts and sixty epochs, where the shipped fit takes four and
a hundred and twenty.

**Two fits.** A mirrored board is not read by the fit of the engine's own
games (measured below), so recorded games of Civilization VI have a fit of
their own, made the same way and published by the same rule: a straight line
for every regime, since there are a hundred and some games and the rivals
are seen through a handful of figures. A board is a mirror when it carries
anything a host showed its seat.

**The same number in both places.** As in the first study, the readings are
taken by one piece of Rust for the export and for the published clock, a unit
test evaluates the checked-in table on recorded rows and compares the answers
with the fit's own, and the table and the list of shapes are generated from
the record `tools/victory_clock_fit/clock_model.json`.

## What it measured

### The engine's own games

Every game scored by clocks fitted without its part
(`python3 tools/victory_clock_fit/report.py` prints all of it):

| Games | Winner's own clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after |
|---|---|---|---|---|---|---|---|---|
| The stock table, 2,403 | 28.6 | 10.3 | 17.4 to 19.2 | 18.5 | 11.0 | 7.1 to 8.0 | 19% | 48% |
| Every other table, 1,023 | 26.7 | 16.2 | 9.0 to 12.0 | 36.7 | 16.8 | 18.0 to 21.9 | 32% | 56% |
| Every table published to, 3,355 | 28.1 | 11.6 | 15.7 to 17.4 | 23.1 | 12.4 | 10.1 to 11.4 | 22% | 50% |

The stock table reads as it did when it was fitted alone (10.5 and 11.1 in the
first study): the other tables cost it nothing. Away from it the soonest
clock's median ran 17 turns late and now runs 1.5 early, and the winner had
no clock at all on its road in 39% of readings and now has one in all but a
handful.

The winner's own clock at the other tables, road by road:

| 1,023 games at other tables | Rows | No clock, before | after | Mean miss, before | after | Median miss, before | after |
|---|---|---|---|---|---|---|---|
| Science | 12675 | 1% | 1% | 19.8 | 6.9 | 14.0 | 4.6 |
| Culture | 3044 | 88% | 0% | 74.4 | 21.0 | 28.8 | 13.4 |
| Religious | 12166 | 68% | 0% | 37.1 | 23.7 | 33.0 | 15.0 |
| Diplomatic | 1312 | 35% | 0% | 60.5 | 25.6 | 39.2 | 13.6 |

Along each axis, every game of a value together, in the game's own turns (a
Marathon game has six turns for each one of an Online game):

| Majors | Games | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after | Carried |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 | 87 | 32.3 | 24.6 | 85.6 | 25.7 | +44.7 | +3.9 | 37% | 78% | yes |
| 3 | 76 | 29.9 | 20.4 | 53.4 | 27.9 | +24.7 | -12.6 | 33% | 62% | yes |
| 4 | 178 | 32.2 | 14.8 | 44.6 | 14.4 | +31.5 | -0.1 | 25% | 68% | yes |
| 5 | 82 | 34.3 | 17.9 | 45.2 | 25.3 | +24.5 | -2.6 | 29% | 58% | yes |
| 6 | 2618 | 28.7 | 10.8 | 20.2 | 11.6 | +13.2 | -2.2 | 20% | 49% | yes |
| 7 | 45 | 20.1 | 11.3 | 20.1 | 11.4 | +10.1 | -2.4 | 44% | 49% | yes |
| 8 | 160 | 26.5 | 16.4 | 27.9 | 14.5 | +9.4 | -0.6 | 34% | 43% | yes |
| 9 | 47 | 19.3 | 11.7 | 19.2 | 8.4 | +9.5 | +0.8 | 37% | 51% | yes |
| 10 | 46 | 23.5 | 13.4 | 17.8 | 8.8 | +8.5 | -2.4 | 42% | 41% | yes |
| 11 | 47 | 13.9 | 10.4 | 13.2 | 8.0 | +3.6 | -2.2 | 42% | 47% | yes |
| 12 | 40 | 29.6 | 17.3 | 23.3 | 16.0 | +5.2 | -5.5 | 40% | 44% | yes |

| Speed | Games | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after | Carried |
|---|---|---|---|---|---|---|---|---|---|---|
| Online | 2949 | 26.4 | 10.1 | 18.7 | 10.6 | +12.5 | -2.0 | 21% | 48% | yes |
| Quick | 158 | 21.1 | 15.3 | 28.8 | 16.5 | +12.8 | -3.4 | 38% | 59% | yes |
| Standard | 173 | 36.6 | 22.9 | 51.0 | 24.2 | +38.6 | -2.1 | 28% | 67% | yes |
| Epic | 101 | 51.3 | 26.9 | 76.8 | 28.3 | +47.1 | -1.7 | 39% | 62% | yes |
| Marathon | 45 | 102.7 | 73.2 | 197.1 | 83.8 | +110.3 | -25.8 | 33% | 51% | yes |

| Difficulty | Games | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after | Carried |
|---|---|---|---|---|---|---|---|---|---|---|
| Settler | 71 | 22.2 | 24.0 | 36.7 | 20.2 | +10.6 | +0.3 | 35% | 55% | no |
| Chieftain | 61 | 22.4 | 17.2 | 22.4 | 15.3 | +8.5 | -2.5 | 34% | 51% | yes |
| Warlord | 56 | 26.0 | 17.3 | 44.1 | 23.6 | +12.2 | -2.3 | 36% | 49% | yes |
| Prince | 2761 | 28.5 | 11.4 | 21.5 | 12.1 | +13.3 | -2.2 | 20% | 50% | yes |
| King | 57 | 21.1 | 12.9 | 27.7 | 14.0 | +12.4 | -1.1 | 41% | 58% | yes |
| Emperor | 104 | 28.4 | 16.6 | 44.6 | 17.1 | +19.1 | -0.4 | 37% | 58% | yes |
| Immortal | 91 | 23.3 | 10.7 | 31.8 | 11.2 | +14.7 | -2.3 | 42% | 49% | yes |
| Deity | 225 | 29.9 | 9.0 | 30.8 | 10.1 | +17.6 | -1.0 | 38% | 51% | yes |

- **Every size from two majors to twelve is carried, and every speed.** The
  fitted clocks are the closer on both measures at each. The gain is largest
  where the forecaster was furthest out: in a duel its soonest clock missed
  the end by 86 turns and now misses by 26.
- **The slower the speed, the further out in turns, and no further in share
  of the game.** A Marathon winner's clock is 73 turns out of 1,500, which is
  12 of an Online game's 250; Online's own is 10. Marathon is the thinnest
  speed (45 games) and its soonest clock runs a median 26 turns early, 4 at
  Online's scale.
- **Settler is not carried.** Its table's soonest clock is closer by 16
  turns, but the winner's own clock is not (24.0 against 22.2; the interval
  of what the fit takes off is -6.7 to 3.6). By the rule it keeps the
  forecaster's clocks.
- **Another map, or victories switched off, is the same table,** as in the
  first study: on every map and with either set of victories off the fitted
  clocks are the closer (the report has the rows).

### Values never fitted on together

| Pair | Pairs | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after |
|---|---|---|---|---|---|---|---|---|---|---|
| A size with a difficulty | 75 | 951 | 25.4 | 15.5 | 8.5 to 11.5 | 33.8 | 15.1 | 16.8 to 20.6 | 34% | 54% |
| A size with a speed | 48 | 899 | 27.5 | 18.4 | 7.4 to 10.9 | 39.0 | 18.2 | 18.7 to 23.2 | 32% | 57% |
| A speed with a difficulty | 36 | 826 | 27.7 | 18.8 | 7.2 to 10.6 | 40.4 | 18.8 | 19.2 to 24.1 | 35% | 55% |

A pair of values the fit never saw together reads about two turns further
out than the same tables do with the pair fitted on (16.2 and 16.8 above),
and nine to twenty turns closer than the forecaster. So no two values have to
have been played together, and the fit is published at every shape of the
carried values: eleven sizes, five speeds and seven difficulties, 385 shapes.
Of the 167 pairs of those values the games on record have 101 together eight
times or more and 19 never (twelve majors at King, say, or Marathon at
Chieftain); those, and most whole shapes, are published on this evidence and
not on games of their own.

### Mirrored games of Civilization VI

The same boards three ways: the forecaster, the fit of the engine's own
games, and a fit of mirrored games scored five parts apart.

| 136 mirrored games | Winner's own clock | Soonest clock | Winner and road named |
|---|---|---|---|
| The forecaster | 13.7 | 25.4 | 33% |
| The fit of the engine's own games | 14.5 | 35.5 | 25% |
| What that fit takes off, 95% | -5.2 to 3.1 | -12.6 to -7.7 | |

The fit of the engine's own games is no closer for the seat that wins and
ten turns further out for the table. It expects a rival to finish a road the
way a roster agent does, and it is given a board on which five seats are
known only by report. It is never published on a mirror.

The mirror's own fit, along the two axes the recorded games vary on:

| Mirrored games | Games | Winner's clock, before | after | Soonest clock, before | after | Carried |
|---|---|---|---|---|---|---|
| 6 majors | 90 | 19.6 | 8.9 | 16.6 | 11.8 | yes |
| 2 majors | 46 | 4.8 | 4.8 | 41.0 | 41.0 | no |
| Deity | 118 | 14.6 | 6.5 | 25.8 | 22.1 | yes |
| Immortal | 11 | 16.5 | 11.9 | 23.2 | 24.3 | no |
| Emperor | 7 | 3.7 | 14.0 | 22.0 | 22.5 | no |

It is published at the one shape that leaves: six majors, Online, Deity. On
that shape's 78 games, each scored by clocks fitted without its part:

| 78 mirrored games at six majors, Online, Deity | Before | After |
|---|---|---|
| Winner's own clock, mean miss | 20.5 | 7.2 |
| 95% over games | 17.7 to 24.2 | 6.1 to 8.4 |
| Science (1,917 rows) | 18.5 | 6.3 |
| Diplomatic (595 rows) | 24.5 | 8.6 |
| Winner has no clock on its road | 52% | 46% |
| Soonest clock on the table, mean miss | 16.7 | 10.9 |
| 95% over games | 15.4 to 18.3 | 9.4 to 12.5 |
| Median clock minus real | +1.7 | -1.8 |
| Winner and road named | 27% | 35% |

- **Science and Diplomacy keep a fitted clock** (59 and 22 six-major games
  won by them). A Diplomatic winner now always has a clock; it had none in
  29% of readings.
- **Culture and Religion keep the forecaster's** (6 and 3 games won by them:
  too few to fit). The forecaster has no clock at all for a mirrored Culture
  winner, and that stays so until more such games are on record.
- **A rival our seat has not met has no clock from either.** That is the 56%
  of a Science winner's readings with no clock, before and after: nothing is
  known of the seat. No fit can fill it.
- **Duels keep the forecaster's.** Every recorded duel ended by Domination
  or Score. A Domination model fitted on them read the winner's clock a
  little closer (33 turns out to 26, with a clock in 72% of readings where
  the forecaster has one in 14%) and the table's soonest clock further out
  (41 to 44), at every censored weight tried. It is not shipped.
- **Immortal and Emperor keep the forecaster's:** 11 and 7 games, and the
  fitted clocks were not the closer on both measures.

### Domination and Score

The Domination road now has readings of its own (capitals held and still to
take, the march to the nearest, the seat's army against the strongest rival's
and against all of them, whether it can take a walled city, its wars, and the
planner's own count) and a regime in both fits. Neither fit ships a model for
it:

- In the engine's own games the roster's agents do not conquer: one game in
  3,426 ended by Domination, a duel. There is nothing to fit, and where the
  forecaster does put a Domination clock on a seat (7,019 readings) the game
  was over before it ran out in all but 0.7% of them.
- In mirrored games all 27 conquests are duels, and the fit of them is the
  one just described.

Score ends a game on its turn limit, which is known: wherever the forecaster
puts a Score clock on the seat that goes on to win by it, the clock is one
turn out, in every recorded game. It puts one there only while that seat
leads on score (88% of such readings in mirrored games, 32% on the screen).
Who will lead at the limit is a question of odds, not of a clock, so Score
keeps the forecaster.

### On games played after the fit

While this was being measured main moved 31 commits, among them five
published batches of the roster's genomes and three changes to how Religion
seats play. So before shipping, games were played on main at `3c548f9d34`
with this change merged, by the build that carries the table, on seeds never
fitted on, and scored with `score.py --write`, which keeps the scores in
`tools/victory_clock_fit/fresh.json`: 200 at the stock table (seeds
20261223900000 to 20261223900199), 100 at a draw of 25 of the shapes
published to, and 152 more at Standard, Epic and Marathon at every size from
two majors to twelve (252 away from the stock table, at 62 shapes).

| Played after the fit | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after | Median clock minus real, before | after |
|---|---|---|---|---|---|---|---|---|---|---|---|
| The stock table | 200 | 25.8 | 11.4 | 11.6 to 17.2 | 19.3 | 13.1 | 4.2 to 8.1 | 17% | 46% | +12.2 | -4.5 |
| Every other table | 252 | 55.8 | 37.5 | 10.6 to 26.1 | 94.7 | 36.6 | 48.6 to 68.6 | 28% | 55% | +32.0 | -3.0 |
| Other tables, Online | 20 | 20.2 | 12.4 | 2.9 to 14.3 | 14.9 | 11.2 | -1.2 to 9.3 | 29% | 60% | +7.6 | -6.5 |
| Other tables, Quick | 16 | 18.3 | 14.7 | -1.7 to 11.4 | 25.5 | 12.3 | 8.4 to 19.2 | 33% | 53% | +13.0 | +1.5 |
| Other tables, Standard | 48 | 32.4 | 19.3 | 7.5 to 19.1 | 33.3 | 17.8 | 10.8 to 20.4 | 35% | 52% | +18.6 | -2.6 |
| Other tables, Epic | 68 | 51.1 | 29.5 | 12.1 to 30.2 | 79.4 | 31.6 | 33.2 to 62.9 | 30% | 59% | +48.8 | -1.7 |
| Other tables, Marathon | 100 | 108.9 | 69.8 | 19.5 to 58.1 | 191.0 | 67.3 | 101.7 to 147.8 | 21% | 54% | +130.9 | -5.4 |

- **The fitted clocks are the closer at every speed,** on a later engine and
  on games the fit never saw. Marathon, the thinnest speed in the fit, reads
  as its held-out games said it would (69.8 here, 73.2 there) on a hundred
  games.
- **The stock table shows half a day's age.** Its winner's clock is 11.4
  turns out where the held-out games gave 10.3, and its soonest clock 13.1
  against 11.0, running 4.5 turns early against 2.2: games on the later
  engine ended three turns later (turn 174 on average, against 171). The
  roster and the engine move every day and a fit is of the agents it watched;
  it is still 14 turns closer than the forecaster for the seat that wins.
- **A mean over every speed is mostly the slow ones.** A miss is in the
  game's own turns, six of Marathon's to one of Online's, so the second row
  weighs a Marathon game six times an Online one; the rows by speed are the
  ones to read.
- **The forecaster is scored on the readings it has a clock for, and the
  fitted clock on every reading,** which flatters the forecaster where it
  speaks only late in a game. On the Religious road at the other tables it
  has a clock for the seat that wins in 28% of readings and is 35.0 turns out
  on those; the fitted clock is 54.3 out over the whole game and 24.9 on the
  same readings. On the readings both speak on, every road together:

| Winner's own clock on the readings both have one for | Readings | Forecaster | Fitted |
|---|---|---|---|
| The stock table | 2973 | 25.8 | 7.2 |
| Other tables, Online | 388 | 20.2 | 8.8 |
| Other tables, Quick | 221 | 18.3 | 5.8 |
| Other tables, Standard | 997 | 32.4 | 11.1 |
| Other tables, Epic | 958 | 51.1 | 15.0 |
| Other tables, Marathon | 941 | 108.9 | 39.9 |

  The Religious road at Marathon is the one place the two are nearly level
  on shared readings (45.3 and 42.5 turns of 1,500).

The engine's published clocks were compared once more with the fit's own
arithmetic on the readings it exported, on every one of these games and on
nine replayed games of Civilization VI: 341,602 fitted clocks of the engine's
own games at 63 shapes and 1,010 of five mirrored games at six majors,
Online, Deity, all within 0.005 of a turn. Where the fit is not published
the build showed the forecaster's clocks and nothing else: two Settler games,
a mirrored duel, a mirrored Immortal game, and two mirrored games with a
turn limit of their own.

## What was decided

**Shipped.** `AdvancedAi::victory_clocks` publishes the fitted clock for the
Science, Culture, Religious and Diplomatic roads in the engine's own games at
any of two to twelve majors, any speed, and any difficulty from Chieftain to
Deity, on any map and with any victories on; and for the Science and
Diplomatic roads in a game mirrored from Civilization VI at six majors,
Online, Deity. The planner is untouched and keeps `victory_forecasts`.

**Kept on the forecaster, because it was measured and the fit was no
better:** the engine's own games at Settler; mirrored duels; mirrored games
at Immortal and Emperor. **Because there are too few games to fit:** the
Culture and Religious roads of a mirrored game; Domination everywhere.
**Because the readings would not mean what they did in the recorded games:**
a game given a turn limit other than its speed's, one that starts in a later
era, one with teams, a Mercy Rule, more than one victory required or a seat
with a difficulty of its own, and one on a map size other than the one its
number of majors is dealt by default. Score keeps the forecaster because it
is already exact.

**Not shipped: a Domination clock from the recorded duels.** It was fitted
and scored, and it moved the two measures in opposite directions.

**A fit is of the agents it watched,** as before: the `screen` pool's
winner's clock is still closer by the fitted clocks (16.9 to 13.5) and its
table's soonest clock still runs 18 turns early. The same holds for the
mirror: its fit is of the rivals Civilization VI fields at Deity.

**Open.**

- Mirrored Culture and Religious winners need more recorded games (about
  twenty each) before they can have a fitted clock, and mirrored duels need a
  better reading of a conquest than these give.
- The table ages with the roster: about a turn in half a day at the stock
  table. Nothing refits it by itself; a refit is the recipe below, run by
  hand, and `score.py` on a hundred fresh games says when one is due.
- The pairs of values with few games on record, and Settler, are the first
  games to play before a refit: `play_tables.py shape` plays any one of them.
  The 452 games played after this fit are of the later engine and belong in
  the next one.
- To refit: export the games as above, replay the recorded runs, and run
  `python3 tools/victory_clock_fit/fit.py SITE... SCREEN... --mirror
  HOST.jsonl --write --jobs 6`, about a quarter of an hour on six cores. The
  rule decides again where each fit is published, and the tests check the
  record it writes.

## The shapes named one at a time

`play_tables.py shape BIN OUT SEED 4 SEATS SPEED DIFFICULTY MAP VICTORIES`,
with SEED `20261223500000 + 100 × N` for the first 26 rows and
`20261223700000 + 100 × N` for the last 9:

| N | Seats | Speed | Difficulty | Map | Victories on, if not all |
|---|---|---|---|---|---|
| 1 | 2 | online | chieftain | lakes |  |
| 3 | 2 | online | warlord | lakes |  |
| 5 | 2 | online | prince | inland_sea |  |
| 7 | 3 | online | settler | continents |  |
| 9 | 3 | online | king | islands |  |
| 11 | 3 | online | immortal | continents |  |
| 13 | 4 | online | warlord | continents |  |
| 15 | 4 | online | immortal | continents | science, culture, domination, score |
| 17 | 5 | online | settler | continents | science, culture, domination, score |
| 19 | 5 | online | deity | continents |  |
| 21 | 6 | online | settler | islands |  |
| 23 | 6 | online | chieftain | pangaea |  |
| 25 | 6 | online | warlord | inland_sea | science, culture, domination, score |
| 27 | 6 | online | emperor | continents |  |
| 29 | 2 | marathon | settler | fjords |  |
| 31 | 7 | online | prince | continents | science, culture, domination, score |
| 33 | 7 | online | emperor | continents |  |
| 35 | 7 | online | king | continents | science, culture, domination, score |
| 37 | 8 | online | king | continents |  |
| 39 | 8 | online | emperor | continents |  |
| 41 | 9 | online | immortal | islands |  |
| 43 | 9 | online | settler | inland_sea | science, culture, domination, score |
| 45 | 9 | online | warlord | continents |  |
| 47 | 3 | marathon | emperor | pangaea |  |
| 49 | 10 | online | king | continents |  |
| 51 | 10 | online | immortal | islands |  |
| 0 | 11 | online | prince | continents |  |
| 1 | 11 | online | king | continents |  |
| 2 | 9 | online | prince | continents |  |
| 3 | 11 | online | chieftain | continents |  |
| 4 | 9 | online | emperor | continents |  |
| 5 | 11 | online | warlord | continents |  |
| 6 | 11 | online | settler | continents |  |
| 7 | 9 | quick | prince | continents |  |
| 8 | 11 | quick | prince | continents |  |
