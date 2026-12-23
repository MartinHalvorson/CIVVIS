# Victory clocks for the games played today: live Prince games, a player's own setups, and what did not help

_2026-12-23 · follows `docs/eval/2026-12-23-victory-clock-refit-later-games.md`_

## What was asked

The operator asked for the turns-from-victory estimates to be made as accurate
as they can be. Three studies fitted the clocks to the engine's own games at
every table and to mirrored games of Civilization VI at one. They left these on
the forecaster, or unmeasured:

1. Mirrored games away from six majors at Deity. The games of Civilization VI
   played on this machine today are mostly at Prince, against the rivals of the
   `civvis-ai-fix` mod, and they showed the forecaster's clocks.
2. The Culture and Religious roads in mirrored games, and mirrored duels.
3. A game set up by the player's own hand: another size of map, a later era,
   a turn limit of its own.
4. Domination and Score.
5. The stock table's age: games played on a later engine read further out.
6. Whether the deployed site, and a live mirrored game, show the fitted clocks
   at all.

This is all six, each measured. Two change what the engine shows; the rest
are recorded so that they are not tried again blind.

## How it was measured

**The two measures** are the ones of the studies before: the mean miss of the
winner's own clock on the road it won by, and the mean miss of the soonest
clock on the table against the game's real end, both in turns, over readings
taken every five turns (more at slower speeds). "Named" is the share of
readings where the soonest clock is the real winner's on the real road. An
interval is 95% over games, resampled.

**Mirrored games.** 242 finished games of Civilization VI replayed
through the engine's mirror, 21 of them left out for a turn
limit of their own: the 157 of the studies before, and 85 kept from
today's run folders before those are cleared (`host_runs.py keep`), a resumed
game joined from its parts. 16 are at Prince with the mod's
rivals, the rest of the new ones at Deity with Firaxis's or the mod's.

**Setups of the player's own.** `clock_export` gained `--map-size`,
`--start-era` and `--turn-limit`. 612 games were played with one of
them set, at the stock table and at tables of four and eight majors from
Warlord to Deity, and scored by the shipped clocks, which never saw one. The
fit is not made on them.

**Conquest.** 108 games with conquest the only road, or conquest and Score:
at two, three, four, six and eight majors, Prince to Deity.

**The table's age.** The 360 games played after the last refit, on main at
`b5e98ceb66`, read by the shipped clocks with each regime's level moved to
where the 496 games of a day earlier put it; fits of equal size on games of
three days' engines; and 356 games played today by a build of main at
`d351e7f1e9`, each read by a fit that had not seen its part of them.

## What it measured

### Mirrored games at Prince: the table of the engine's own games

The same boards four ways. The mirror's own fit is scored five parts apart;
the played table is the one that ships and never saw a mirrored game.

| 16 mirrored games at six majors, Online, Prince | Winner's own clock | Winner has no clock | Soonest clock | Named |
|---|---|---|---|---|
| The forecaster | 23.7 | 59% | 26.5 | 23% |
| The mirror's own fit | 52.9 | 0% | 23.9 | 7% |
| The table of the engine's own games | 17.9 | 0% | 15.6 | 65% |
| What that table takes off the forecaster, 95% | 0.1 to 11.6 | | 5.1 to 16.5 | |

On the 202 readings where the forecaster and the table both have a
clock for the winner, the forecaster is 23.7 turns out and the table
9.8.

The forecaster has no clock at all for a Religious winner in 85% of its
readings there, and nine of the sixteen games were won by Religion. The
mirror's own fit is made almost wholly of Deity games and reads a Prince game
further out than the forecaster does for the seat that wins. The played table
reads it as it reads the engine's own Prince games: rivals with no bonus of
the difficulty finish a road much as the roster's agents do.

That is the opposite of what the same table does at Deity, where it is
32.5 turns out on the soonest clock against the forecaster's
16.7: it expects a rival to finish as a roster agent would, and a Deity
rival with its bonuses does not.

**The rule it ships by.** A mirrored table the mirror's own fit is not
published at borrows the played table when the played table is published
there, at least 15 mirrored games were recorded there, and the whole 95%
interval of what the borrowed clocks take off the forecaster's is above zero
for both measures. Nothing is fitted to the games the borrowed table is judged
on, which is why fewer of them are asked for than the forty a fit of their own
needs; the interval does the judging. Prince at six majors passes. Duels at
Deity were asked too (40 games) and do not: the played table has no
clock for conquest, so nothing changes.

### Mirrored games at Deity: the fit again, on more games

| Mirrored games at six majors, Online, Deity, each scored by clocks fitted without its part | Before | After |
|---|---|---|
| Games | 147 | |
| Winner's own clock, mean miss | 20.5 | 8.3 |
| 95% taken off | 9.5 to 15.6 | |
| Soonest clock on the table, mean miss | 16.7 | 11.5 |
| 95% taken off | 4.0 to 6.4 | |
| Winner and road named | 27% | 35% |

The table before was fitted on 78 such games and read them 7.2 and 10.9 turns
out. These are nearly twice as many, some sixty of the new ones played by
Firaxis's own agents in every seat, and the figures are of the same order.

Still on the forecaster at Deity, with the counts that keep them there:

- **Culture: 6 games** won by it where the winner was a seat the
  mirror could read (twenty are asked for). The forecaster has no clock for a
  mirrored Culture winner in any reading.
- **Religion: 15 games**, nine of them the Prince games above.

Six ways round the shortage were tried, each scored on games it had not seen:

| Tried at six majors, Deity (143 to 147 games) | Winner's own clock | Soonest clock |
|---|---|---|
| The mirror's own fit, as it ships | 8.3 | 11.5 |
| Religion fitted on its 15 games | 24.7 | 11.5 |
| Every regime a line on the played table's clock and the difficulty | 19.8 | 11.4 |
| The readings and the played table's clock together | 24.1 | 11.5 |
| The played table's Culture clock in the forecaster's place | 9.8 | 22.2 |
| The played table's Religious clock in the forecaster's place | 10.8 | 25.0 |
| The played table's Religious clock for the mirror's own seat alone | 9.1 | 14.1 |

A Religion clock fitted on fifteen games misses a Religious winner by 129 to
204 turns. The played table's Culture and Religious clocks run far too early
on a Deity board (the soonest clock on the table 19 and 14 turns early at the
median). None ships. Both roads wait for games: `host_runs.py` keeps and
replays them as they finish, and `fit.py --played-record` makes the mirror's
fit again in five minutes without touching the other.

Also tried and left: a few hidden units in place of the straight lines (the
winner's clock 8.6 with two, 9.0 with four, against 8.3), other censored
weights (8.0 to 11.0, the soonest clock no better at any), and leaving the
Prince games out of the mirror's own fit (8.2 against 8.3: no difference, so
every mirrored game still teaches).

### Mirrored duels

Forty-six, every one ended by conquest (27) or by Score on the turn limit
(19). A Domination clock fitted on them, five parts apart:

| 46 mirrored duels | Winner's own clock | Soonest clock |
|---|---|---|
| The forecaster | 4.8 | 41.0 |
| A line, fitted on the duels | 11.0 | 43.5 |
| The same, a loser's row counting 0.2 | 14.2 | 39.4 |
| The same, a loser's row counting 1 | 36.5 | 36.9 |
| Four hidden units | 15.0 | 43.4 |
| A line, fitted on every mirrored game | 11.0 | 43.7 |

Every one reads the winner's clock further out, by 3 to 46 turns at 95%, and
none moves the soonest clock beyond chance. The forty turns are the duels that
end by conquest at turn 164 on average while the table's soonest clock is the
Score clock on turn 250: when a duel falls is not in the readings. Duels keep
the forecaster.

### A setup of the player's own

Games the engine played with one thing set by hand, by the shipped clocks:

| Setup | Tables | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after | Readings both speak on | before | after | Closer |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| longer turn limit 400 | 6 seats, prince; 8 seats, king | 72 | 27.1 | 12.3 | 9.6 to 20.9 | 17.7 | 10.8 | 4.6 to 9.3 | 20% | 37% | 1117 | 27.1 | 7.5 | yes |
| map size larger 1 | 4 seats, king; 6 seats, prince | 84 | 20.4 | 8.2 | 9.4 to 16.0 | 14.3 | 12.0 | 0.0 to 4.6 | 33% | 33% | 2003 | 20.4 | 6.4 | yes |
| map size larger 2 | 4 seats, emperor; 6 seats, prince | 84 | 18.2 | 6.5 | 9.3 to 14.7 | 11.1 | 9.9 | -0.3 to 2.5 | 39% | 22% | 2464 | 18.2 | 6.0 | yes |
| map size smaller 1 | 6 seats, prince; 8 seats, deity | 72 | 27.3 | 17.2 | 6.2 to 14.8 | 24.4 | 14.6 | 7.1 to 12.4 | 15% | 47% | 741 | 27.3 | 9.5 | yes |
| shorter turn limit 150 | 6 seats, prince | 60 | 1.9 | 7.5 | -10.0 to 0.0 | 1.2 | 1.2 | -0.1 to 0.1 | 13% | 16% | 247 | 1.9 | 1.1 | no |
| start era 1 | 4 seats, immortal; 6 seats, prince | 84 | 22.0 | 11.9 | 7.5 to 12.9 | 20.6 | 12.7 | 6.5 to 9.3 | 22% | 39% | 1481 | 22.0 | 9.1 | yes |
| start era 2 | 6 seats, prince; 8 seats, warlord | 72 | 21.8 | 23.1 | -5.6 to 2.9 | 23.3 | 19.2 | 0.5 to 7.6 | 66% | 51% | 1693 | 21.8 | 20.0 | no |
| start era 3 | 4 seats, deity; 6 seats, prince | 84 | 22.5 | 19.2 | -0.6 to 7.2 | 23.0 | 15.0 | 4.8 to 11.2 | 58% | 49% | 1806 | 22.5 | 16.4 | yes |

- **Another size of map: carried one size smaller and two larger**, at the
  stock table and at tables of four and eight majors. The forecaster has no
  clock for the winner in a third to two-thirds of readings; the table has
  one in all of them. Six majors do not fit a map two sizes smaller.
- **A later era to begin in: carried to the Classical Era (1) and no
  further.** A game begun in the Medieval Era (2) is read 1.3 turns further
  out for the seat that wins (the interval is -5.6 to 2.9), so it keeps the
  forecaster. One begun in the Renaissance (3) is read closer on both
  measures, but an era is carried only by way of every era before it. From
  the Medieval Era on the game is another one: Diplomacy wins 52 and 47 of
  the 60 stock-table games, where it wins 18 of 60 from the Classical Era,
  and a table that reads one later era worse is not trusted on the next.
- **A turn limit past the speed's own: carried.** The game is the stock game
  until turn 250, and nearly all of them are over by then.
- **A turn limit short of the speed's own: not carried.** Fifty-seven of sixty
  games cut at turn 150 ended on that turn, by Score. The forecaster's Score
  clock is the limit itself, and a fitted clock for a road that would have
  finished after it is no closer to anything.

A kind is carried as far as every value on the way read closer on forty games
or more, by both measures; the engine's switches (`MAP_SIZES_SMALLER`,
`MAP_SIZES_LARGER`, `LATEST_START_ERA`, `LONGER_TURN_LIMIT`,
`SHORTER_TURN_LIMIT`) are generated from the record and a test holds them to
it. They apply to the engine's own games only: no mirrored game was recorded
with any of them.

**Several of them in one game.** The games above each had one thing of
its own, and the fit first shipped for one at a time. 320 more games were
then played at the stock table with two or three at once, each within what
is carried alone, and read the same way:

| Together | Values played | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after | Readings both speak on | before | after | Closer |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| map size larger with longer turn limit | map size larger 1 with longer turn limit 400 | 40 | 17.9 | 7.6 | 7.2 to 14.2 | 13.4 | 12.3 | -1.5 to 3.9 | 32% | 22% | 1090 | 17.9 | 6.1 | yes |
| map size larger with start era | map size larger 1 with start era 1; map size larger 2 with start era 1 | 80 | 17.7 | 9.0 | 6.8 to 10.9 | 17.0 | 11.0 | 5.1 to 6.9 | 26% | 27% | 2213 | 17.7 | 7.7 | yes |
| map size larger with start era with longer turn limit | map size larger 1 with start era 1 with longer turn limit 400 | 40 | 17.2 | 8.0 | 7.0 to 11.6 | 18.1 | 11.1 | 5.6 to 8.4 | 26% | 21% | 1142 | 17.2 | 6.7 | yes |
| map size smaller with longer turn limit | map size smaller 1 with longer turn limit 400 | 40 | 34.6 | 17.9 | 10.3 to 23.3 | 27.8 | 15.4 | 8.6 to 16.0 | 18% | 48% | 401 | 34.6 | 8.9 | yes |
| map size smaller with start era | map size smaller 1 with start era 1 | 40 | 26.2 | 13.8 | 8.6 to 17.7 | 18.4 | 12.1 | 5.3 to 7.5 | 12% | 38% | 495 | 26.2 | 7.6 | yes |
| map size smaller with start era with longer turn limit | map size smaller 1 with start era 1 with longer turn limit 400 | 40 | 23.9 | 15.5 | 4.1 to 14.0 | 19.8 | 14.0 | 4.1 to 7.5 | 17% | 36% | 569 | 23.9 | 10.0 | yes |
| start era with longer turn limit | start era 1 with longer turn limit 400 | 40 | 17.0 | 10.6 | 4.2 to 8.6 | 18.2 | 10.2 | 6.5 to 9.4 | 23% | 33% | 814 | 17.0 | 7.1 | yes |

Every pair of kinds one game can have (a map is not smaller and larger at
once) reads closer, and so do both sets of three. The fit speaks for as many
at once as every combination played read closer on forty games or more: three
(`OWN_SETTINGS_TOGETHER`, generated from the record like the others). Each
setting still has to be within what is carried alone: a Medieval start on a
larger map keeps the forecaster.

### The setup's other rules: the Mercy Rule, teams, more than one victory needed

`clock_export` gained `--mercy-rule`, `--required-victories` and `--teams`,
and 360 games were played under them at the stock table.

| Rule | Games | Winner's own clock: forecaster | fitted | 95% taken off | Soonest clock: forecaster | fitted | 95% taken off | Fit shown |
|---|---|---|---|---|---|---|---|---|
| The Mercy Rule at 0.9, read against its stock twin | 60 | 29.2 | 12.3 | 10.9 to 25.6 | 18.1 | 12.0 | 3.0 to 9.2 | yes |
| Three teams of two | 60 | 32.5 | 20.1 | 7.8 to 17.7 | 20.7 | 11.5 | 6.6 to 11.8 | yes |
| Two teams of three | 60 | 40.3 | 30.9 | 1.9 to 16.9 | 21.9 | 14.1 | 5.9 to 9.9 | yes |
| Two victory types needed | 60 | 17.4 | 27.1 | -11.6 to -7.8 | 39.7 | 53.3 | -14.7 to -12.6 | no |
| Three victory types needed | 60 | 1.0 | 1.0 | 0.0 to 0.0 | 51.6 | 63.9 | -13.2 to -11.4 | no |

- **The Mercy Rule: carried, with anything else that is.** The rule ends a
  game when one seat's odds pass its threshold and nothing reads it before
  then (a test holds that no agent's source names it), so a game under it is
  the same game without it, cut short. Sixty games were played both ways on
  the same seeds: all sixty have their twin's readings turn for turn, and 34
  were ended by the rule, 13 turns before the twin on average. The twin says
  when each road really finished, which the game under the rule cannot: on
  the readings up to the rule's turn the fit is 12.3 turns out for the seat
  that wins where the forecaster is 29.2.
- **Teams: carried, on a board set up as recorded.** Allies finish later and
  less predictably than seats on their own, and the fitted winner's clock is
  two to three times further out than in a free-for-all, but closer than the
  forecaster's on both measures in both layouts. A team wins together; the
  clock scored is the seat's whose road it was.
- **More than one victory type needed: not carried.** The game plays on past
  the first road finished, which no fitted game did (48 of 60 ended on a
  second road, 12 on the turn limit, turn 235 on average), and the fitted clocks
  read it ten turns further out for the winner and fourteen on the soonest
  clock. With three needed every game runs to its turn limit. These keep the
  forecaster; a fit for them would be a fit of its own, on games of that
  rule.
- **A seat dealt a difficulty of its own** keeps the forecaster and was not
  played: the readings carry one difficulty for the table, so there is no
  clock of the fit's to score for it.

### Domination and Score

| 108 games of the engine's own | Games | Ended by conquest | By Score on the turn limit | No winner by the limit |
|---|---|---|---|---|
| Conquest and Score on, two to eight majors | 54 | 0 | 54 | 0 |
| Conquest alone, four, six and eight majors | 36 | 0 | | 36 |
| Conquest alone, three majors | 6 | 1 | | 5 |
| Conquest alone, duels | 12 | 8 | | 4 |

The roster's agents do not conquer a table of four or more even when nothing
else wins: there is no game to fit a Domination clock on, and none that such
a clock would have read. The forecaster puts a conquest clock on 6% of
readings in these games and it is 154 to 172 turns out; it is rarely the
soonest on the table. With Score on, the game ends on its limit: the
winner's Score clock is one turn out wherever it has one (half its
readings) and the soonest clock on the table is 4.4 turns out. Domination
and Score keep the forecaster.

### The stock table's age

On the 360 games played after the last refit the stock table's winner's clock
is 11.1 turns out and its soonest clock 13.2, against 10.5 and 11.1 on its own
held-out games. Three ways to mend that from games already on disk:

**Moving each regime's level.** One number a regime, chosen on the 496 games
of a day earlier, scored on the 360:

| 200 stock games on the later engine | Winner's own clock | Soonest clock |
|---|---|---|
| The table as it ships | 11.06 | 13.18 |
| Every regime's level moved, from every later game | 11.27 | 12.71 |
| Every regime's level moved, from the later stock games | 11.64 | 12.43 |
| Half that move | 11.23 | 12.71 |
| Diplomacy's level alone | 11.20 | 13.08 |
| Every regime but Religion | 11.07 | 13.12 |

Every move that brings the soonest clock in pushes the winner's own clock out,
and on the other tables the winner's clock goes out by one to four turns. The
age is not a level.

**Does the engine's day matter at equal size?** Fits on 200 stock games each,
scored on the 200 stock games of the latest engine:

| Fitted on | Winner's own clock | Soonest clock |
|---|---|---|
| 200 games of a day earlier (three draws) | 11.0 to 11.4 | 13.3 to 14.1 |
| 200 games of six hours earlier | 12.1 | 13.0 |
| 600 games of a day earlier | 10.7 | 13.1 |
| Those 600 and the 200 | 10.8 | 12.9 |

The later games read the latest ones no closer for the seat that wins. What
buys accuracy is the number of games, not their date.

**The day's games.** 356 games played today by a build of main at
`d351e7f1e9` (300 at the stock table), with the 360 of `b5e98ceb66`: 716
games the shipped table never saw. Each is read by the shipped table, by a
table fitted again on the shipped table's own 3,922 games, and by a table
fitted on those and the later games of the other four parts (the last two
with the same lighter settings, so they differ only in their games):

| Read by | 500 later stock games: winner's own clock | Soonest clock | The 300 of today: winner's own clock | Soonest clock | 216 later games at other tables: winner's own clock | Soonest clock |
|---|---|---|---|---|---|---|
| The shipped table | 11.58 | 12.49 | 11.94 | 12.02 | 26.39 | 26.66 |
| Its corpus fitted again | 11.70 | 12.50 | 12.13 | 12.03 | 26.37 | 26.67 |
| That corpus and the later games, parts apart | 11.70 | 12.44 | 12.04 | 11.96 | 26.02 | 26.64 |
| What the later games take off, 95% | -0.05 to 0.06 | 0.03 to 0.09 | 0.01 to 0.16 | 0.02 to 0.12 | -0.13 to 0.82 | -0.29 to 0.36 |

Seven hundred games of the later engines, 573 of them in each fit, move the
day's readings by less than a tenth of a turn, and against the table that
ships the winner's clock is not closer at all (0.00 to 0.19 further out on
today's games). The study before wrote that "a corpus of the day's engine
would" mend the table's age. It does not.

What changes from one day's roster to the next is which road wins from the
same board: of 200 stock games on `b5e98ceb66` Religion won 87 and Science
36; of 300 on `d351e7f1e9` Culture won 108, Religion 78 and Science 75. The
readings do not carry which genes the day's roster plays, so no fit on them
follows it. The stock table is a turn further out on a later roster's games
than on its own (11.6 and 12.5 against 10.5 and 11.1), and stays there
whether it is refitted or not.

## What was decided

- **Mirrored Prince games at six majors read by the played table**
  (`MIRROR_BORROWED_TABLES`), by a rule the record carries and tests work
  again. Today's live games at Prince show fitted clocks where they showed
  the forecaster's.
- **The mirror's own fit made again** on 147 Deity games.
- **The fit published for a map one size smaller or up to two larger, a
  start in the Classical Era, and a turn limit past the speed's own**, in the
  engine's own games, alone or together.
- **The fit published under the Mercy Rule and for a game of teams.**
- **Kept on the forecaster, measured:** mirrored Culture and Religion at
  Deity, mirrored duels, Immortal and Emperor mirrors (12 games), a shorter
  turn limit, a start from the Medieval Era on, more than one victory type
  needed, Domination, Score.
- **The played table is not refitted.** Its level cannot be moved, the day of its games does not matter at equal size, and the day's own games added to it change the day's readings by less than a tenth of a turn. A scheduled refit, or readings exported from the continuous self-play batch, would buy nothing the table does not have; both are dropped as ways to mend its age.
- **A build replaying today's live games shows what the record says:**
  28 games of Civilization VI played today, replayed through the mirror by a build of main at `d351e7f1e9` with this change, show 9,901 fitted clocks at Prince (the played record's arithmetic on the build's own readings to 0.005 of a turn) and 1,700 at Deity (the mirror's own), none wrong. Sixteen games that build played with a setup of the player's own show the fitted clock where the record carries the setup (a Classical start, a 400-turn limit, a map one size smaller, one and two larger) and the forecaster's where it does not (a Medieval start, a 150-turn limit, a map three sizes larger). Those runs had one setting each; several at once are held to the record by the engine's test.
- **What the deployed site shows** is read off its engine by
  `tools/victory_clock_fit/deployed.py`: at 12:50Z on the day both `/` (commit `ec8ebf05c0`) and `/test/` (`ff1509fa67`) carry the refitted table of the study before, all eleven of its model constants in the served engine. Earlier the same day `/` still carried the first study's table: the site is promoted every six hours.

Open, and why:

- The borrowed rule's fifteen games is a judgement: sixteen were on record.
  The interval of the winner's clock clears zero by a tenth of a turn. More
  Prince games are recorded every hour the lane runs; a refit will hold the
  table to the same rule and drop it if it stops passing.
- Mirrored Culture and Religion at Deity need about twenty recorded wins each.
- A game needing more than one victory type would need a fit of its own, on
  games of that rule; a start from the Medieval Era on would need the era
  among the fit's readings. Neither is made here.

## The games

- Mirrored: `~/civvis-score-tools/clock-fit-runs` on the machine that recorded
  them (`mbp-m5-max-128`), replayed by `odds_export --replay` of main at
  `4cb02872bd`.
- Setups: seeds 20261227000000 to 20261227007059 (sixty games a setup at the
  stock table), 20261227100000 to 20261227106023 (other tables) and
  20261228100000 to 20261228107039 (several at once).
- The setup's other rules: seeds 20261229000000 to 20261229005059, the Mercy
  Rule's games and their stock twins both on 20261229003000 to 20261229003059.
- Conquest: seeds 20261226000000 to 20261226011019.
- The day's games: seeds 20261225900000 to 20261225900299 (stock) and 20261225950000 to 20261225951303 (fourteen other tables).
