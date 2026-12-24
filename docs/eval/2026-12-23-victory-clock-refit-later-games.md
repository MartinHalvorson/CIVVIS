# Victory clocks refitted with the games played since: Settler carried

_2026-12-23 · follows `docs/eval/2026-12-23-victory-clock-every-table.md` ·
followed by `docs/eval/2026-12-23-victory-clock-live-games.md`, which measures
what is left open here; it does not bear out the last section's "a corpus of
the day's engine would" mend the table's age_

## What was asked

The operator asked for the turns-from-victory estimates to be made as accurate
as they can be. The study before this one fitted the clocks at every table and
left three things open: Settler kept the forecaster, the 452 games played to
check that fit were of a later engine and "belong in the next one", and the
slower speeds were the thinnest part of the corpus. This is the next one.

Three questions:

1. Does a refit that takes those games in read closer on games it never saw?
2. Is Settler carried once it has more games?
3. Should a game away from the stock table count for more in the fit, seven
   games in ten being at the stock table?

## How it was measured

**The corpus.** 3,922 games of the site's pool: the 3,426 of the study before,
and 496 played after it by the build that carried its table, on main at
`3c548f9d34`:

- 200 at the stock table and 100 at a draw of 25 of the shapes published to
  (the games that fit was checked on);
- 152 at Standard, Epic and Marathon at every size from two majors to twelve;
- 44 at Settler, four at every size from two majors to twelve.

They are listed at the end. The 600 `screen` games and the 157 replayed games
of Civilization VI are as before.

**Before refitting, would it help?** Three fits of every regime, each scored
on the 300 games the table before was checked on, none of which it had seen:
the corpus of the table before; that and the 152 slow-speed games; and that
and half of the 300, scored on the other half, both halves in turn.

**What a game away from the stock table should count for.** Every game of the
3,922 scored by clocks fitted without its fifth, with the other tables' games
counted a quarter, half, once, twice, three times and five times. The measure
was set before looking: half the stock table's two headline means, each as a
share of its value at once, and half the same averaged over the five speeds
of the other tables.

**The refit** is `fit.py` as before, on the 3,922. **The check** is as
before: games played by the build that carries the refitted table, on main at
`b5e98ceb66` with this change, on seeds never fitted on, scored with
`score.py --write`. The same games are also read by the table before (the
fit's arithmetic on the readings they exported, which the build before
matched to 0.005 of a turn), so the two tables are compared on the same
boards.

## What it measured

### Would a refit help?

| On the 300 games the table before was checked on | Winner's clock, stock table | Soonest clock | Winner's clock, other tables | Soonest clock |
|---|---|---|---|---|
| The forecaster | 25.8 | 19.3 | 37.8 | 49.2 |
| The table before | 11.4 | 13.1 | 26.1 | 23.8 |
| Refitted with the slow-speed games | 11.5 | 13.1 | 25.4 | 23.9 |
| Refitted with those and the other half of the 300 | 11.5 | 13.0 | 24.9 | 23.5 |

At the other tables the last row's winner's clock is 0.35 to 2.31 turns
closer than the table before (95%, games drawn again), nearly all of it at
Standard, Epic and Marathon; the soonest clock is not told apart (-0.17 to
+0.86). At
the stock table the winner's clock is 0.04 to 0.13 of a turn further out and
the soonest clock 0.02 to 0.10 closer: nothing.

**The stock table's age is not mended by a hundred games.** The table before
read the later engine's stock games a turn further out than its held-out
games. Counting the later engine's games three times and eight times in the
fit moved the stock table's winner's clock from 11.5 to 11.6 and 11.8, the
wrong way. A corpus of 2,600 stock games does not turn on 100 new ones, and
weighting them up fits their noise.

### What a game away from the stock table should count for

| Counted | Stock table: winner's clock | soonest | Online | Quick | Standard | Epic | Marathon | Measure |
|---|---|---|---|---|---|---|---|---|
| A quarter | 10.42 | 11.14 | 10.03 / 9.53 | 16.02 / 16.53 | 22.15 / 23.39 | 28.50 / 30.55 | 69.78 / 72.56 | 1.0107 |
| Half | 10.49 | 11.15 | 9.88 / 9.38 | 15.78 / 16.25 | 21.87 / 23.18 | 27.99 / 30.16 | 65.88 / 71.42 | 1.0029 |
| Once | 10.55 | 11.15 | 9.81 / 9.29 | 15.34 / 15.98 | 21.88 / 23.03 | 27.68 / 29.76 | 66.31 / 71.29 | 1.0000 |
| Twice | 10.72 | 11.17 | 9.83 / 9.27 | 15.36 / 15.94 | 22.02 / 23.06 | 27.80 / 29.65 | 66.42 / 70.93 | 1.0048 |
| Three times | 10.83 | 11.18 | 9.81 / 9.23 | 15.26 / 15.89 | 22.13 / 23.01 | 27.74 / 29.56 | 66.49 / 71.10 | 1.0069 |
| Five times | 10.97 | 11.23 | 9.87 / 9.23 | 15.37 / 15.91 | 22.37 / 23.07 | 27.98 / 29.63 | 67.12 / 71.56 | 1.0140 |

(Other tables by speed: winner's clock / soonest clock. Quick fits, as the
censored weights are chosen with.) Counting the other tables for more costs
the stock table a tenth of a turn or more and gives the other tables nothing;
counting them for less gives the stock table less than a tenth and costs the
other tables more. The measure is lowest at once: **every game counts once,**
as before.

### The refit

| Games, each scored by clocks fitted without it | Winner's own clock, before | after | Soonest clock on the table, before | after | Winner and road named, before | after |
|---|---|---|---|---|---|---|
| The stock table, 2,603 | 28.4 | 10.5 | 18.6 | 11.1 | 19% | 48% |
| Every other table, 1,319 | 30.9 | 19.2 | 45.5 | 19.9 | 32% | 56% |
| Every table published to, 3,922 | 29.2 | 13.1 | 26.5 | 13.7 | 23% | 50% |

These are not the table before's figures on more games; a tenth of the
corpus is new, and the new games are the later engine's and the slow speeds'.
The stock table reads 10.5 where it read 10.3 because 200 of its games are
now the later engine's.

**Settler is carried.** On its first 71 games the fitted winner's clock read
no closer than the forecaster's (22.2 to 24.0) and Settler kept the
forecaster. On 115:

| Settler, 115 games, each scored by clocks fitted without it | Before | After |
|---|---|---|
| Winner's own clock, mean miss | 20.1 | 18.9 |
| Soonest clock on the table, mean miss | 30.3 | 17.3 |
| Winner and road named | 32% | 53% |

Closer by both measures on more than forty games: the rule carries it, and
the fit is published at all 440 shapes of two to twelve majors, five speeds
and eight difficulties. The study of values never fitted on together was made
again and waives every kind of pair again (a size with a difficulty: 1,239
games, 30.1 to 18.8 and 43.8 to 19.0; a size with a speed: 1,195 games, 32.0
to 20.8 and 48.1 to 21.2; a speed with a difficulty: 1,122 games, 32.3 to
21.7 and 50.1 to 22.2).

**By speed,** each game scored by clocks fitted without it:

| Speed | Games | Winner's clock, before | after | Soonest clock, before | after |
|---|---|---|---|---|---|
| Online | 3197 | 26.2 | 10.4 | 18.7 | 10.8 |
| Quick | 190 | 20.8 | 15.4 | 28.0 | 15.9 |
| Standard | 221 | 35.5 | 21.9 | 47.8 | 23.1 |
| Epic | 169 | 51.2 | 27.5 | 77.9 | 29.7 |
| Marathon | 145 | 106.9 | 67.0 | 192.9 | 72.1 |

A miss is in the game's own turns: Marathon's 67 of 1,500 are the share of a
game that Online's 10 of 250 are.

**The mirror's fit is unchanged** (the same 136 recorded games; six majors,
Online, Deity; winner's clock 20.5 to 7.2). The refitted clocks of the
engine's own games read mirrored boards no better than the ones before
(soonest clock 25.4 to 35.4) and are still never published there.

### On games played after the refit

360 games played by the build that carries the refitted table, on main at
`b5e98ceb66` with this change, on seeds never fitted on: 200 at the stock
table (seeds 20261224900000 to 20261224900199) and four at each of 40 drawn
shapes of the 440 (seeds 20261224950000 + 100 × batch), 28 of them at
Settler. The scores are in `tools/victory_clock_fit/fresh.json`
(`score.py --write --before` the record this one replaces).

| Played after the refit | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after | Median clock minus real, before | after |
|---|---|---|---|---|---|---|---|---|---|---|---|
| The stock table | 200 | 26.8 | 11.1 | 12.9 to 18.6 | 18.1 | 13.2 | 3.2 to 6.7 | 18% | 46% | +10.7 | -5.6 |
| Every other table | 160 | 43.7 | 29.8 | 5.3 to 23.2 | 76.4 | 30.3 | 36.2 to 57.2 | 26% | 55% | +26.6 | -2.6 |
| Other tables, Online | 32 | 24.5 | 13.4 | 5.6 to 18.2 | 21.2 | 16.2 | 0.5 to 9.2 | 23% | 45% | +9.5 | -6.3 |
| Other tables, Quick | 24 | 21.1 | 19.0 | -4.1 to 9.9 | 25.2 | 16.7 | 2.1 to 16.1 | 28% | 58% | +13.2 | -4.2 |
| Other tables, Standard | 28 | 32.9 | 24.4 | -2.9 to 19.2 | 70.3 | 29.8 | 24.3 to 58.3 | 28% | 61% | +45.0 | +5.4 |
| Other tables, Epic | 40 | 49.8 | 39.1 | -3.9 to 23.5 | 88.5 | 30.2 | 44.2 to 74.5 | 26% | 58% | +55.3 | +3.1 |
| Other tables, Marathon | 36 | 99.4 | 58.5 | 9.0 to 68.9 | 199.3 | 65.5 | 96.6 to 177.0 | 26% | 60% | +132.2 | -7.8 |
| Every table at Settler | 28 | 38.2 | 34.9 | -13.5 to 21.7 | 70.0 | 39.0 | 13.3 to 49.7 | 22% | 59% | +24.5 | -0.6 |

("Before" is the forecaster alone; it is scored on the readings it has a
clock for, the fitted clocks on every reading.)

**The same games by the table this one replaces,** which is that table's
arithmetic on the readings the games exported at the shapes it was published
to, and the forecaster at Settler:

| Played after the refit | Games | Winner's clock, table before | this table | 95% taken off | Soonest clock, table before | this table | 95% taken off | Winner and road named, table before | this table |
|---|---|---|---|---|---|---|---|---|---|
| The stock table | 200 | 10.92 | 11.06 | -0.19 to -0.09 | 13.20 | 13.18 | -0.02 to +0.07 | 46% | 46% |
| Other tables both were published at | 132 | 29.63 | 28.58 | +0.22 to +1.97 | 28.41 | 28.24 | -0.49 to +0.81 | 54% | 54% |
| Settler (the forecaster before) | 28 | 38.19 | 34.90 | -13.52 to +21.66 | 70.05 | 38.95 | +13.27 to +49.72 | 22% | 59% |

- **Settler's table reads as its held-out games said.** The soonest clock is
  31 turns closer than the forecaster's (13 to 50), it stops running 24 turns
  late, and the winner and its road are named in 59% of readings where they
  were in 22%. The winner's own clock is not told apart on 28 games as the
  two are scored; the forecaster had no clock for the seat that wins in 53%
  of readings, and on the 345 readings both have one for it is 38.2 turns
  out and the fitted clock 19.3.
- **The other tables are about a turn closer for the seat that wins** (0.22
  to 1.97), as the refit was tried for, and the soonest clock is where it
  was.
- **The stock table pays a tenth of a turn** on the winner's clock (0.09 to
  0.19 further out) and nothing on the soonest clock. More games of other
  tables in one fit pull it that far; the study of weights above is the same
  trade at larger sizes, and it is why they count once.
- **The stock table's age shows again:** 11.1 and 13.2 here where its
  held-out games gave 10.5 and 11.1, on an engine a few hours on.

The build's shown clocks were compared with the fit's arithmetic on the
readings of all 360 games: 259,371 fitted clocks at 39 shapes within 0.005 of
a turn, none shown that the record does not give.

## What was decided

**Shipped.** The refitted table, published at every size from two majors to
twelve, every speed and every difficulty, Settler included. Nothing else
changes: the mirror's fit, the roads, the rule, the planner.

**Not shipped: counting the other tables' games, or the later engine's, for
more.** Both were measured and both cost the stock table and gave nothing
back.

**Open.**

- The stock table ages with the roster: half a turn to a turn on the
  winner's clock and two on the soonest clock, which runs three turns
  earlier than on the held-out games, within a day. A hundred new games do
  not mend it. A corpus of the day's engine would: some 2,600 stock games,
  about three hours of three cores here at four seconds a game, and as much
  again for the other tables. Nothing plays it by itself. The continuous
  self-play batch already plays the day's roster by the thousand and exports
  no readings; having it export them is the way to a table that does not
  age, and is not done here.
- Mirrored Culture and Religious winners, mirrored duels and Domination are
  where the study before left them.

## The games added

Every batch is four games of `clock_export --field site`, at seed
20261223800000 + 100 × batch for the slow speeds and Settler
(`tools/victory_clock_fit/play_tables.py shape` plays any one of them).

| Batch | Majors | Speed | Difficulty | Batch | Majors | Speed | Difficulty |
|---|---|---|---|---|---|---|---|
| 0 | 2 | Epic | Immortal | 25 | 9 | Standard | Deity |
| 1 | 2 | Marathon | Prince | 26 | 10 | Epic | Chieftain |
| 2 | 2 | Marathon | Emperor | 27 | 10 | Marathon | Deity |
| 3 | 3 | Epic | Chieftain | 28 | 10 | Marathon | Warlord |
| 4 | 3 | Marathon | Deity | 29 | 10 | Standard | King |
| 5 | 3 | Marathon | Warlord | 30 | 11 | Epic | Prince |
| 6 | 4 | Epic | Prince | 31 | 11 | Marathon | King |
| 7 | 4 | Marathon | King | 32 | 11 | Marathon | Immortal |
| 8 | 4 | Marathon | Immortal | 33 | 11 | Standard | Emperor |
| 9 | 5 | Epic | Deity | 34 | 12 | Epic | Deity |
| 10 | 5 | Marathon | Emperor | 35 | 12 | Marathon | Emperor |
| 11 | 5 | Marathon | Chieftain | 36 | 12 | Marathon | Chieftain |
| 12 | 6 | Epic | King | 37 | 12 | Standard | Warlord |
| 13 | 6 | Marathon | Warlord | 38 | 2 | Online | Settler |
| 14 | 6 | Marathon | Prince | 39 | 3 | Quick | Settler |
| 15 | 7 | Epic | Emperor | 40 | 4 | Online | Settler |
| 16 | 7 | Marathon | Immortal | 41 | 5 | Online | Settler |
| 17 | 7 | Marathon | Deity | 42 | 6 | Quick | Settler |
| 18 | 7 | Standard | Chieftain | 43 | 7 | Online | Settler |
| 19 | 8 | Epic | Warlord | 44 | 8 | Online | Settler |
| 20 | 8 | Marathon | Chieftain | 45 | 9 | Quick | Settler |
| 21 | 8 | Marathon | King | 46 | 10 | Online | Settler |
| 22 | 9 | Epic | Immortal | 47 | 11 | Online | Settler |
| 23 | 9 | Marathon | Prince | 48 | 12 | Quick | Settler |
| 24 | 9 | Marathon | Emperor | | | | |

The games the table before was checked on: 200 at the stock table, seeds
20261223900000 to 20261223900199, and four at each of these, at seed
20261223950000 + 100 × batch, a reading every 5, 7, 10, 15 or 30 turns by
speed:

| Batch | Majors | Speed | Difficulty | Map |
|---|---|---|---|---|
| 0 | 11 | Epic | Deity | pangaea |
| 1 | 11 | Epic | Immortal | continents |
| 2 | 12 | Epic | Emperor | islands |
| 3 | 3 | Standard | Prince | continents |
| 4 | 10 | Online | Emperor | pangaea |
| 5 | 9 | Standard | Emperor | continents |
| 6 | 7 | Online | Chieftain | continents |
| 7 | 6 | Standard | Chieftain | pangaea |
| 8 | 3 | Online | King | small continents |
| 9 | 9 | Epic | Chieftain | small continents |
| 10 | 9 | Marathon | Warlord | continents |
| 11 | 6 | Quick | Prince | continents |
| 12 | 3 | Online | King | islands |
| 13 | 4 | Epic | Chieftain | continents |
| 14 | 8 | Quick | Chieftain | continents |
| 15 | 9 | Standard | Immortal | continents |
| 16 | 11 | Standard | Prince | islands |
| 17 | 9 | Quick | Warlord | continents |
| 18 | 8 | Marathon | Prince | continents |
| 19 | 8 | Epic | Emperor | lakes |
| 20 | 10 | Standard | Warlord | continents |
| 21 | 8 | Online | Deity | islands |
| 22 | 12 | Marathon | Immortal | pangaea |
| 23 | 3 | Standard | Emperor | islands |
| 24 | 2 | Quick | King | fjords |
