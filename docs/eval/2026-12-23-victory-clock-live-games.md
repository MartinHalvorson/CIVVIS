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

A seventh followed from the third. The setups the fit of the engine's own
games could not be carried to (a start from the Medieval Era on, more than one
victory type needed) and the one it reads poorly (teams) are games of another
kind, and a table that has never read the setup cannot tell them from the
stock game. `A fit that reads the setup`, below, makes a third fit with the
setup among its readings, on games of those setups, and it is what a game set
up by the player's own hand is now read by.

## How it was measured

**The two measures** are the ones of the studies before: the mean miss of the
winner's own clock on the road it won by, and the mean miss of the soonest
clock on the table against the game's real end, both in turns, over readings
taken every five turns (more at slower speeds). "Named" is the share of
readings where the soonest clock is the real winner's on the real road. An
interval is 95% over games, resampled.

**Mirrored games.** 180 finished games of Civilization VI replayed
through the engine's mirror, 21 of them left out for a turn
limit of their own: games of the studies before and games kept from
today's run folders before those are cleared (`host_runs.py keep`), a resumed
game joined from its parts. 16 are at Prince with the mod's
rivals, the rest of the new ones at Deity with Firaxis's or the mod's.

147 more finished games were kept and are no games of the corpus: the
game played them on autoplay, every seat its own AI, and they are recorded
without their boards, so the mirror replays them to no reading and the
standings show nothing for them. The studies before, and this one as first
written, counted the 91 of them kept by then as games: "176 games at Deity"
was 85 with a board to read, "147" was 84. A game without a reading adds
nothing to a fit, a mean or an interval, and none of those changed when they
were left out (`corpus.py` now passes them over and the record counts them
apart); only the counts were padded, and the counts below are of games with
a board. The 56 games kept since the first version are all of that kind, so
the day brought no new mirrored reading after it, and none at Prince.

**Setups of the player's own.** `clock_export` gained `--map-size`,
`--start-era` and `--turn-limit`. 612 games were played with one of
them set, at the stock table and at tables of four and eight majors from
Warlord to Deity, and scored by the shipped clocks, which never saw one. The
fit is not made on them.

**The fit that reads the setup.** `clock_export` writes the turn each seat
finished each of its roads where a winner needs more than one (`banked_on`).
915 more games were played by builds of this branch (main at
`515e218ab8`): two to five victory types needed (120, 60, 40 and 40
games), a start in each era from the Industrial to the Future (40 each), 200
with two or three things of the player's own at once and 95 with four or five,
and 160 with one thing at other tables. Last, 360 with two to five things at
once at 43 other tables, ninety a count: the fit as it had shipped was asked to
read them unseen, and was then made again with them. With the games above and
the ones of the setup's other rules that is 2447 games played with the setup
options, 2327 of them with a setup of their own. The fit that reads the setup
is made on all of them and on the 3922 games of the fit of the engine's own
games, and every game is read by a fit made without its fifth of the games.

After that fit was made, 405 more games were played by a build of it (main
at `20dad6e394`) with values of the turn limit and of teams that none of its
games has, and read by it as it ships (`fit.py --values-unseen`). Nothing is
fitted to them.

**Conquest.** 108 games with conquest the only road, or conquest and Score:
at two, three, four, six and eight majors, Prince to Deity. Then 798 more,
753 of them duels at every difficulty and speed and 45 at three majors
(`fit.py --conquest`); and 2,070 after those, 120 at three majors and 1,950
duels with a setup of the player's own; and 3,480 for the study of the
fits by size: 450 at three majors, 570 duels far from the dealt setup, and
2460 at three majors at other difficulties and speeds and with a setup of the player's own. The games
with a setup are fitted on, each read by a fit made without its fifth.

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
| Games | 85 | |
| Winner's own clock, mean miss | 20.4 | 8.2 |
| 95% taken off | 9.4 to 15.4 | |
| Soonest clock on the table, mean miss | 16.7 | 11.6 |
| 95% taken off | 3.9 to 6.3 | |
| Winner and road named | 27% | 35% |

The table before read such games 7.2 and 10.9 turns out; made again on 84 it
read them 8.3 and 11.5. These are 85: one more game with a board was kept
later the same day, and the figures are of the same order.

Still on the forecaster at Deity, with the counts that keep them there:

- **Culture: 6 games** won by it where the winner was a seat the
  mirror could read (twenty are asked for). The forecaster has no clock for a
  mirrored Culture winner in any reading.
- **Religion: 15 games**, nine of them the Prince games above.

Six ways round the shortage were tried, each scored on games it had not seen
(a seventh, one fit of both kinds of game, is under the table):

| Tried at six majors, Deity (80 to 84 games) | Winner's own clock | Soonest clock |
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

**One fit of both kinds of game.** Tried last, on all 159 mirrored games: a
fit made on the 3,922 games of the engine's own and the mirrored ones
together, with a reading that says which a board is, so that the mirrored
Culture, Religious and conquest roads could lean on thousands of games. Each
mirrored game is read by a fit made without its fifth of the games (a lighter
fit than ships: two seeds, sixty epochs). Winner's own clock / soonest clock:

| Mirrored games | Games | The forecaster | The mirror's own fit | The fit of the engine's own games | The joint fit, Science and Diplomacy only | The joint fit, every road |
|---|---|---|---|---|---|---|
| Six majors, Deity | 85 | 20.4 / 16.7 | 8.2 / 11.6 | 18.6 / 32.4 | 8.7 / 11.3 | 15.8 / 13.9 |
| Six majors, Prince | 16 | 23.7 / 26.5 | 53.2 / 24.4 | 17.9 / 15.6 | 13.0 / 19.5 | 23.6 / 16.3 |
| Six majors, Emperor and Immortal | 12 | 12.6 / 16.0 | 11.3 / 13.7 | 32.7 / 28.9 | 12.0 / 13.5 | 45.1 / 15.2 |
| Duels | 46 | 4.8 / 41.0 | 4.8 / 41.0 | 4.8 / 41.0 | 4.8 / 41.0 | 12.9 / 47.1 |

At Deity the joint fit reads the seat that wins 1.8 to 15.5 turns further out
than the mirror's own fit and the soonest clock 0.9 to 3.8 further (95%): its
Culture clock misses a Culture winner by 63 turns on the three games won so.
Kept to the roads the mirror's own fit has, it is that fit to half a turn.
In duels it is further out than the forecaster on both measures: a conquest
is read 31 turns closer on the soonest clock and a game that runs to its
limit 37 further. At Prince it is further out than the borrowed table on both
measures; kept to Science and Diplomacy it is closer for the seat that wins
and further for the soonest clock, on sixteen games. None of it ships. The
mirrored Culture and Religious roads and the duels wait for games.

Also tried and left: a few hidden units in place of the straight lines (the
winner's clock 8.6 with two, 9.0 with four, against 8.3), other censored
weights (8.0 to 11.0, the soonest clock no better at any), and leaving the
Prince games out of the mirror's own fit (8.2 against 8.3: no difference, so
every mirrored game still teaches).

### Live games recorded after the fits were made

Seven games of Civilization VI at six majors finished after the fits here
were made (00:22Z to 01:40Z on the day after, four at Prince and three at
Deity). They were replayed through the mirror and read by the clocks as the
engine publishes them. No fit has seen them in any way: not fitted on them,
and no rule judged on them.

| Table | Read by | Games | Won by | Winner's own clock: forecaster | fit | Soonest clock: forecaster | fit | No clock for the seat that wins: forecaster | fit |
|---|---|---|---|---|---|---|---|---|---|
| Six majors, Deity | the mirror's own fit | 3 | Diplomacy 2, Science 1 | 18.3 | 13.9 | 18.9 | 13.7 | 30% | 8% |
| Six majors, Prince | the fit of the engine's own games | 4 | Religion 3, Diplomacy 1 | 33.0 | 23.5 | 44.6 | 20.1 | 70% | 0% |

Game by game the fitted clock is closer on both measures in five of the
seven. It is further out on both in one, a Religious game at Prince that ran
to turn 160 (12.6 to 29.9 for the seat that wins), and further on the soonest
clock in one, a Diplomatic game at Deity (23.4 to 27.9, the winner's clock
level at 28). Seven games bound nothing: every interval spans zero
(-0.3 to +9.1 and -4.5 to +11.5 taken off at Deity, -13.3 to +21.8 and -1.4 to
+50.4 at Prince). They are the first games either table is held to that
it had no part in, and they point the way its held-out games did. At Prince
the forecaster has no clock for the seat that wins in seven readings of ten,
and the fitted table has one in all of them.

With the four, the rule that lends the fit of the engine's own games to
Prince was worked again on all twenty games on record: +0.2 to +11.7 turns
taken off the winner's clock (+0.1 to +11.6 on the sixteen) and +6.4 to +20.6
off the soonest clock (+5.1 to +16.5). It passes as before, by as thin a
margin on the seat that wins. Nothing was fitted again on the seven.

Two more finished within the hour, nine in all: five at Prince and four at
Deity. Unseen, the four at Deity read 16.9 to 14.1 for the seat that wins and
16.5 to 11.7 for the soonest clock, the five at Prince 30.1 to 24.0 and 40.1
to 21.2. The fifth Prince game is the second where the lent table was the
further out for the seat that wins, and with it the rule's interval on the
winner's clock no longer clears zero on the twenty-one games on record
(-0.5 to +11.2; the soonest clock +6.2 to +19.6). The next section is what was done about it.

### The lent table read through lines of its own

**What the twenty-one games show.** The rule compares the two winner's
clocks each on the readings it speaks on, and at Prince the forecaster has
no clock for the seat that wins in 62% of them. On the 241 readings where
both speak the lent table is far the closer: 24.8 to 10.7 (+9.4 to +18.9
taken off). On the 388 where only it speaks it misses by 24.5 turns, and a
clock that knew nothing but the mean end of the table's other games would
miss by 17.3. So through the first two thirds of a Prince game the lent
table showed a clock where there was none, and that clock was worse than a
guess. Thirteen of the games were won by Religion, seven by Diplomacy, one by
Science; the lent clock of the seat that went on to win, against the turns
it really had left:

| Turns | Religion: turns really left | the lent clock | reads | Diplomacy: turns really left | the lent clock | reads |
|---|---|---|---|---|---|---|
| 0 to 40 | 123.2 | 151.0 | 27.8 late | 148.4 | 166.0 | 17.6 late |
| 40 to 80 | 85.7 | 66.3 | 19.4 early | 110.9 | 124.5 | 13.6 late |
| 80 to 120 | 46.6 | 27.9 | 18.7 early | 70.9 | 80.8 | 9.9 late |
| 120 on | 19.9 | 12.2 | 7.7 early | 27.2 | 31.6 | 4.4 late |

The engine's own agents finish a religion sooner from the same board than a
seat does against the game's rivals at Prince, and win a vote later. The fit
of the engine's own games cannot know that: it never saw a rival of the
game's.

**The line.** A lent table's clock on a road is read through a line that
the table's own mirrored games put on it, at the fitted speed:
log(turns + 3) = bias + slope x log(lent clock + 3). It is made as every
clock is (`lines_of` in `fit.py`, by `fitting.fit_linear`): the seat that
won by the road is observed, every other seat's reading says only that the
road would have taken longer than the game ran, at the road's own weight. A
road has a line once five of the table's games were won on it
(`FEWEST_WON_FOR_A_LINE`). At Prince: Religion 1.069 and 0.799, so that a
lent clock of 66 turns reads 83, of 28 reads 42 and of 12 reads 22;
Diplomacy -0.260 and 1.033, so that 125 reads 113 and 32 reads 27.
Science, won once, has none.

**Judged on games the lines were not made on.** Each of the twenty-one games
is read through lines made on the other twenty:

| Mirrored Prince, six majors, 21 games | Winner's own clock | Soonest clock | 95% taken off the forecaster: winner's | soonest |
|---|---|---|---|---|
| The forecaster | 24.8 | 29.4 | | |
| The table as lent | 19.2 | 16.8 | -0.5 to +11.2 | +6.2 to +19.6 |
| Through its lines | 17.5 | 14.1 | +0.8 to +14.1 | +8.9 to +21.8 |

And forward: lines made on the sixteen games on record when the table was
first lent, read on the five recorded after, are 24.0 to 20.4 for the seat
that wins and 21.2 to 16.9 for the soonest clock (the forecaster 30.1 and
40.1). Against the table as lent the lines take -1.5 to +4.7 turns off the
winner's clock and -0.1 to +5.4 off the soonest: closer on both means, and
not beyond chance on twenty-one games.

The lines mend the middle of a game and not its start. For the seat that
goes on to win by Religion the miss falls from 22.9 to 17.3 between turns 40
and 80 and from 21.8 to 15.5 between 80 and 120; in the first forty turns it
is 34.7 as lent and 40.6 through the line, the clock some thirty turns late
either way. A line has two numbers and cannot bend both ends of a game. On
the 388 readings where only the lent table speaks its miss goes from 24.5 to
21.5, and the know-nothing clock's 17.3 still stands below it: before turn
forty a Prince game's Religion clock is not yet worth more than the table's
usual length.

**The rule** (`borrowed` in `fit.py`). A table is lent through its lines
where, each game read through lines made without it, the whole interval of
what is taken off the forecaster is above zero on both clocks and neither
mean is further out than the table's as lent. It is lent as it is where that
passes the rule as it was. Otherwise it keeps the forecaster. By the rule as
it was, the twenty-first game would have sent Prince back to the forecaster,
whose soonest clock is 12.6 turns further out than the table's as lent.
`MIRROR_BORROWED_LINES` carries the lines to the engine (`through_line` in
`learned_clock.rs`).

Tried and left: the slope held at one, so that the line only shifts the
clock (the winner's clock 23.6, further out than as lent); the turn beside
the clock (17.6 and 14.7, no better than the line); a line on Religion alone
(18.0 and 14.3). The mirror's own fit, five parts apart, has no clock for
Religion: at Prince it has none for the seat that wins in 48% of the
readings, and its soonest clock is 17.4 out.

**The mirror's own fit** was made again with the four Deity games of the
night: 89 games, each read by a fit made without its fifth of them, 20.2
to 8.7 for the seat that wins (+8.8 to +14.6 taken off) and 16.7 to 11.7 for the
soonest clock (+3.9 to +6.2). On 85 it was 20.4 to 8.2 and 16.7 to 11.6.

**A build against its record.** A build of this change (main at
`19163b662a`) replayed twenty-nine recorded games through the mirror: all
twenty-one at Prince and eight at Deity, the nine of the night among them.
All 14,990 fitted clocks it shows are the record's arithmetic on the build's
own readings to 0.005 of a turn: 12,641 at Prince, 6,938 of them through a
line, and 2,349 at Deity. The 68 clocks on roads no fit reads are the
forecaster's. None is wrong.

What would mend Prince for good is a table of its own in the mirror's fit,
with a clock for Religion. That asks forty games and enough of them won on
each road; twenty-one are on record, and the lane was recording about two an
hour.

### A live rival met and not found: its Science road from what the game reports

The largest hole left in a live game at Deity was a road with no clock at
all. A mirror is told a met rival's science a turn, the technologies it
knows and the launches it has finished. The Science readings start from a
launch city, and a rival none of whose cities the mirror has found (or none
that could hold a Spaceport) has none, so neither the forecaster nor the fit
gave it a Science clock, whatever it was reported to have.

| The 90 mirrored games at six majors, Online, Deity | Readings |
|---|---|
| Of a seat that went on to win by Science | 2,108 |
| With no Science clock, from the forecaster or the fit | 1,125 (53%) |
| ... a rival not met: nothing is known of it | 875 |
| ... a rival met and not found | 250, in 42 of the games |
| ... of those from turn 100 on | 163 |
| ... of those with a launch finished already | 86 |

A new regime, `science_unseen`, reads the road from the reported figures
alone: the science a turn, the share of the tree known, the power science
has risen by, the launches finished, the research the remaining launches
still ask (flat, and with science still rising), the same for the whole
tree, the cities the rival is said to hold, its share of the score, and the
table. What will build the launches is not on the board; the fit says what
seats with these figures went on to take. The same figures are read of every
seat, so the regime is fitted on every mirrored seat with science to read
(14,922 readings, 1,183 of them of a seat that won by Science) and gives a
clock only where no launch city is on the board. A straight line, as the
mirror's other regimes are.

It fills a road in, so there is no clock of the forecaster's on those
readings to hold it against. It is kept by a rule of its own (`filling` in
`fit.py`, worked again by a test): at the tables the mirror's fit is
published at, on clocks made without each game's fifth, the table's soonest
clock must be the closer for it by the whole 95% interval, and the clocks it
gives the seats that went on to win must be no further out than the
forecaster's Science clocks are where it has one.

| 90 games, each read by clocks made without its part | Without the regime | With it |
|---|---|---|
| Readings of the seat that wins with no clock on its road | 44% | 36% |
| Science winner's readings with no clock | 53% | 42% |
| The 250 readings it gives a Science winner a clock: mean miss | no clock | 7.9 (median 0.2 early) |
| The forecaster's Science clock for the seat that wins, where it has one | 17.8 | |
| Winner's own clock, every road, mean miss | 8.78 | 8.67 |
| Soonest clock on the table, mean miss | 11.82 | 11.05 |
| 95% taken off the soonest clock | | 0.32 to 1.29 |
| ... turns 0 to 50 | 16.19 | 14.85 |
| ... turns 50 to 100 | 12.68 | 11.99 |
| ... turns 100 to 150 | 10.78 | 10.07 |
| ... turns 150 to 200 | 5.80 | 5.63 |
| Winner and road named by the soonest clock | 36% | 39% |
| Science clocks of seats that did not win by it, run out before the end | 13.7% of 8,601 | 14.7% of 10,233 |

Kept. Against the forecaster the table now reads 20.1 to 8.7 for the seat
that wins and 16.7 to 11.1 for the soonest clock (it read 8.7 and 11.7
before the regime). The 875 readings of a rival not met stayed without a
clock here: the game reports nothing of it (the next section reads them
from the turn and the table). The regime is the mirror's only: a
board of the engine's own games shows every seat's cities, and the fits of
those games have no model of it. At Prince, where a mirror is read by the
lent table, a rival met and not found keeps no Science clock; the seat that
wins there is the mirror's own in all 22 games.

A build of this change replaying all 382 recorded games shows what the
record says: 59,418 fitted clocks are the record's arithmetic on the build's
own readings to 0.005 of a turn; 36,253 are shown where a fit is published
and 6,611 readings keep the forecaster's where none is, none wrong. The
regime's 1,882 readings at Deity each show a Science clock where the
forecaster had none.

Tried on the way, on the 89 games before the last was kept (soonest clock
11.66 without the regime): fitted on the rivals' readings alone and not the
mirror's own seat's (11.00); fitted only on the readings it gives a clock
(11.18, the winner's clock 11.5 out on them); without the cities reported
(10.88, against 10.85 with). The research the launches ask and the whole
tree's are both read: they were not told apart on these games.

**A road is now held against the forecaster on its own.** The same refit
kept one more game, a Religious win at Prince, and that was the twentieth
game won by Religion: enough to make the Religious regimes eligible. Fitted,
they read a Religious winner 89.0 turns out where the forecaster reads it
21.7 (fourteen of the twenty are the mirror's own seat at Prince), and under
the rule as it stood that took six majors out of the sizes the fit is
carried to: the mirror's fit would have been published nowhere. So before
the sizes are judged, each road is held against the forecaster with every
other road's fitted clocks in place (`roads_left`), and left when the seats
that won by it read further out by its clocks, or the table's soonest clock
does. Religion is left (89.0 against 21.7), and the duels' conquests
(the soonest clock 21.40 with them, 20.61 without). Every road the table
had keeps its clock.

### A live rival not met: its Science road from the turn and the table

That left the rival the mirror has not met at all. The game reports nothing
of it: no science, no technology, no city, so no reading of the road says
anything, and it had no Science clock from the forecaster or from the fit.
At a table of Firaxis's rivals at Deity it is often the seat that wins, and
early in a game most often:

| The 90 mirrored games at six majors, Online, Deity | Readings of a seat that went on to win by Science | Of a rival not met |
|---|---|---|
| Turns 0 to 50 | 522 | 398 |
| Turns 50 to 100 | 580 | 330 |
| Turns 100 to 150 | 592 | 147 |
| Turns 150 to 200 | 407 | 0 |
| The whole game | 2,108 | 875, in 56 of the games |

While the winner is a seat with no clock, the table's soonest clock is some
other seat's, and the game is read to end when that seat would win.

A regime of its own, `science_unmet`, reads the road from what is known:
the turn, and the table. Its clock is when a rival nothing was known of
went on to launch from here, at this difficulty. It is fitted on the rows of
rivals not met alone (9,474 readings, 946 of them of a seat that
won by Science), a straight line on 3 readings
(`frac`, `left`, `level`: the share of the speed's turns gone, the turns left
and the difficulty), and the engine reads a seat so only on a mirror's
board, of a rival the mirror's seat has not met (`unmet_science` in
`learned_clock.rs`).

It fills a road in, as the regime above does, and is kept by the same rule
(`filling`). The two are judged in order, the one that reads something of
the rival first: each with the ones before it in place and the ones after
it left out of both sides. Judged the other way round, the first would be
held against clocks it never replaced.

| 90 games, each read by clocks made without its part | Without the regime | With it |
|---|---|---|
| Readings of the seat that wins with no clock on its road | 36% | 7% |
| Science winner's readings with no clock | 42% | 0% |
| The 875 readings it gives a Science winner a clock: mean miss | no clock | 9.2 (median 0.4 early) |
| The forecaster's Science clock for the seat that wins, where it has one | 17.8 | |
| Soonest clock on the table, mean miss | 11.05 | 10.43 |
| 95% taken off the soonest clock | | 0.23 to 1.06 |
| ... turns 0 to 50 | 14.85 | 12.87 |
| ... turns 50 to 100 | 11.99 | 11.79 |
| ... turns 100 to 150 | 10.07 | 9.86 |
| ... turns 150 to 200 | 5.63 | 5.63 |
| Winner and road named by the soonest clock | 39% | 40% |
| Winner's own clock, every road, over the readings that have one | 8.67 | 8.85 |
| Science clocks of seats that did not win by it, run out before the end | 14.7% of 10,233 | 21.8% of 16,076 |

Kept: the table's soonest clock, which every reading has, is closer by the
whole interval, and by 2.0 turns in the first fifty turns. Two lines of
the table go the other way and are what the regime costs. The mean over the
winner's readings that have a clock is 0.18 up (95% -0.58 to +1.03): it
now counts the early readings of a winner not met, 29 in a hundred of
the winner's readings, which were in no mean before. And every rival not
met carries the same clock, so in a
game that outlasts it they have all run out: 22% of the Science clocks
of seats that did not win had, by 8.3 turns.

Against the forecaster the table now reads 20.1 to 8.8 for the seat
that wins, with a clock on 93% of its readings where the forecaster had one
on 49%, and 16.7 to 10.4 for the soonest clock. The regime is the
mirror's only: a board of the engine's own games shows every seat. At
Prince, where a mirror is read by the lent table, a rival not met keeps no
Science clock; the seat that wins there is the mirror's own.

Tried on the way, on the same games: the regime taught from every rival's
rows, met or not (the soonest clock 10.50 where the rows of rivals not met
alone gave 10.43); the number of rivals still to meet as a reading (10.40,
no closer than chance); a seat that did not win counted for more in the fit
(from the road's 0.02 to 0.05, 0.1, 0.2, 0.5 and 1: 10.42, 10.43, 10.52,
10.77 and 10.97, with fewer clocks run out and the winner's further). The
road's own weight is kept: nothing new is chosen on these games.

**A build against its record.** A build of this change replayed all 406
recorded games of Civilization VI that replay (191 with a board to read):
68,611 fitted clocks are the record's arithmetic on the build's own readings
to 0.005 of a turn; 42,971 are shown where a fit is published and 6,611
readings keep the forecaster's where none is, none wrong. The regime's 6,718
readings at Deity each show a Science clock where there was none. Nine fresh
games of the engine's own (the stock table, four majors at King, a shorter
turn limit, a later start) show 5,713 fitted clocks, none wrong, and no
reading of the regime: every seat is in view.

**An interval's ends are drawn often enough to be read.** Made again on
the same games replayed in another order, the fit lent the Prince table no
more: the low end of what its clocks take off the seat that wins read -0.0
where it had read +0.3. Nothing in the games had changed. That end is an
estimate from 2,000 draws of 22 games, and with the seed of the draw alone
it moved between -0.35 and +0.51 of a turn; drawn 200,000 times it is +0.07
to +0.11. A group of few games is now drawn more often (four million picks
of a game in all, `draws_for` in `score.py`: 181,818 draws of 22 games, and
2,000 as before of 2,000 games or more), which reads that end to a few
hundredths of a turn, and mirrored games are read in the order of their
names, so the same games make the same record however they were replayed.
The Prince table is lent as it was, clearing zero by 0.09 of a turn on the
winner's clock and 7.6 on the soonest. Every interval in the record is
drawn again: half of their ends are within 0.04 of a turn of what they were
and one in twelve is more than 0.2 off. No other verdict hung on one: what
each fit reads and how far each setting is carried, the pair kept apart,
the wait, the lent table and its lines, the roads left to the forecaster
and the fits' constants for the engine's own games are as they were.

### Every mirrored table, by the mirror's fit

The mirror's fit is made on every mirrored game as dealt, whatever its
table, and published by the rule of forty games at one: six majors at
Deity. What it does at each
table, every game read by a fit made without its fifth, and in how many of
the table's games each clock reads closer and further by it (a game's own
mean, where it has a clock both ways; games within a tenth of the speed's
limit are counted with the ones as dealt; no interval is given where a draw
of the table's games can hold no seat that won with a clock):

| Mirrored table | Games | As dealt, read by | Winner's own clock: as published | by the mirror's fit | 95% taken off | games closer / further | Soonest clock: as published | by the mirror's fit | 95% taken off | games closer / further |
|---|---|---|---|---|---|---|---|---|---|---|
| Six majors, Deity | 91 | the mirror's fit | 19.1 | 8.8 | +8.2 to +12.5 | 72 / 11 | 16.6 | 10.4 | +4.9 to +7.5 | 80 / 11 |
| Six majors, Deity, another turn limit | 12 | the mirror's fit | 0.0 | 0.0 | +0.0 to +0.0 | 0 / 0 | 0.0 | 0.0 | +0.0 to +0.0 | 0 / 0 |
| Six majors, Immortal | 12 | the mirror's fit | 16.0 | 15.9 | none | 3 / 4 | 17.9 | 14.6 | -0.4 to +6.7 | 8 / 4 |
| Six majors, Immortal, another turn limit | 5 | the mirror's fit | 22.8 | 3.7 | none | 2 / 0 | 18.8 | 9.9 | +0.0 to +14.6 | 2 / 0 |
| Six majors, Emperor | 3 | the forecaster | 9.3 | 11.1 | none | 0 / 2 | 13.6 | 14.4 | -3.4 to +3.8 | 1 / 2 |
| Six majors, Prince | 22 | the fit of the engine's own games | 24.8 | 16.6 | -1.8 to +16.0 | 7 / 1 | 28.4 | 17.0 | +8.1 to +14.7 | 20 / 2 |
| Duels, Deity | 40 | the forecaster | 4.4 | 4.4 | +0.0 to +0.0 | 0 / 0 | 41.6 | 41.6 | +0.0 to +0.0 | 0 / 0 |
| Duels, Immortal | 2 | the forecaster | 38.7 | 38.7 | +0.0 to +0.0 | 0 / 0 | 77.6 | 77.6 | +0.0 to +0.0 | 0 / 0 |
| Duels, Emperor | 4 | the forecaster | 0.0 | 0.0 | none | 0 / 0 | 27.3 | 27.3 | +0.0 to +0.0 | 0 / 0 |

- **Deity** is where it is published: closer by the whole interval on both
  clocks, the seat that wins in 72 games against 11 and the soonest clock in
  80 against 11.
- **Prince** is lent the table of the engine's own games through lines of
  its own, which reads the seat that wins 18.3 turns out and the soonest
  clock 14.5. The mirror's fit reads them 16.6 and 17.0: the two together
  33.6 against the lent table's 32.9, and its winner's clock not clear of the
  forecaster's (-1.8 to +16.0) where the lent table's is. The lent table
  stays. The mirror's fit agrees with the lending on what matters for it:
  the forecaster is far out at Prince, the soonest clock further than
  either fit in 20 of the 22 games. The rule that lent the table on fifteen
  games is borne out by a second fit that never saw them.
- **Immortal is published to, by its own games.** A table with fewer than
  forty games cannot pass the rule a table is carried by, and is held to
  more instead (`mirror_small`): every recorded game the fit would read
  there, each read by a fit made without its fifth, by the rule a fit of
  conquests is kept by, on ten games at least. At Immortal that is fourteen
  games, the nine as dealt and the five with a turn limit of their own that
  the fit reads (a turn limit cut short, below). The seat that wins reads
  18.7 turns out by the forecaster and 13.2 by the mirror's fit (-2.5 to +13.2),
  the soonest clock 20.6 and 15.2 (+1.3 to +9.3; closer in 10 games,
  further in 4), and the two together +0.3 to +22.0 turns closer: above zero
  by the whole interval, neither further out by it. The games as dealt
  alone say less (14.6 to 15.4 and 16.8 to 14.3, the two together -5.6 to +12.2),
  and the ones with a limit of their own more (23.1 to 9.0 and 26.8 to 16.7,
  +6.3 to +36.2). The fit reads the difficulty and is the closer beyond chance at the
  tables on either side with games enough to say so, Deity and Prince. The
  fit of the engine's own games reads Immortal twice as far out as either.
- **Emperor** keeps the forecaster on its measurement: three games, the seat
  that wins 9.3 to 11.1 and the soonest clock 13.6 to 14.4, further out on
  both in two of them (the two together -5.0 to +3.8).
- **Duels** do not move: they end by conquest or on the turn limit, and the
  mirror's fit has no clock for either (the section below).

**Culture.** Eight recorded Culture wins have a board to read: three at
Deity, four at Immortal, one at Emperor, one of the eight by the mirror's
own seat. The forecaster has no Culture clock for any of the eight winners
on any reading, to the turn before the win: it counts a rival's visitors
from what a mirror is shown of it, and the game's own counters run at about
eight times that rate. A Culture clock fitted on the mirrored games was
tried thirty ways (five sets of the regime's readings, from two of them to
all; a seat that did not win counting 0.02, 0.05 or 0.2; on every reading,
or on those of a seat with a visitor), each game read without its fifth. At
the Deity table every one of the thirty reads the soonest clock further out
by the whole interval (10.4 to between 10.5 and 11.6) and the seat that
wins further out as well (8.8 to between 8.9 and 10.9).
At Emperor and Immortal together the best of them reads the soonest clock
17.4 to 13.7 (+1.0 to +6.3), and the mirror's fit with no Culture clock at
all reads it 13.6: what is gained there is the other roads', and the
Culture winners' own clocks are 22 to 42 turns out, each game left out in
turn. No Culture clock is published for a mirrored game; the fitted ones
are worse than none.

**Religion.** Twenty recorded Religious wins: fourteen by the mirror's own
seat at Prince, three by it and two by rivals at Deity, one at Immortal.
The fit as first made read a Religious winner four times further out than
the forecaster. Tried again on four sets of the regime's readings, from two
of them to all, a seat that did not win counting 0.02, 0.05 or 0.2, on
every reading or on those of a seat a fifth of the cities follow:
twenty-four fits.
Twenty-two read the Deity table's soonest clock further out by the whole
interval (10.4 to between 11.0 and 19.7); the other two leave it within
chance (10.5 and 10.6) and read the seat that wins further out (8.8 to
10.1 and 10.7). The road keeps the forecaster at the mirror's own table,
and at Prince the lent table's line reads it.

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

Looked for once more, reading by reading. The game's own rival takes the
duel in 45 of 46, by conquest in 26 and on the turn limit in 19, and the
conquests fall anywhere from turn 71 to turn 215. Of the duels still on at a
turn, how well one figure tells those that will fall from those that will
run to the limit (0.5 is a coin, 1 is certain), and among those that fall,
how it ranks with the turns they have left:

| Reading, the rival's against the mirror's seat | Turn 50 | Turn 100 | Turn 150 | Rank with the turns left, turn 100 |
|---|---|---|---|---|
| Score | 0.64 | 0.59 | 0.55 | -0.38 |
| Technologies ahead | 0.68 | 0.73 | 0.57 | -0.25 |
| Military strength | 0.53 | 0.52 | 0.47 | -0.24 |
| Cities reported | 0.48 | 0.38 | 0.42 | -0.36 |
| The mirror's seat at war | 0.56 | 0.52 | 0.49 | -0.36 |

Nothing reaches 0.75 on forty-odd games, and the best of them fades as the
game goes on. A clock that cannot tell the two kinds of duel apart sits
between a conquest at turn 155 and a limit at turn 250, forty turns from
both.

**One fit of the engine's duels and the recorded ones.** Tried sixteen more
ways: the recorded duels fitted together with the engine's 777 duels only
conquest can win, and with those and the 1,950 with a setup of the player's
own, a seat that did not conquer counting 0.05, 0.2, 0.5 or 1, the fitted
clock given where the forecaster has a conquest clock or wherever it reads,
each recorded duel read without its fifth. Given where the forecaster has
one, the seat that wins reads closer at the two lower weights (4.0 to 1.8
and to 2.8, beyond chance) and the soonest clock does not (40.9 to between
39.3 and 42.6, every interval across zero or below it). Given everywhere,
the duels that end by conquest gain what the ones that end on the limit
lose: the soonest clock 76.9 to between 43 and 70 in the first and 10.3 to
between 10 and 50 in the second, 40.9 to between 37.0 and 46.9 over all,
none beyond chance, and the seat that wins 7 to 21 turns further out.
Twenty-eight fits in all leave the table's soonest clock where the
forecaster has it.

### A setup of the player's own

Games the engine played with one thing set by hand, by the clocks of the fit
of the engine's own games, which never saw one (the rules of the next section
and the later eras are in the table too; they were played after):

| Setup | Tables | Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | 95% taken off | Winner and road named, before | after | Readings both speak on | before | after | Closer |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| longer turn limit 400 | 4 seats, chieftain; 4 seats, immortal; 6 seats, prince; 6 seats, warlord; 8 seats, chieftain; 8 seats, king; 8 seats, prince | 102 | 43.4 | 24.9 | 0.6 to 39.8 | 44.0 | 30.6 | 6.7 to 20.9 | 25% | 40% | 2172 | 43.4 | 13.8 | yes |
| map size larger 1 | 4 seats, immortal; 4 seats, king; 4 seats, prince; 6 seats, prince; 8 seats, prince | 104 | 27.1 | 13.6 | 7.9 to 21.3 | 19.4 | 16.5 | -1.6 to 8.1 | 31% | 35% | 2624 | 27.1 | 9.2 | yes |
| map size larger 2 | 4 seats, emperor; 6 seats, prince | 84 | 18.2 | 6.5 | 9.3 to 14.7 | 11.1 | 9.9 | -0.3 to 2.5 | 39% | 22% | 2464 | 18.2 | 6.0 | yes |
| map size smaller 1 | 4 seats, chieftain; 4 seats, deity; 6 seats, prince; 8 seats, deity; 8 seats, warlord | 87 | 26.5 | 18.6 | 4.4 to 12.2 | 31.5 | 16.0 | 10.3 to 21.6 | 18% | 51% | 944 | 26.5 | 10.6 | yes |
| required victories 2 | 4 seats, immortal; 4 seats, settler; 6 seats, prince; 6 seats, settler; 8 seats, chieftain; 8 seats, immortal | 145 | 20.2 | 28.8 | -10.1 to -7.0 | 15.6 | 37.6 | -24.7 to -19.4 | 28% | 23% | 5724 | 20.2 | 27.5 | no |
| required victories 3 | 4 seats, prince; 6 seats, prince | 65 | 1.0 | 1.0 | 0.0 to 0.0 | 3.3 | 52.3 | -56.0 to -42.0 | 14% | 4% | 1297 | 1.0 | 1.0 | no |
| required victories 4 | 6 seats, prince | 40 | 1.0 | 1.0 | 0.0 to 0.0 | 1.0 | 23.7 | -23.8 to -21.6 | 0% | 12% | 726 | 1.0 | 1.0 | no |
| required victories 5 | 6 seats, prince | 40 | 1.0 | 1.0 | 0.0 to 0.0 | 1.0 | 1.0 | 0.0 to 0.0 | 0% | 6% | 719 | 1.0 | 1.0 | no |
| shorter turn limit 150 | 6 seats, prince | 60 | 1.9 | 7.5 | -10.0 to 0.0 | 1.2 | 1.2 | -0.1 to 0.1 | 13% | 16% | 247 | 1.9 | 1.1 | no |
| start era 1 | 4 seats, immortal; 6 seats, prince; 8 seats, king | 89 | 21.1 | 11.5 | 7.3 to 12.1 | 20.2 | 12.2 | 6.7 to 9.2 | 22% | 41% | 1649 | 21.1 | 8.7 | yes |
| start era 2 | 4 seats, king; 6 seats, chieftain; 6 seats, prince; 8 seats, warlord | 82 | 23.1 | 23.9 | -5.1 to 3.5 | 24.2 | 19.7 | 0.9 to 8.1 | 65% | 51% | 1913 | 23.1 | 20.4 | no |
| start era 3 | 4 seats, deity; 6 seats, prince; 8 seats, warlord | 89 | 22.3 | 19.1 | -1.0 to 6.6 | 23.8 | 14.4 | 5.8 to 12.5 | 55% | 48% | 2005 | 22.3 | 16.3 | yes |
| start era 4 | 6 seats, prince; 8 seats, prince | 45 | 24.0 | 26.9 | -11.3 to 4.8 | 27.6 | 20.9 | 0.0 to 12.5 | 65% | 50% | 1014 | 24.0 | 22.2 | no |
| start era 5 | 6 seats, prince; 6 seats, settler; 8 seats, emperor | 50 | 23.3 | 32.0 | -16.0 to -1.7 | 27.3 | 21.0 | 1.3 to 11.1 | 58% | 42% | 1078 | 23.3 | 26.9 | no |
| start era 6 | 6 seats, prince | 40 | 18.6 | 43.3 | -30.9 to -18.4 | 21.9 | 20.5 | -1.6 to 4.4 | 68% | 28% | 706 | 18.6 | 36.9 | no |
| start era 7 | 6 seats, prince | 40 | 18.1 | 39.9 | -27.7 to -15.5 | 21.5 | 21.7 | -1.9 to 1.5 | 64% | 30% | 774 | 18.1 | 33.7 | no |
| start era 8 | 6 seats, prince | 40 | 20.9 | 44.6 | -31.8 to -15.4 | 20.8 | 26.3 | -7.4 to -3.6 | 77% | 7% | 683 | 20.9 | 36.6 | no |
| teams 2 | 4 seats, prince; 6 seats, king; 6 seats, prince; 8 seats, deity; 8 seats, king; 8 seats, settler | 90 | 38.7 | 35.9 | -5.0 to 9.4 | 23.0 | 14.9 | 6.5 to 9.9 | 23% | 28% | 1356 | 38.7 | 18.2 | yes |
| teams 3 | 6 seats, prince | 60 | 32.5 | 20.1 | 7.8 to 17.7 | 20.7 | 11.5 | 6.6 to 11.8 | 22% | 34% | 965 | 32.5 | 11.2 | yes |

- **Another size of map: carried one size smaller and two larger**, at the
  stock table and at tables of four and eight majors. The forecaster has no
  clock for the winner in a third to two-thirds of readings; the table has
  one in all of them. Six majors do not fit a map two sizes smaller.
- **A later era to begin in: by this fit, carried to the Classical Era (1)
  and no further.** A game begun in the Medieval Era (2) is read
  0.7 turns further out for the seat that wins (the interval is
  -5.1 to 3.5), so this fit does not speak for it. One begun in the
  Renaissance (3) is read closer on both measures, but an era is carried only
  by way of every era before it, and from the Industrial Era (4) on the fit
  reads the seat that wins 3 to 25 turns further out than the forecaster
  does. From the Medieval Era on the game is another one: Diplomacy wins 52
  and 47 of the 60 stock-table games, where it wins 18 of 60 from the
  Classical Era. These eras are read by the fit that reads the setup, below.
- **A turn limit past the speed's own: carried.** The game is the stock game
  until turn 250, and nearly all of them are over by then.
- **A turn limit short of the speed's own: not carried.** Fifty-seven of sixty
  games cut at turn 150 ended on that turn, by Score. The forecaster's Score
  clock is the limit itself, and a fitted clock for a road that would have
  finished after it is no closer to anything. (Cut less far it is carried:
  "A turn limit cut short, by the tenths it is short", below.)

A kind is carried as far as every value on the way read closer on forty games
or more, by both measures. That is this fit's reach; which fit reads a game is
settled below, by lists generated from the record. They apply to the engine's
own games only: no mirrored game was recorded with a setup of its own.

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
| start era with longer turn limit | start era 1 with longer turn limit 400 | 45 | 16.7 | 10.7 | 3.9 to 8.2 | 18.2 | 10.9 | 5.8 to 8.8 | 21% | 32% | 929 | 16.7 | 6.9 | yes |

Every pair of kinds one game can have (a map is not smaller and larger at
once) reads closer, and so do both sets of three. The fit speaks for as many
at once as every combination played read closer on forty games or more: three.
Several at once are now read by the fit that reads the setup, below, which
reads them closer and reads 3 at once.

### The setup's other rules: the Mercy Rule, teams, more than one victory needed

`clock_export` gained `--mercy-rule`, `--required-victories` and `--teams`,
and 360 games were played under them at the stock table. The rows are the fit
of the engine's own games; teams and two victories needed are read by the fit
that reads the setup, below.

| Rule | Games | Winner's own clock: forecaster | fitted | 95% taken off | Soonest clock: forecaster | fitted | 95% taken off | Fit shown |
|---|---|---|---|---|---|---|---|---|
| The Mercy Rule at 0.9, read against its stock twin | 60 | 29.2 | 12.3 | 10.9 to 25.6 | 18.1 | 12.0 | 3.0 to 9.2 | yes |
| Three teams of two | 60 | 32.5 | 20.1 | 7.8 to 17.7 | 20.7 | 11.5 | 6.6 to 11.8 | yes |
| Two teams of three | 60 | 40.3 | 30.9 | 1.9 to 16.9 | 21.9 | 14.1 | 5.9 to 9.9 | yes |
| Two victory types needed, at 6 tables | 145 | 20.2 | 28.8 | -10.1 to -7.0 | 15.6 | 37.6 | -24.7 to -19.4 | not this fit: see below |
| Three victory types needed, at 2 tables | 65 | 1.0 | 1.0 | 0.0 to 0.0 | 3.3 | 52.3 | -56.0 to -42.0 | no |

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
- **More than one victory type needed: not carried by this fit.** The game
  plays on past the first road finished, which no game it was made on did.
  The rows are the games played again with the turn each road was finished
  written out, and the soonest clock is each seat's last road needed (both
  explained below): the fit reads the seat that wins 9 turns
  further out than the forecaster and the end of the game 22. With
  three needed every game runs to its turn limit. Two needed is read by the
  fit that reads the setup; three and more keep the forecaster.
- **A seat dealt a difficulty of its own** keeps the forecaster and was not
  played: the readings carry one difficulty for the table, so there is no
  clock of the fit's to score for it.

### A fit that reads the setup

The fit of the engine's own games was made on games set up as dealt and reads
any other game as one of them. For a map a size off or a Classical start that
is close enough. For a game begun in the Atomic Era it is not: Diplomacy wins
37 of 40 by turn 111 on average, and that fit reads the seat that wins
43.3 turns out where the forecaster reads 18.6.

**The fit.** A third fit (`Fit::SetUp`): the same regimes and the same
readings, and five more at the end of each: the era the game began in, the
sizes its map is off the one its majors are dealt, the victory types a winner
needs past one, the allies a seat has, and the roads the seat has finished.
All five are nought in a game set up as dealt, and a game set up as dealt is
still read by the fit of the engine's own games, byte for byte the one that
shipped: this fit speaks only for a setup of the player's own. It is made on
6369 games, 2327 of them with a setup of their own, and each is read
here by a fit made without its fifth of the games. It was first made on
6009, with no game of several things at once at a table other than the
stock one; what that fit read, and why it was made again, is told where it
matters below.

**A road finished short of winning.** Where a winner needs two victory types
a seat finishes a road and the game goes on: in the 120 such games at the
stock table seats finished 626 roads short of winning, 39 turns before the
game's end on average. A road's clock is the turns until its seat finishes
that road. A finished road is a finish the fit learns from, as a win is; once
finished it has no clock left to fit and keeps the forecaster's. The measures
follow: the soonest clock held against the game's real end is, for each seat,
the last road it still needs (its second soonest where it needs two and has
finished none), and the clocks of the roads finished short of winning are
scored on their own, against the turn each was finished (the third figure
of three in the tables: forecaster / the fit of the engine's own games / this
fit).

**The wait behind a seat's soonest road.** Read so, the fit calls the end of
a two-victory game early (a mean miss of 29.6 on the games that ask two): it
reads each road on its own, and a seat finishes one and then the next. So in
a game that asks more than one victory, each road behind a seat's soonest
fitted clock waits a number of turns for every road ahead that the seat has
to finish first (`WAIT_BEHIND`, at the fitted speed and stretched with the
game's). The wait is the one of nine tried with the smallest mean miss of the
soonest clock on the 560 games that ask two (0: 29.6, 5: 26.5, 10: 24.2, 15: 22.9, 20: 22.3, 25: 22.4, 30: 23.1, 35: 24.4, 40: 26.2);
each of those games is read with the wait chosen without its fifth of them,
and the fifths chose 20, 25. The fit as first made chose 30, on the 300 such
games there were then, nearly all at the stock table; 20 is what suits the
games that ask two at every table and with other things set. Tried and left,
on the sixty games first played: the fitted clock only where the forecaster
has one too (the end still five turns further out than the forecaster's), the
fitted clock only for a seat one road short of winning (a third of a turn
closer, the finished roads untouched), and a floor in place of the wait (a
later road no sooner than the soonest and so many turns: at no size were all
three measures closer than the forecaster's).

| One thing set, at the stock table | Games | Winner's own clock: forecaster | fit of the engine's own games | fit that reads the setup | 95% it takes off the forecaster | Soonest clock: forecaster | engine's own | the setup's | 95% taken off | A road finished short of winning: the three | Closer | Read by |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| longer turn limit 400 | 60 | 28.6 | 12.0 | 14.0 | +9.5 to +21.6 | 19.1 | 11.6 | 11.4 | +5.1 to +10.1 | - | yes | the engine's own |
| map size larger 1 | 60 | 21.7 | 8.3 | 10.9 | +7.1 to +15.1 | 13.7 | 10.6 | 8.6 | +3.3 to +6.7 | - | yes | the engine's own |
| map size larger 2 | 60 | 20.3 | 7.0 | 8.0 | +9.1 to +15.9 | 12.0 | 8.5 | 6.8 | +3.9 to +6.4 | - | yes | the setup's |
| map size smaller 1 | 60 | 28.7 | 17.6 | 15.1 | +8.8 to +20.1 | 25.6 | 15.7 | 15.5 | +5.8 to +14.5 | - | yes | the setup's |
| required victories 2 | 120 | 18.4 | 26.3 | 13.2 | +3.7 to +6.7 | 13.7 | 36.2 | 13.6 | -1.1 to +1.3 | 19.5 / 10.8 / 16.1 | yes | the setup's |
| required victories 3 | 60 | 1.0 | 1.0 | 1.0 | +0.0 to +0.0 | 1.0 | 40.9 | 1.4 | -0.5 to -0.3 | 19.7 / 15.8 / 18.5 | no | the forecaster |
| required victories 4 | 40 | 1.0 | 1.0 | 1.0 | +0.0 to +0.0 | 1.0 | 23.7 | 1.0 | +0.0 to +0.0 | 20.0 / 15.5 / 20.5 | no | the forecaster |
| required victories 5 | 40 | 1.0 | 1.0 | 1.0 | +0.0 to +0.0 | 1.0 | 1.0 | 1.0 | +0.0 to +0.0 | 20.1 / 16.1 / 20.4 | no | the forecaster |
| shorter turn limit 150 | 60 | 1.9 | 7.5 | 8.2 | -11.5 to +0.0 | 1.2 | 1.2 | 1.2 | -0.1 to +0.1 | - | no | the forecaster |
| start era 1 | 60 | 21.2 | 11.6 | 12.6 | +5.8 to +11.7 | 19.8 | 12.7 | 13.0 | +5.5 to +8.0 | - | yes | the engine's own |
| start era 2 | 60 | 21.3 | 23.8 | 14.5 | +4.0 to +9.3 | 22.7 | 20.0 | 13.7 | +7.6 to +10.4 | - | yes | the setup's |
| start era 3 | 60 | 23.2 | 20.5 | 14.4 | +6.3 to +10.9 | 25.1 | 16.9 | 15.2 | +8.6 to +11.1 | - | yes | the setup's |
| start era 4 | 40 | 25.1 | 23.8 | 17.3 | +4.3 to +10.6 | 28.5 | 19.6 | 19.7 | +7.0 to +10.4 | - | yes | the setup's |
| start era 5 | 40 | 23.7 | 32.4 | 14.8 | +6.2 to +11.5 | 27.7 | 22.2 | 17.2 | +8.9 to +11.8 | - | yes | the setup's |
| start era 6 | 40 | 18.6 | 43.3 | 12.1 | +3.9 to +8.9 | 21.9 | 20.5 | 12.2 | +8.0 to +11.4 | - | yes | the setup's |
| start era 7 | 40 | 18.1 | 39.9 | 10.2 | +6.1 to +9.7 | 21.5 | 21.7 | 13.3 | +6.7 to +9.7 | - | yes | the setup's |
| start era 8 | 40 | 20.9 | 44.6 | 11.7 | +6.7 to +11.4 | 20.8 | 26.3 | 12.6 | +5.9 to +10.2 | - | yes | the setup's |
| teams 2 | 60 | 40.3 | 30.9 | 15.1 | +17.6 to +34.5 | 21.9 | 14.1 | 14.7 | +4.3 to +10.6 | - | yes | the setup's |
| teams 3 | 60 | 32.5 | 20.1 | 16.3 | +11.6 to +21.6 | 20.7 | 11.5 | 11.8 | +5.8 to +11.9 | - | yes | the setup's |

A value is closer on forty games or more that read no further than the
forecaster on any measure and closer on one; a kind is carried as far as
every value on the way is.

- **A later era to begin in: every era.** From the Medieval Era to the
  Future this fit takes 6.5 to 9.2 turns off the forecaster's miss for the
  seat that wins and 8.2 to 10.4 off the soonest clock's, the whole
  interval above zero in every era on both.
- **Teams: read by this fit**, which has a seat's allies among its readings:
  40.3 to 15.1 for the seat that wins with two teams of three (the fit of
  the engine's own games: 30.9) and 32.5 to 16.3 with three of two
  (20.1).
- **Two victory types needed: carried, with the wait.** 18.4 to 13.2 for
  the seat that wins (3.7 to 6.7 taken off) and 19.5 to 16.1 for the roads
  finished on the way; the end of the game 13.7 to 13.6, no closer and no
  further (-1.1 to 1.3 taken off). The fit as first made, with its wait of
  30, read these games 14.6, 18.5 and 12.1: a turn and a half closer on the end
  and as much further on the seat that wins. The fit of the engine's own
  games, with no wait and no reading of the roads finished, is 26.3 and
  36.2 out.
- **Three and more needed: the forecaster.** All 140 games ended on the
  turn limit, by Score. The forecaster has no sooner clock and is one turn
  off the end; nothing can read closer than that.
- **A turn limit short of the speed's own: the forecaster**, as before (and
  until it was counted by the tenths it is short, below).
- **A map a size off, a turn limit past the speed's, a Classical start:**
  closer by either fit. One thing set alone is read by the fit of the
  engine's own games where it carries the thing and the sum of its two means
  is no greater than this fit's (map size larger 1, start era 1, longer turn limit), and by this fit everywhere else
  it is carried.

**Several at once.** Games at the stock table with two to five things of the
player's own, each within what is carried alone, counted together by how
many:

| Several at once, each carried alone | Games | Winner's own clock: forecaster | fit of the engine's own games | fit that reads the setup | 95% it takes off the forecaster | Soonest clock: forecaster | engine's own | the setup's | 95% taken off | A road finished short of winning: the three | Closer | Read by |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2 things | 325 | 19.5 | 14.3 | 11.8 | +6.5 to +8.9 | 19.8 | 15.2 | 12.4 | +6.4 to +8.4 | 21.6 / 13.9 / 15.8 | yes | the setup's |
| 3 things | 150 | 20.6 | 17.5 | 12.2 | +6.2 to +10.7 | 25.5 | 18.7 | 13.7 | +9.4 to +14.3 | 22.9 / 18.0 / 18.2 | yes | the setup's |
| 4 things | 50 | 20.7 | 32.3 | 17.2 | -0.3 to +7.4 | 40.8 | 22.9 | 15.5 | +19.8 to +31.1 | 23.9 / 28.9 / 22.6 | yes | the setup's |
| 5 things | 45 | 27.7 | 33.9 | 18.3 | +4.8 to +14.4 | 42.0 | 24.0 | 19.3 | +20.2 to +25.1 | 23.5 / 34.5 / 23.3 | yes | the setup's |

| Set together | Games | Winner's own clock: forecaster | the setup's fit | Soonest clock: forecaster | the setup's fit |
|---|---|---|---|---|---|
| longer turn limit with required victories | 105 | 24.1 | 16.5 | 46.5 | 17.8 |
| longer turn limit with teams | 105 | 24.5 | 16.8 | 43.0 | 16.7 |
| map size larger with longer turn limit | 130 | 20.8 | 11.3 | 24.9 | 11.8 |
| map size larger with required victories | 55 | 23.4 | 17.1 | 36.6 | 14.3 |
| map size larger with start era | 175 | 18.9 | 11.1 | 21.6 | 12.3 |
| map size larger with teams | 55 | 21.9 | 14.6 | 31.7 | 12.6 |
| map size smaller with longer turn limit | 125 | 27.9 | 15.9 | 32.1 | 17.1 |
| map size smaller with required victories | 45 | 25.1 | 18.9 | 41.4 | 20.9 |
| map size smaller with start era | 125 | 25.7 | 15.2 | 25.9 | 16.3 |
| map size smaller with teams | 50 | 27.2 | 19.4 | 41.8 | 20.3 |
| required victories with teams | 110 | 22.7 | 16.7 | 40.2 | 16.8 |
| start era with longer turn limit | 240 | 20.8 | 13.6 | 26.7 | 14.6 |
| start era with required victories | 100 | 22.5 | 16.5 | 35.0 | 17.1 |
| start era with teams | 105 | 21.7 | 16.0 | 31.2 | 15.5 |

The fit speaks for as many at once as every count up to it read closer on
forty games or more: 5, which is every kind of thing there is to set. With
four the seat that wins is read 20.7 to 17.2, the end of the game
40.8 to 15.5 and the roads finished short of winning 23.9 to 22.6; with
five 27.7 to 18.3, 42.0 to 19.3 and 23.5 to 23.3.

The fit as first made carried three. With four and five it read the end of
the game twenty turns closer (40.8 to 17.8 and 42.0 to 20.2) but the seat that
wins no closer with four (20.7 to 21.7) and the roads finished short of
winning further out with both (23.9 to 27.2 and 23.5 to 24.3). The forecaster
has no clock for the winner in a fifth and more of those readings and the fit
has one in nearly all, some far off, which the rule holds against it. So for
some hours those games showed the fit only on the roads the forecaster has a
clock for (20.7 to 16.0 and 27.7 to 17.0 for the seat that wins, the end of the
game a turn closer at most). The gate still knows that way of showing a game
(`SET_UP_TOGETHER_WHERE_PRICED`, `only_where_priced`), and no game is shown
so by the fit as it is now.

**At another table.** 287 games with one thing of their own at 28 other
tables (four, six and eight majors, Online to Marathon, Settler to Deity),
each read as the same setup is at the stock table: 30.8 to 20.4 for the
seat that wins (3.3 to 17.8 taken off) and 34.0 to 22.5 for the soonest
clock (7.7 to 15.5). A setup of the player's own is read at every table
the fit of the engine's own games is published at.

**Several at once at another table.** The fit as first made spoke for two
and three at once at other tables on the strength of several at once at the
stock table and of one thing at a time elsewhere: no game of several at once
had been played anywhere else. 360 were then played, ninety a count, at
43 tables (four, six and eight majors, Online to Epic, Settler to Deity),
and read by that fit, which had seen none of them:

| Several at once at another table, by the fit that had not seen them | Games | Winner's own clock: forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | A road finished short of winning: forecaster | fit | Closer |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 things, every road | 90 | 31.0 | 21.9 | +3.1 to +16.3 | 50.8 | 19.0 | +23.0 to +42.0 | 34.5 | 36.2 | no |
| 3 things, every road | 90 | 31.2 | 33.6 | -8.5 to +3.8 | 81.2 | 28.5 | +37.5 to +67.0 | 46.8 | 50.4 | no |
| 4 things, every road | 90 | 28.6 | 33.1 | -9.6 to +0.1 | 66.2 | 29.2 | +30.7 to +43.4 | 33.9 | 36.5 | no |
| 5 things, every road | 90 | 46.5 | 52.9 | -17.9 to +4.4 | 89.9 | 44.4 | +39.9 to +51.2 | 33.9 | 41.6 | no |
| 2 things, where the forecaster has a clock | 90 | 31.0 | 20.5 | +4.3 to +17.8 | 50.8 | 44.5 | +3.9 to +8.5 | 34.5 | 32.0 | yes |
| 3 things, where the forecaster has a clock | 90 | 31.2 | 30.7 | -6.1 to +6.7 | 81.2 | 78.7 | -2.7 to +7.9 | 46.8 | 43.9 | yes |
| 4 things, where the forecaster has a clock | 90 | 28.6 | 27.4 | -2.7 to +5.4 | 66.2 | 64.5 | -1.1 to +4.3 | 33.9 | 29.9 | yes |
| 5 things, where the forecaster has a clock | 90 | 46.5 | 35.9 | +2.2 to +18.6 | 89.9 | 89.4 | -7.8 to +8.5 | 33.9 | 34.9 | no |

The end of the game is read 32 to 53 turns closer at every count, and at no
count is the fit closer on every measure: the roads finished short of winning
are further out at all four, and the seat that wins from three at once on.
Shown only where the forecaster has a clock it reads closer with two, three
and four, and not with five. What it showed at other tables with two and
three at once was more than these games bear out.

So the fit was made again with them, and each game is read by a fit made
without its fifth of the games:

| Several at once at another table (43 tables) | Games | Winner's own clock: forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | A road finished short of winning: forecaster | fit | Closer |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 things, every road | 90 | 31.0 | 18.8 | +7.0 to +18.9 | 50.8 | 19.4 | +22.3 to +41.4 | 34.5 | 28.4 | yes |
| 3 things, every road | 90 | 31.2 | 24.9 | +1.5 to +10.8 | 81.2 | 25.9 | +40.4 to +69.0 | 46.8 | 37.9 | yes |
| 4 things, every road | 90 | 28.6 | 23.5 | +0.6 to +8.8 | 66.2 | 23.7 | +35.1 to +49.7 | 33.9 | 27.0 | yes |
| 5 things, every road | 90 | 46.5 | 38.6 | -0.6 to +15.7 | 89.9 | 39.1 | +45.1 to +56.4 | 33.9 | 28.6 | yes |

Every count reads closer on every measure: the seat that wins by 5 to
12 turns, the end of the game by 31 to 55, the roads finished short of winning
by 5 to 9. As many at once are read at another table as every count up to
it reads closer there, and never more than at the stock table
(`SET_UP_TOGETHER_ELSEWHERE`, and `SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED`
for the roads the forecaster has a clock for): 5. The same games are what
made four and five at once read closer at the stock table, above. One thing
set alone at the stock table moved by 1.0 turns at most for the seat that
wins and 0.9 for the soonest clock, two victory types needed apart.

**Values the fit was made on no game of.** Two of the things carried are
carried at any value: a turn limit any distance past the speed's own, and any
number of teams. Every game the fit was made on has a limit 1.6 times the
speed's own, and two or three teams that divide the table evenly. So 405
games were played with other values, forty-five a group: a limit 2.4 and four
times the speed's own, four and five teams at six majors, three teams at four
and at eight, and three groups with other things set as well. Each is read
by the fit the gate names for it, as it ships; none of them is among the
games it was made on:

| A value no game of the fit has | Read by the fit of | Games | Winner's own clock: forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | A road finished short of winning | Closer |
|---|---|---|---|---|---|---|---|---|---|---|
| A turn limit of 600, 2.4 times the speed's own | the engine's own games | 45 | 25.2 | 13.2 | +7.1 to +18.5 | 19.1 | 9.1 | +7.6 to +12.7 |  | yes |
| A turn limit of 1,000, four times the speed's own | the engine's own games | 45 | 30.8 | 10.9 | +13.7 to +27.5 | 16.8 | 8.7 | +6.0 to +10.3 |  | yes |
| Four teams at six majors: two pairs and two seats alone | the setup's | 45 | 47.0 | 22.3 | +15.0 to +38.2 | 22.4 | 10.5 | +9.4 to +14.3 |  | yes |
| Five teams at six majors: one pair and four seats alone | the setup's | 45 | 32.5 | 15.7 | +11.5 to +23.4 | 24.3 | 9.8 | +12.1 to +17.2 |  | yes |
| Three teams at four majors, Prince: one pair and two seats alone | the setup's | 45 | 30.7 | 14.0 | +11.6 to +22.6 | 28.7 | 16.4 | +6.5 to +18.3 |  | yes |
| Three teams at eight majors, Prince: three, three and two | the setup's | 45 | 39.1 | 24.4 | +6.5 to +24.5 | 18.0 | 8.8 | +7.7 to +10.6 |  | yes |
| Four teams, a Medieval start and a limit of 500 | the setup's | 45 | 17.7 | 13.1 | +0.4 to +8.0 | 17.5 | 8.2 | +7.8 to +10.4 |  | yes |
| Five teams and two victory types needed | the setup's | 45 | 20.9 | 11.8 | +5.1 to +14.2 | 17.7 | 16.9 | -2.2 to +3.9 | 23.5 to 19.4 | yes |
| A limit of 1,000, a Renaissance start and a map one size larger | the setup's | 45 | 18.6 | 8.5 | +7.4 to +12.4 | 20.2 | 9.7 | +8.6 to +12.2 |  | yes |

All nine groups read closer on every measure, unseen: the seat that wins by
5 to 25 turns, the end of the game by 8 to 15 in eight of them and by
0.8 of a turn with five teams and two victory types needed (17.7 to 16.9,
-2.2 to +3.9 taken off: no closer and no further, as with two victory
types needed alone). The build that played them shows the fitted clock in
every one: 300,711 fitted clocks, each the record's arithmetic on the build's
own readings to 0.005 of a turn, none wrong. Nothing was fitted to these
games and no rule of the gate was changed by them: what is published for a
longer limit and for any teams bears out where it had not been tried.

The games of unequal teams found a mistake in the tool that loads the games,
not in the engine. The seats are dealt round the teams in turn, so three
teams at four majors are a pair and two seats alone, and the build reads
each seat's own allies. The loader took every team to be as large as the
table divided by the teams, and refused the games for disagreeing with their
own header. It now counts each seat's own, and still refuses a game whose
build read something else. No game the fit was made on has unequal teams, so
the record is the same but for this table.

**Who reads a game** is `reader` in `learned_clock.rs`, from lists the fit
writes out of the record: `PLAYED_READS` and `SET_UP_READS` (each thing and
how far it is set), `SET_UP_TOGETHER` and `SET_UP_TOGETHER_ELSEWHERE` (how
many at once, at the stock table and at another), the two counts for the
roads the forecaster has a clock for, `OWN_SETUPS_AT_EVERY_TABLE`,
`MERCY_RULE` and `WAIT_BEHIND`. A test works every list and count again from
the record's figures, and the engine's tests hold the gate to them over some
forty setups and the wait to the record.

**A build against its record.** A build of the fit made again (main at
`20dad6e394`) played 29 fresh games: as dealt; two victory types needed; four
and five things at once at the stock table, two of them under the Mercy Rule;
two to five at once at four other tables (four majors on King, four on
Warlord at Standard speed, eight on Emperor at Quick speed, six on Deity);
and four at once with three victory types needed. All 19,809 fitted clocks
it shows are the record's arithmetic on the build's own readings to 0.005 of
a turn, by the fit the record names for the setup: 6,024 of them in the
eight games of four and five at once at the stock table, on every road now,
9,341 in the fourteen games of several at once at other tables, and 8,147
with the wait behind a seat's soonest road. The 1,502 clocks the record
leaves to the forecaster (three victory types needed, and the roads no fit
reads) and the 522 of roads already finished are the forecaster's. None is
wrong.

The tables before were checked the same way. A build of the fit as first
made played 39 fresh games across the setups (as dealt; each kind alone; two,
three, four and five at once; under the Mercy Rule; four, six and eight
majors at Online, Quick and Standard speed) and wrote what it shows beside
its readings. All 23,778 fitted clocks it shows are the record's arithmetic
on the build's own readings to 0.005 of a turn, by the fit the record names
for the setup, 5,902 of them with the wait behind a seat's soonest road. The
3,483 clocks of games the record leaves to the forecaster (three victories
needed, a shorter turn limit, four and five things at once) and the 325 of
roads already finished are the forecaster's. None is wrong. A build of the
table as first fitted, before the last 155 games, was checked the same way
on 48 more games: 34,821 fitted clocks, none wrong.

A build with four and five things at once read where the forecaster has a
clock (main at `9889acce2f`) played 28 more games: sixteen with four or five
things at once at the stock table, two of them under the Mercy Rule, and
games of four at once with three victory types needed, of four at once at
four majors on King, and of the kinds before. All 12,144 fitted clocks it
shows are the record's arithmetic on the build's own readings to 0.005 of a
turn. In the sixteen games 6,646 clocks are the fit's, on roads the
forecaster has a clock for; on the 7,251 readings where the fit would have a
clock and the forecaster has none, the build shows none; 624 finished roads
keep the forecaster's. 2,609 clocks are the forecaster's where the record
keeps it (three victory types needed, four at once at another table). None
wrong.

### A turn limit cut short, by the tenths it is short

A turn limit short of the speed's own was left to the forecaster on sixty
games cut at turn 150 of 250, fifty-seven of which ended on that turn. That
was one limit, far short. A game cut a little short still mostly ends before
its limit, and there the forecaster reads it as it reads any game: twenty to
thirty turns out. So 510 games were played with a shorter limit: 195 with
nothing else set, at 225, 200 and 175 of 250 at the stock table (forty-five
each) and at three other tables (twenty each); ninety more at 190 and 160;
180 with one to four other things set as well, at the stock table; and
forty-five with one other thing at three other tables.

A shorter limit now counts by the tenths of the speed's own limit it is
short by, rounded up (`tenths_short`, the same in the engine and in the
fit's tools), and is carried as every other kind with a value is: as far as
every value on the way reads closer on forty games or more.

| Tenths short | Limits played | Games | Ended by Score on the limit | Winner's own clock: forecaster | fit of the engine's own games | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 225 of 250; 225 at eight majors, King | 65 | 0 | 22.9 | 13.7 | +6.0 to +12.8 | 18.4 | 9.7 | +6.9 to +10.4 | yes |
| 2 | 200 of 250; 200 at four majors, Deity; 400 of 500 at Standard speed | 85 | 0 | 34.6 | 15.8 | +14.0 to +24.5 | 32.0 | 13.1 | +14.3 to +23.7 | yes |
| 3 | 190 and 175 of 250 | 90 | 17 | 26.6 | 15.0 | +8.4 to +15.2 | 13.7 | 9.7 | +2.6 to +5.3 | yes |
| 4 | 160 and 150 of 250 | 105 | 91 | 7.9 | 10.9 | -5.9 to +0.6 | 1.6 | 1.6 | -0.1 to +0.2 | no |

The fit of the engine's own games, which saw none of them, reads a limit up
to three tenths short closer on both clocks: the seat that wins by
9, 19 and 12 turns. Four tenths short, 91 of 105 games end on the limit by
Score; the forecaster's clock is the limit and is 1.6 turns off, and no
fitted clock is closer. Carried to three tenths: a limit of 175 to 249 at
Online speed, 350 to 499 at Standard.

The fit that reads the setup was made again with these games (6,879 games,
2,837 of them with a setup of the player's own). At the stock table, each
game read by a fit made without its part:

| Tenths short | Games | Winner's own clock: forecaster | fit of the engine's own games | fit that reads the setup | Soonest clock: forecaster | fit of the engine's own games | fit that reads the setup | Closer by the setup's fit |
|---|---|---|---|---|---|---|---|---|
| 1 | 45 | 25.6 | 13.3 | 15.0 | 20.1 | 10.2 | 10.2 | yes |
| 2 | 45 | 33.6 | 10.9 | 12.0 | 16.0 | 8.6 | 9.0 | yes |
| 3 | 90 | 26.6 | 15.0 | 16.0 | 13.7 | 9.7 | 9.8 | yes |
| 4 | 105 | 7.9 | 10.9 | 11.9 | 1.6 | 1.6 | 1.6 | no |

Both fits carry it to three tenths, and the fit of the engine's own games
reads a shorter limit set alone no further than the other, so it reads
those games (`PLAYED_READS`), as it does a longer limit.

**With other things set as well** the fit that reads the setup speaks, as
for every setup of several things. The games at the stock table with a
shorter limit and one kind of thing more, whatever else is set, each read by
a fit made without it:

| With a shorter limit | Games | Ended on the limit | Winner's own clock: forecaster | fit | Soonest clock: forecaster | fit | Closer |
|---|---|---|---|---|---|---|---|
| A larger map | 60 | 0 | 19.7 | 12.6 | 17.0 | 7.9 | yes |
| A smaller map | 30 | 0 | 26.8 | 12.5 | 25.2 | 9.2 | too few games to say |
| A later start | 90 | 0 | 19.0 | 13.6 | 17.9 | 8.8 | yes |
| Teams | 60 | 2 | 23.2 | 15.9 | 16.3 | 8.8 | yes |
| Two victory types needed | 45 | 38 | 15.2 | 16.0 | 7.4 | 5.6 | no: kept apart |

**A shorter limit and two victory types needed are kept apart.** A second
victory to win takes a game longer and the limit comes sooner: 38 of the
45 games ended on the limit, and the fit reads the seat that wins further
out than the forecaster (16.0 against 15.2). Each of the two is carried
alone, and a count of things at once says nothing of which they are; so
every pair of kinds played together in forty games or more is now held to
the two headline means, the pair furthest from closer set apart first and
the rest judged again without its games (`SET_UP_APART`). No other pair is
kept apart: every other pair played in forty games or more reads closer on
both.

With that pair's games left out, every count of things at once still reads
closer on every measure:

| At once, at the stock table | Games | Winner's own clock: forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | A road finished short of winning |
|---|---|---|---|---|---|---|---|---|
| 2 | 385 | 20.6 | 12.1 | +7.3 to +9.8 | 19.7 | 12.2 | +6.6 to +8.5 | 21.6 to 15.8 |
| 3 | 195 | 20.9 | 13.1 | +6.0 to +9.9 | 24.0 | 12.9 | +9.2 to +13.2 | 22.9 to 18.2 |
| 4 | 80 | 19.0 | 15.3 | +0.7 to +6.7 | 34.3 | 13.4 | +16.7 to +25.2 | 23.9 to 22.1 |
| 5 | 45 | 27.7 | 18.9 | +4.0 to +14.1 | 42.0 | 20.0 | +19.2 to +24.7 | 23.5 to 23.2 |

At other tables 347 games with one thing set read 30.5 to 20.1 for the
seat that wins and 34.7 to 21.0 for the soonest clock (+4.4 to +16.9 and
+10.3 to +17.2 taken off), sixty of them with a shorter limit; and 135 with
two things read 32.5 to 19.1 and 46.7 to 18.7, forty-five of them with a
shorter limit. The nine groups of values the fit was made on no game of
(a limit far past the speed's own, teams of unequal size) still read closer
on every measure by the fit made again. The wait behind a seat's soonest
road, where two victory types are needed, is chosen again with the fit: 25
turns, where it was 20 (the end of those games 21.41 turns out with 20 and
21.36 with 25).

The tables earlier in this section are of the fit as it was made on 6,369
games. Made again, every group in them is held to the rule again and is
carried as far as it was: each setting alone, every count at once at the
stock table and at other tables.

**A build against its record.** A build of this change played 36 fresh
games of every kind of setup: a limit one, two and three tenths short set
alone (the fit of the engine's own games), four tenths short (the
forecaster), a shorter limit with a later start, a larger map and teams (the
fit that reads the setup), with two victory types needed (the forecaster:
the pair kept apart), and at four majors at King and eight at Standard
speed. It shows 22,439 fitted clocks, each the record's arithmetic on the
build's own readings to 0.005 of a turn, and 2,815 of the forecaster's where
the record keeps it; none wrong. The 382 recorded games of Civilization VI
replayed through the same build show what they did before: 59,418 fitted
clocks to 0.005 of a turn, none wrong.

**Recorded games of Civilization VI with a turn limit of their own.**
21 of the recorded games have one, and the mirror's fit was made on
none of them. 15 were cut at turn 120 of 250: all of them ended on the limit,
by Score, and the forecaster's clock and the mirror's fit, each held to the
limit, both read them to the turn. The other 6 did not end on their limit:
a limit a turn or two short of 250, and two of 650.

| Recorded games with a turn limit of their own | Games | Ended on the limit | Winner's own clock: the forecaster | the mirror's fit | Soonest clock: the forecaster | the mirror's fit | Read by |
|---|---|---|---|---|---|---|---|
| A limit past the speed's own | 2 | 0 | 24.7 | 4.0 | 35.4 | 18.6 | the mirror's fit |
| A limit 1 tenth short | 4 | 0 | 17.1 | 12.9 | 18.8 | 14.2 | the mirror's fit |
| A limit 6 tenths short | 15 | 15 | 0.0 | 0.0 | 0.0 | 0.0 | the forecaster |
| **The limits the fit of the engine's own games reads alone** | 6 | 0 | 20.9 | 8.4 | 24.4 | 15.7 | the mirror's fit |

The 6 are at limits the fit of the engine's own games reads alone
(up to three tenths short, or longer: carried there on hundreds of the
engine's games). Five of them are at Immortal and one at Deity, the two tables the
mirror's fit is published at. The seat that wins reads 20.9 turns out by the forecaster
and 8.4 by the mirror's fit (20.9 to 8.5 on the 121 readings both have a
clock on), and the table's soonest clock 24.4 to 15.7 (95% of what it takes
off: +3.1 to +14.3).

**The rule** (`mirror_limits` in `fit.py`, `MIRROR_OWN_LIMITS`). A mirrored
game with nothing of the player's own but its turn limit is read by the
mirror's fit, at the tables that fit is published at, when the limit is one
the fit of the engine's own games reads alone and the recorded games with
such a limit read closer by the mirror's fit: the soonest clock by the whole
95% interval, the winner's own no further out. Six recorded games would not
carry a limit by themselves; the limits are carried by the engine's games,
and the recorded ones are held to showing no harm. A limit further short
ends the game on it, where both read the turn, and keeps the forecaster as
it does in the engine's own games. With anything else of the player's own
set, or at a lent table, a mirrored game keeps the forecaster: none is on
record.

### The game's last turn

A game with a turn limit ends on it whatever anybody is doing: the limit
crowns the top score, or calls the game off where Score is not one of its
victories. Nothing is won on a later turn. A clock reads one road on its own
and knows nothing of that. On the engine's own games set up as dealt,
31% of the fit's road clocks and 21% of the forecaster's name a turn after
the last one; with a turn limit three tenths short of the speed's own, 87%
do. And the forecaster gives a seat the Score clock only once the seat has
met every rival, which a seat at a table of six seldom has before the middle
of a game: in the 376 games of the engine's own that the limit ended, the
seat it crowned held the Score clock on 33% of its readings.

So the standings hold every published clock to the last turn
(`last_turn::hold`, after every road has its clock, whichever fit or the
forecaster gave it):

- **No clock runs past the turn limit.** A road read as finishing later is
  held to the limit: the last turn is the soonest the seat can still finish
  it, and the nearest a clock can say to what was read. Against any end a
  game can have, a held clock is never further out than the one it was held
  from.
- **The Score clock is the top score's.** The limit crowns the highest score
  among every living seat, so the seat whose score tops the table, every
  living rival counted whether it has met them or not, reads the limit, and
  nobody else has a Score clock. Seats level at the top hold it together.
- **Level with a road held there, Score leads.** A seat's roads are listed
  soonest first; a road that shares the last turn with the Score clock was
  read past the end of the game, and the limit's own verdict is listed ahead
  of it.

Display only, as every published clock is: the planner's forecasts are not
touched, and a world played on past its result has no limit to hold to.

| The engine's own games, each read without its fifth | Games | Ended on the limit | Clock shown | Road clocks read past the last turn | Winner's own clock where it had one: as read | held | Winner's readings with no clock: as read | held |
|---|---|---|---|---|---|---|---|---|
| Set up as dealt, every table | 3,982 | 0 | the fit's | 31% | 14.85 | 14.76 | 0% | 0% |
| ... the same games by the forecaster, shown where no fit is | 3,982 | 0 | the forecaster's | 21% | 29.23 | 27.64 | 49% | 49% |
| Turn limit one tenth short | 45 | 0 | the fit's | 36% | 14.97 | 14.50 | 0% | 0% |
| Turn limit two tenths short | 45 | 0 | the fit's | 60% | 12.02 | 11.35 | 0% | 0% |
| Turn limit three tenths short | 90 | 17 | the fit's | 87% | 16.06 | 12.70 | 17% | 8% |
| Turn limit four tenths short | 105 | 95 | the forecaster's | 100% | 8.11 | 1.23 | 87% | 54% |
| Two victory types needed | 120 | 25 | the fit's | 48% | 13.60 | 12.82 | 13% | 9% |
| Three needed | 60 | 60 | the forecaster's | 41% | 0.00 | 0.00 | 67% | 46% |
| Four needed | 40 | 40 | the forecaster's | 41% | 0.00 | 0.00 | 65% | 40% |
| Five needed | 40 | 40 | the forecaster's | 41% | 0.00 | 0.00 | 65% | 42% |

Every game is read by clocks fitted without its fifth of the games, and
dated as the standings date it (below). As dealt, where no game of 3,982
ran to its limit, the hold costs nothing and takes a tenth of a turn off the
fit's clock for the seat that wins (14.85 to 14.76); where the forecaster is
shown instead it takes 1.6 turns off (29.2 to 27.6, on the half of the winner's
readings it has a clock for). With a turn limit of the player's own it is
worth more the shorter the limit: half a turn at one and two tenths short,
3.4 turns at three (16.1 to 12.7), and at four tenths short, where the
forecaster is shown and nearly every clock it has is read past the end,
8.1 to 1.2.

| Games the turn limit ended | Games | Readings of the seat it crowned | With a Score clock: by the forecaster's rule | as the top score |
|---|---|---|---|---|
| The engine's own, every one | 376 | 16,733 | 33% | 58% |
| ... a turn limit three tenths short | 17 | 578 | 17% | 59% |
| ... four tenths short | 95 | 2,707 | 12% | 50% |
| ... two victory types needed | 25 | 1,078 | 34% | 56% |
| ... three needed | 60 | 2,940 | 33% | 54% |
| Civilization VI, six seats at Deity, a limit of 120 | 12 | 255 | 0% | 43% |
| ... six seats at Immortal, a limit of 120 | 3 | 69 | 0% | 7% |
| ... duels at Deity | 16 | 784 | 87% | 87% |

The seat the limit went on to crown has the Score clock on 58% of its
readings where it had it on 33%; the rest are turns on which another seat
was ahead. In the recorded games of Civilization VI cut at turn 120, the
seat crowned at Deity had a Score clock on none of its 255 readings: the
mirror cannot tell which rivals a rival has met, so by the forecaster's rule
a rival never had one. It has one on 43% of them now. A duel's two seats
meet early and the rule changes nothing there.

**The table's soonest clock does not move.** The scorer has always read it
no later than the limit (`score.measure`): what it assumed of the
standings, they now show. On the mirrored table the fit is published at (six
seats at Deity, the speed's own limit, 90 games) 7% of the fit's clocks are
read past the last turn and the winner's own clock is where it was (8.85
to 8.84).

**A game its limit ended is dated on the limit.** The export counts such a
game to the wrap past its limit (`Game::turn`), a turn nobody plays; the
standings report it on the limit (`Game::reported_turn`). The tables of this
section date it as the standings do (`score.dated`). The sections above
count by the export, which is where a Score clock "a turn off" comes from:
it named the turn exactly.

**What is left in a game the limit ends** is a road read as finishing inside
the limit that does not. In the 152 games with a shorter turn limit that
ended on it, the table's soonest clock is 1.4 turns out by the fit and
1.7 by the forecaster; where three or more victory types are needed
and every game ends on the limit, 0.0.

**A road read just inside the limit is not held to it.** Tried: a clock
within a share of the turns left to the limit read as the limit too. By the
fit, each game read without its fifth, winner's own clock / soonest clock:

| A road is held to the limit from | As dealt (3,982 games) | A shorter turn limit, whatever else is set (570 games) | ... the 152 that ended on it | ... the 418 that ended before |
|---|---|---|---|---|
| The limit itself (the rule) | 14.76 / 14.00 | 12.46 / 8.85 | 0.11 / 1.41 | 14.81 / 11.65 |
| A twentieth of the turns left short of it | 14.78 / 14.00 | 12.60 / 8.86 | 0.11 / 1.18 | 14.98 / 11.75 |
| A tenth | 14.84 / 14.00 | 13.15 / 9.00 | 0.10 / 0.65 | 15.63 / 12.14 |
| A fifth | 16.29 / 14.01 | 15.77 / 10.46 | 0.05 / 0.21 | 18.76 / 14.31 |

Every share reads the seat that wins further out, and over the games with a
shorter limit the soonest clock no closer: what the games that end on
their limit gain, 1.4 turns at most, the ones that end before it lose.
The hold is at the limit itself.

**Recorded games with a turn limit of their own, by the mirror's fit.** The
fit was made on none of them. Held to the limit it reads the 13 at
Deity 1.7 turns out for the seat that wins and 1.4 for the soonest clock,
against the forecaster's 2.8 and 1.6; the 8 at Immortal 8.6 and 12.3
against 21.9 and 19.7. Closer both times. The ones whose limit the fit of the engine's own
games reads alone are read by the mirror's fit at the tables it is published
at (a turn limit cut short, above); the rest keep the forecaster, with its
clocks held.

**A build against its record.** A build of this change (main at
`c584b68908`) played again the 36 games of the check on a turn limit cut
short: a limit one to four tenths short set alone, with a later start, a
larger map and teams, with two victory types needed, at four majors at King
and eight at Standard speed. Every clock it shows is what the record says
held to the game's limit: 13,476 of a fit's and 386 of the forecaster's
where the record keeps it, 10,243 of the two held to the last turn, none
wrong; and 1,488 Score clocks, each on the seat whose score tops the table
and on nobody else, 1,017 of them where the forecaster's rule gave none.
All 406 recorded games of Civilization VI that replay, through the same
build: 38,107 fitted clocks and 3,171 of the forecaster's shown, 8,304 held
to the last turn, 6,450 Score clocks (4,794 where there was none), none
wrong; the 68,611 fitted readings are the record's arithmetic to 0.005 of a
turn, as before.

### Domination and Score

| 108 games of the engine's own | Games | Ended by conquest | By Score on the turn limit | No winner by the limit |
|---|---|---|---|---|
| Conquest and Score on, two to eight majors | 54 | 0 | 54 | 0 |
| Conquest alone, four, six and eight majors | 36 | 0 | | 36 |
| Conquest alone, three majors | 6 | 1 | | 5 |
| Conquest alone, duels | 12 | 8 | | 4 |

The roster's agents do not conquer a table of four or more even when nothing
else wins: there is no game to fit a Domination clock on there, and none that
such a clock would have read. The forecaster puts a conquest clock on 6% of
readings in these games and it is 154 to 172 turns out; it is rarely the
soonest on the table. With Score on, the game ends on its limit: the
winner's Score clock is one turn out wherever it has one (half its
readings) and the soonest clock on the table is 4.4 turns out. That is by
the export's count, which runs to the wrap past the limit: the Score clock
named the turn the standings date the game on, and it is now the top
score's, met or not (the section before). Score keeps the forecaster, and so
does Domination at these tables. The duels are another matter: eight of
twelve ended by conquest, and the section after plays enough of them to fit
the road.

### Domination, where only conquest can win

The roster's agents take a table by arms in one kind of game: a small one
that nothing else can win. Of 777 duels played with Domination the one road
open (Score on the turn limit aside), at every difficulty and every speed,
321 ended by conquest, and 228 of 1,302 games at three majors. With another
road open 1 of 107 duels did, and 1 of the 3,922 games of every size;
where only conquest can win at four to eight majors, 0 of 72.

So the Domination regime has fits, for the games it is won in
(`fit.py --conquest`, `Fit::Conquest`, `Fit::ConquestOfThree`):

- **A size of table has a fit of its own** once twenty of its games that
  only conquest can win ended by conquest: two seats, and three. A game with
  another road open is never fitted on, however it ended. Each fit is made
  on its size's games as dealt and on its games with a setup of the player's
  own, the setup among the readings, and every game is read by a fit made
  without its fifth of the games.
- **What a seat that did not conquer counts for is chosen on conquests**
  (below): 0.1 at a table of two, 0.2 at a table of three.
- **A fit is kept** when, on the games as dealt its weight was not chosen
  on, what it takes off the two headline means together is above zero by
  the whole 95% interval and it puts neither further out by the whole
  interval. Both are kept: the two together +41.0 to +71.5 turns closer at
  two seats, +1.8 to +24.8 at three.
- **The fitted clock stands in for the forecaster's conquest clock, and
  nowhere else.** A seat the forecaster reads no conquest for is given none.
  In the duels the seat that goes on to conquer has the forecaster's clock
  on 38% of its readings, 133.8 turns out; the fitted clock on those same
  readings is 75.6 out. Given to every seat it reads, it would cover 100%
  of them at 90.5 turns out, and the table's soonest clock would be 93.3
  out where it is 86.3 given so: early in a duel nothing on the board says
  who will fall.
- **Carried to the speeds and difficulties** whose own games (forty at
  least) read closer: the two headline means together closer, and neither
  further out by the whole interval. **And to a setup of the player's own**
  as far as games played so read closer by the same rule (below).
- Every other road of the game is read as before, by the fit of the engine's
  own games. A mirrored game keeps the forecaster on the road.

**The weight.** A fit of a road counts a seat that never finished it for
less than one that did (`WEIGHTS`), and how much less was chosen road by
road on games won by it. No game the first study had was won by conquest,
and Domination's weight was a default. It is now chosen as the others were:
a fifth of the size's games set aside, fits made on the rest at six
weights, and each scored on the games set aside by the loss every weight is
chosen by (the two headline means and the bias of the soonest clock). They
are scored at the fitted speed alone, Online, where a turn is the turn the
model counts in: a Marathon game runs six times the turns, and in a mean of
turns over every speed the few slow games would choose the weight for the
many (with the first of the slower games at three majors in, the weight
chosen over every speed moved from 0.2 to 0.1, and Chieftain and Warlord
at Online speed, most of the games, read the soonest clock further out
beyond chance). A
weight is in the running when the games as dealt and the games with a
setup each read closer than the forecaster on both means by one standard
error at least: a weight that leaves a mean where the forecaster has it on
the games set aside is as likely as not to read it further out on the
next games. Among those the losses are a draw of games apart, so the
one-standard-error rule picks: the largest weight that reads the two means
together no further out than the weight of least loss by more than one
standard error of the difference. A larger weight is the one that less
often gives a seat a conquest it will not make.

At a table of two, 616 games set aside at Online speed (115 as dealt):

| A seat that did not conquer counts | Loss | As dealt: winner's own clock | soonest clock | A setup of the player's own: winner's own clock | soonest clock | Closer than the forecaster on every mean by a standard error | Against the weight of least loss: closer by | standard error |
|---|---|---|---|---|---|---|---|---|
| **The forecaster** |  | 10.7 | 28.4 | 27.7 | 22.7 |  |  |  |
| 0.01 | 35.2 | 5.5 | 29.7 | 15.3 | 23.2 | no |  |  |
| 0.02 | 34.7 | 5.5 | 29.1 | 15.3 | 22.7 | no |  |  |
| 0.05 | 34.1 | 5.7 | 27.6 | 16.0 | 21.9 | yes |  |  |
| **0.1, chosen** | 33.6 | 6.2 | 25.6 | 16.6 | 21.1 | yes | least loss |  |
| 0.2 | 34.7 | 7.5 | 23.5 | 19.3 | 20.5 | yes | -1.1 | 0.4 |
| 0.5 | 41.3 | 12.6 | 20.6 | 29.0 | 20.3 | no |  |  |

At a table of three, 585 games set aside at Online speed (222 as dealt):

| A seat that did not conquer counts | Loss | As dealt: winner's own clock | soonest clock | A setup of the player's own: winner's own clock | soonest clock | Closer than the forecaster on every mean by a standard error | Against the weight of least loss: closer by | standard error |
|---|---|---|---|---|---|---|---|---|
| **The forecaster** |  | 26.6 | 6.0 | 33.7 | 6.3 |  |  |  |
| 0.01 | 22.1 | 12.8 | 10.1 | 12.8 | 8.7 | no |  |  |
| 0.02 | 22.0 | 13.2 | 9.2 | 13.5 | 8.2 | no |  |  |
| 0.05 | 21.4 | 14.0 | 7.4 | 14.1 | 7.3 | no |  |  |
| 0.1 | 22.3 | 15.8 | 5.9 | 16.2 | 6.6 | no |  |  |
| **0.2, chosen** | 25.3 | 19.8 | 5.0 | 19.5 | 6.0 | yes | least loss |  |
| 0.5 | 31.8 | 27.1 | 4.5 | 26.4 | 5.5 | no |  |  |

Where no weight reads the games as dealt and the games with a setup both
closer on every mean, the games as dealt choose: they are the ones the fit
is published for whatever else it is carried to, and a value of a setup is
carried or not by its own games (below). That was so here on the first 360
games with a setup; on 1,785 one weight reads both groups closer.

A table of three is taken less often (18% of its games against 41%),
and a seat that did not conquer has to count for more there before the
table's soonest clock reads closer than the forecaster's. One fit of both
sizes was tried at three weights, on the 777 duels and the 627 games at
three majors then played. At 0.05 it read the three majors' soonest clock
further out by the whole interval (6.6 to 7.8, -1.6 to -0.8), at 0.1
within chance of the forecaster's (6.8, -0.6 to +0.1), and at 0.2 closer
(6.3, +0.1 to +0.6) with the duels' seat that wins 40.8 turns out where
it read 37.5 at 0.1. One weight for both is the weight of the size that
needs the larger, so each size is fitted by its own games and takes the
weight they choose.

**Duels.**

| Duels only conquest can win, each read without its fifth | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Carried |
|---|---|---|---|---|---|---|---|---|---|
| Every one the weight was not chosen on | 614 | 255 | 69.9 | 39.5 | +19.6 to +41.6 | 112.2 | 86.3 | +20.2 to +31.6 | kept |
| Every one | 777 | 321 | 69.9 | 38.6 | +21.3 to +42.1 | 112.5 | 87.8 | +19.6 to +30.1 |  |
| Online speed | 537 | 209 | 10.9 | 6.7 | +3.4 to +5.2 | 28.0 | 25.0 | +2.6 to +3.5 | yes |
| Quick speed | 81 | 33 | 11.4 | 8.6 | +1.5 to +4.7 | 39.5 | 33.6 | +4.4 to +7.5 | yes |
| Standard speed | 69 | 18 | 19.5 | 13.8 | +2.4 to +10.5 | 71.6 | 53.8 | +14.5 to +21.2 | yes |
| Epic speed | 45 | 25 | 126.3 | 79.3 | +24.0 to +66.7 | 131.6 | 102.6 | +21.6 to +36.4 | yes |
| Marathon speed | 45 | 36 | 269.0 | 139.9 | +93.6 to +162.6 | 366.2 | 278.6 | +71.4 to +103.1 | yes |
| Settler | 45 | 27 | 27.3 | 19.6 | +4.1 to +11.7 | 33.6 | 29.9 | +2.0 to +5.5 | yes |
| Chieftain | 42 | 14 | 43.6 | 28.4 | +4.8 to +25.6 | 45.7 | 34.7 | +5.9 to +16.3 | yes |
| Warlord | 45 | 18 | 8.9 | 3.6 | +2.7 to +9.1 | 27.9 | 23.8 | +2.3 to +6.0 | yes |
| Prince | 375 | 153 | 96.3 | 52.3 | +29.2 to +59.4 | 154.9 | 118.4 | +28.6 to +44.3 | yes |
| King | 75 | 32 | 41.7 | 26.3 | +2.1 to +30.8 | 65.2 | 57.2 | +2.2 to +14.2 | yes |
| Emperor | 45 | 23 | 35.8 | 24.8 | +4.3 to +17.1 | 45.4 | 43.3 | +0.4 to +3.9 | yes |
| Immortal | 57 | 24 | 10.6 | 6.0 | +2.7 to +7.3 | 32.4 | 29.5 | +1.5 to +4.1 | yes |
| Deity | 93 | 30 | 10.0 | 6.5 | +1.6 to +6.2 | 48.9 | 42.2 | +4.7 to +8.9 | yes |
| Continents map | 75 | 21 | 31.4 | 21.9 | +2.5 to +18.1 | 21.7 | 19.1 | +1.4 to +3.8 |  |
| Pangaea map | 702 | 300 | 70.6 | 39.0 | +21.9 to +42.4 | 119.7 | 93.3 | +21.1 to +32.1 |  |

Kept, and carried to Online, Quick, Standard, Epic and Marathon speeds and to Settler, Chieftain, Warlord, Prince, King, Emperor, Immortal and Deity: 40 tables of two.
The forecaster's conquest clock is furthest out at the slower speeds, where
it counts a march in turns of the fastest one. Marathon is the one speed at
which the soonest clock would read closer with the fitted clock given to
every seat (221.9 against 278.6, the winner's own 169.1 against 139.9, on 45
games): a duel there runs hundreds of turns with no conquest clock on the
table, and the soonest clock reads the limit meanwhile. One speed of five on
one of the two measures; the rule is the same at every speed.

**Three majors.** The study before this one had 177 such games, thirty of
them ended by conquest, and at the duels' weight a fit of them read the
table's soonest clock further out beyond chance. With 1,302 games, a weight
of its own and the same rule:

| Three majors only conquest can win, each read without its fifth | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Carried |
|---|---|---|---|---|---|---|---|---|---|
| Every one the weight was not chosen on | 1038 | 181 | 82.7 | 77.5 | -4.1 to +15.2 | 50.2 | 42.6 | +4.1 to +11.7 | kept |
| Every one | 1302 | 228 | 80.9 | 75.8 | -4.4 to +13.9 | 51.8 | 44.4 | +4.2 to +11.1 |  |
| Online speed | 1122 | 151 | 27.6 | 21.2 | +4.6 to +8.3 | 6.6 | 5.6 | +0.8 to +1.2 | yes |
| Quick speed | 45 | 10 | 46.5 | 39.3 | none | 13.1 | 12.7 | -0.8 to +1.5 | yes |
| Standard speed | 45 | 12 | 53.8 | 48.3 | -1.4 to +14.1 | 38.0 | 27.8 | +7.3 to +13.1 | yes |
| Epic speed | 45 | 27 | 84.8 | 90.0 | -21.8 to +10.3 | 108.0 | 99.4 | +2.4 to +14.5 | yes |
| Marathon speed | 45 | 28 | 166.6 | 158.5 | -21.9 to +33.8 | 271.6 | 230.5 | +19.9 to +60.8 | yes |
| Settler | 45 | 8 | 33.4 | 23.7 | none | 7.4 | 6.7 | +0.1 to +1.5 | yes |
| Chieftain | 180 | 20 | 25.1 | 17.4 | +2.1 to +13.3 | 4.9 | 4.9 | -0.5 to +0.6 | yes |
| Warlord | 45 | 6 | 29.3 | 20.3 | none | 5.2 | 5.2 | -0.9 to +0.9 | yes |
| Prince | 705 | 164 | 95.5 | 90.1 | -6.0 to +16.1 | 78.8 | 67.7 | +6.0 to +16.3 | yes |
| King | 45 | 10 | 32.1 | 24.4 | none | 9.4 | 8.5 | +0.1 to +1.6 | yes |
| Emperor | 57 | 6 | 11.8 | 11.5 | -2.6 to +3.5 | 7.6 | 6.2 | +0.6 to +2.3 | yes |
| Immortal | 180 | 12 | 37.2 | 39.6 | -9.9 to +5.7 | 7.6 | 4.6 | +2.4 to +3.6 | yes |
| Deity | 45 | 2 | 26.2 | 29.2 | none | 7.4 | 3.4 | +3.0 to +5.1 | yes |
| Pangaea map | 1302 | 228 | 80.9 | 75.8 | -4.4 to +13.9 | 51.8 | 44.4 | +4.2 to +11.1 |  |

Kept, and carried to Online, Quick, Standard, Epic and Marathon speeds and to Settler, Chieftain, Warlord, Prince, King, Emperor, Immortal and Deity: 40 tables of three.
The seat that wins reads 82.7 turns out by the forecaster and 77.5 by the fit;
the table's soonest clock, 50.2 and 42.6, is closer by the whole interval.
Most of these games run to the turn limit, where the forecaster's soonest
clock already sits.

| Each size by its own fit and by the other's | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off |
|---|---|---|---|---|---|---|---|---|
| Duels, by the fit of duels (each game without its fifth) | 777 | 321 | 69.9 | 38.6 | +21.3 to +42.1 | 112.5 | 87.8 | +19.6 to +30.1 |
| Duels, by the fit of three, which saw none | 777 | 321 | 69.9 | 54.2 | +5.2 to +27.2 | 112.5 | 83.4 | +22.4 to +36.3 |
| Three majors, by the fit of three (each game without its fifth) | 1302 | 228 | 80.9 | 75.8 | -4.4 to +13.9 | 51.8 | 44.4 | +4.2 to +11.1 |
| Three majors, by the fit of duels, which saw none | 1302 | 228 | 80.9 | 90.2 | -24.4 to +6.1 | 51.8 | 45.1 | +2.7 to +11.1 |

Each size is read closer by its own fit than by the other's: the two means together 126.4 against 137.5 for the duels, 120.2 against 135.3 at three majors.

| Never fitted on, read by the fit of the duels | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off |
|---|---|---|---|---|---|---|---|---|
| Duels, another road open | 107 | 1 | 26.8 | 26.8 | +0.0 to +0.0 | 27.8 | 28.5 | -1.8 to +0.2 |
| Three majors, another road open | 108 | 0 | 20.5 | 20.5 | +0.0 to +0.0 | 28.9 | 28.0 | +0.1 to +2.0 |
| Four majors, only conquest can win | 24 | 0 | 0.0 | 0.0 | +0.0 to +0.0 | 0.0 | 0.3 | -0.7 to +0.0 |
| Six majors, only conquest can win | 36 | 0 | 0.0 | 0.0 | +0.0 to +0.0 | 0.0 | 0.0 | +0.0 to +0.0 |
| Eight majors, only conquest can win | 12 | 0 | 0.0 | 0.0 | none | 0.0 | 0.0 | +0.0 to +0.0 |
| Recorded duels of Civilization VI | 46 | 27 | 4.0 | 2.1 | +0.9 to +3.5 | 40.9 | 41.7 | -2.2 to +0.5 |

Not carried past the games they were made on. With another road open a duel
reads no closer by the fit of duels (the soonest clock 27.8 to 28.5): nobody
conquers there, and the forecaster's conquest clock is seldom the soonest
on the table. At three majors with another road open the winner's own clock
does not move: none of those games ended by conquest, and a size of table
is fitted on its conquests. Where only conquest can win at four majors and
more the soonest clock is further out by it: the table is not taken, and a
clock made on duels that are says it will be. The recorded duels of
Civilization VI, 27 of 46 of them ended by conquest, read closer for the seat
that wins (4.0 to 2.1) and no closer on the soonest clock (40.9 to 41.7), the two
together -1.0 to +3.7: the game's own rival does not conquer as the engine's
agents do, and a mirror keeps the forecaster on the road.

**A setup of the player's own.** Duels only conquest can win with one thing
set by the player, forty-five games a value and 135 where the first
forty-five left a value in doubt, read by the fit of duels, each without
its fifth, where the forecaster has a conquest clock. A value is closer by
the rule above, and the fit speaks for a setting as far as every value on
the way was closer:

| Duels only conquest can win, one thing set, each read without its fifth | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| Starts 1 era later | 45 | 23 | 31.4 | 18.5 | +9.4 to +17.0 | 36.1 | 32.7 | +1.5 to +5.5 | yes |
| Starts 2 eras later | 45 | 23 | 29.5 | 13.8 | +11.7 to +19.7 | 31.9 | 28.3 | +1.9 to +5.5 | yes |
| Starts 3 eras later | 45 | 27 | 31.4 | 17.4 | +8.5 to +19.2 | 41.1 | 39.3 | +0.3 to +3.4 | yes |
| Starts 4 eras later | 45 | 25 | 29.0 | 20.8 | +3.6 to +13.0 | 34.5 | 34.3 | -1.5 to +1.9 | yes |
| Starts 5 eras later | 45 | 24 | 29.8 | 15.7 | +8.6 to +19.7 | 30.8 | 28.7 | +0.2 to +3.9 | yes |
| Starts 6 eras later | 45 | 31 | 27.3 | 17.1 | +6.3 to +14.5 | 40.6 | 39.3 | -0.1 to +2.7 | yes |
| Starts 7 eras later | 135 | 68 | 32.2 | 17.3 | +11.8 to +18.2 | 35.1 | 35.2 | -1.2 to +0.9 | yes |
| Starts 8 eras later | 135 | 51 | 32.5 | 17.1 | +10.9 to +20.2 | 25.7 | 27.6 | -2.9 to -0.9 | no |
| Turn limit 1 tenth short | 45 | 22 | 30.3 | 20.9 | +1.1 to +17.9 | 22.7 | 20.4 | +0.4 to +4.2 | yes |
| Turn limit 2 tenths short | 45 | 19 | 23.1 | 12.8 | +4.2 to +17.3 | 14.9 | 11.4 | +2.3 to +4.9 | yes |
| Turn limit 3 tenths short | 45 | 9 | 22.6 | 18.5 | none | 7.9 | 4.6 | +1.9 to +4.8 | yes |
| Turn limit 4 tenths short | 45 | 0 | none | none | none | 1.8 | 0.1 | +0.9 to +2.7 | yes |
| Turn limit 5 tenths short | 45 | 0 | none | none | none | 0.7 | 0.0 | +0.3 to +1.1 | yes |
| Turn limit 6 tenths short | 45 | 1 | none | none | none | 0.1 | 0.0 | +0.0 to +0.3 | yes |
| Turn limit 7 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Turn limit 8 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Turn limit 9 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Map 1 size larger | 45 | 19 | 26.4 | 18.5 | +4.9 to +11.0 | 21.6 | 18.7 | +1.4 to +4.4 | yes |
| Map 2 sizes larger | 135 | 36 | 27.2 | 15.5 | +9.3 to +14.2 | 16.2 | 12.3 | +3.0 to +4.7 | yes |
| Map 3 sizes larger | 135 | 27 | 25.2 | 18.7 | +3.0 to +9.7 | 12.4 | 8.7 | +2.7 to +4.7 | yes |
| The Mercy Rule | 45 | 17 | 31.5 | 18.9 | +6.9 to +19.2 | 39.6 | 36.2 | +1.9 to +4.9 | yes |

Carried to a start up to 7 eras later, to a turn limit up to 6 tenths short, to a map up to 3 sizes larger (every value played), and under the Mercy Rule. With the limit cut further every game runs to it and both clocks, held to it, read it to the turn: nothing is left to be closer.

A start past that keeps the forecaster on the measure (eight eras late, 135 games: the seat that wins 32.5 to 17.1, the soonest clock 25.7 to 27.6 (-2.9 to -0.9)): the seat that wins reads closer by the fit there too, and the table's soonest clock further out by the whole interval, which the rule does not allow. A late start is a short game, and a fitted clock given to the seat that will not conquer is early more often in one.

The fit as first shipped was made on the duels as dealt alone and read
these games unseen. It was carried to a map one size larger and no
further: on a map two or three sizes larger it read the soonest clock no
closer than the forecaster. Made on the games with a setup as well, the
setup among its readings, it reads the duels as dealt as it did (the seat
that wins 37.4 turns out without them and 36.4 with, the soonest clock 89.4
both ways, both at a weight of 0.05) and the larger maps closer.

**Several set at once**, each no further than the fit is carried to it
alone. First every value beside something else, on the games of every
combination that set it so, by the same rule:

| Duels only conquest can win, several things set | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| Starts 1 era later, beside something else | 105 | 26 | 30.8 | 16.3 | +9.8 to +19.5 | 27.0 | 22.4 | +3.4 to +5.7 | yes |
| Starts 2 eras later, beside something else | 135 | 35 | 26.2 | 18.4 | +3.5 to +11.5 | 21.6 | 18.9 | +1.7 to +3.7 | yes |
| Starts 3 eras later, beside something else | 105 | 19 | 29.8 | 13.8 | +11.6 to +20.9 | 27.3 | 25.4 | +0.8 to +2.8 | yes |
| Starts 4 eras later, beside something else | 135 | 26 | 22.4 | 14.5 | +3.8 to +12.3 | 22.5 | 20.8 | +1.1 to +2.4 | yes |
| Starts 5 eras later, beside something else | 105 | 8 | 26.5 | 15.6 | none | 22.7 | 21.7 | +0.3 to +1.8 | yes |
| Starts 6 eras later, beside something else | 165 | 20 | 24.2 | 15.9 | +4.2 to +13.2 | 17.7 | 16.8 | +0.2 to +1.5 | yes |
| Starts 7 eras later, beside something else | 45 | 14 | 26.7 | 18.3 | +4.2 to +12.6 | 27.9 | 27.7 | -1.4 to +1.7 | yes |
| Turn limit 1 tenth short, beside something else | 105 | 25 | 30.4 | 16.8 | +8.4 to +19.5 | 22.2 | 18.0 | +3.1 to +5.4 | yes |
| Turn limit 2 tenths short, beside something else | 150 | 29 | 22.9 | 18.2 | -0.0 to +8.8 | 12.4 | 10.1 | +1.6 to +3.1 | yes |
| Turn limit 3 tenths short, beside something else | 195 | 31 | 17.2 | 10.7 | +3.8 to +9.5 | 9.2 | 8.2 | +0.6 to +1.4 | yes |
| Turn limit 4 tenths short, beside something else | 105 | 1 | 0.0 | 0.0 | none | 3.7 | 3.4 | +0.1 to +0.6 | yes |
| Turn limit 5 tenths short, beside something else | 105 | 0 | none | none | none | 3.2 | 2.9 | +0.1 to +0.5 | yes |
| Turn limit 6 tenths short, beside something else | 105 | 0 | none | none | none | 1.8 | 1.8 | -0.0 to +0.1 | yes |
| Map 1 size larger, beside something else | 630 | 96 | 26.7 | 16.1 | +8.4 to +12.8 | 18.7 | 16.8 | +1.5 to +2.3 | yes |
| Map 2 sizes larger, beside something else | 60 | 5 | 21.5 | 10.7 | none | 16.1 | 14.4 | +0.1 to +3.3 | yes |
| Map 3 sizes larger, beside something else | 60 | 2 | 24.0 | 12.9 | none | 10.2 | 7.9 | +1.2 to +3.5 | yes |
| The Mercy Rule, beside something else | 690 | 70 | 29.0 | 17.7 | +8.1 to +14.7 | 25.1 | 23.0 | +1.8 to +2.5 | yes |

Beside others each thing is carried as far as it is alone.

Then every combination of the four kinds, each thing no further than that:

| Duels only conquest can win, several things set | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| A larger map, the Mercy Rule | 75 | 5 | 29.2 | 14.3 | none | 28.3 | 25.0 | +2.1 to +4.5 | yes |
| A larger map, a shorter turn limit | 120 | 11 | 19.5 | 11.5 | none | 4.8 | 3.1 | +1.0 to +2.6 | yes |
| A larger map, a later start | 135 | 49 | 28.3 | 15.2 | +10.7 to +15.5 | 23.7 | 21.6 | +1.0 to +3.1 | yes |
| The Mercy Rule, a shorter turn limit | 90 | 7 | 24.3 | 16.5 | none | 12.1 | 10.1 | +1.2 to +2.7 | yes |
| The Mercy Rule, a later start | 105 | 24 | 30.1 | 19.2 | +5.4 to +16.9 | 49.9 | 47.2 | +1.9 to +3.5 | yes |
| A shorter turn limit, a later start | 120 | 34 | 21.9 | 14.1 | +4.5 to +11.5 | 10.8 | 8.9 | +1.2 to +2.7 | yes |
| A larger map, the Mercy Rule, a shorter turn limit | 90 | 6 | 23.2 | 16.2 | none | 8.3 | 7.4 | +0.3 to +1.5 | yes |
| A larger map, the Mercy Rule, a later start | 90 | 13 | 28.9 | 18.9 | +2.1 to +17.2 | 37.8 | 35.4 | +1.3 to +3.5 | yes |
| A larger map, a shorter turn limit, a later start | 105 | 13 | 22.5 | 18.4 | none | 5.6 | 4.1 | +0.5 to +2.5 | yes |
| The Mercy Rule, a shorter turn limit, a later start | 105 | 9 | 35.1 | 17.9 | none | 21.5 | 19.3 | +1.1 to +3.3 | yes |
| A larger map, the Mercy Rule, a shorter turn limit, a later start | 135 | 6 | 26.8 | 15.2 | none | 11.5 | 10.1 | +0.7 to +2.1 | yes |

Every combination reads closer: the fit speaks for all four at once.

**Three majors with a setup of the player's own**, 1,785 games, forty-five
a value with one thing set, by the fit of three, which is made on them too
and reads each without its fifth:

| Three majors only conquest can win, one thing set, each read without its fifth | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| Starts 1 era later | 45 | 6 | 25.3 | 21.8 | none | 6.5 | 7.6 | -2.5 to +0.3 | yes |
| Starts 2 eras later | 45 | 10 | 32.6 | 20.6 | +4.4 to +21.4 | 9.7 | 8.3 | +0.2 to +2.6 | yes |
| Starts 3 eras later | 45 | 14 | 33.4 | 21.4 | +5.6 to +18.9 | 14.0 | 14.8 | -3.0 to +1.4 | yes |
| Starts 4 eras later | 45 | 13 | 26.7 | 15.8 | +5.7 to +16.9 | 11.1 | 11.4 | -1.9 to +1.4 | yes |
| Starts 5 eras later | 45 | 9 | 39.1 | 24.5 | none | 9.2 | 9.3 | -1.3 to +1.1 | yes |
| Starts 6 eras later | 45 | 15 | 29.0 | 20.9 | +3.4 to +13.1 | 13.3 | 13.4 | -1.3 to +1.1 | yes |
| Starts 7 eras later | 45 | 8 | 36.4 | 13.2 | none | 10.1 | 10.7 | -2.3 to +1.1 | yes |
| Starts 8 eras later | 135 | 7 | 25.1 | 18.5 | none | 3.7 | 5.0 | -2.0 to -0.6 | no |
| Turn limit 1 tenth short | 45 | 6 | 21.0 | 14.2 | none | 3.0 | 2.9 | -0.3 to +0.5 | yes |
| Turn limit 2 tenths short | 45 | 2 | 6.9 | 6.6 | none | 0.4 | 0.3 | +0.0 to +0.1 | yes |
| Turn limit 3 tenths short | 45 | 0 | none | none | none | 0.0 | 0.1 | -0.2 to +0.0 | no |
| Turn limit 4 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Turn limit 5 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Turn limit 6 tenths short | 45 | 0 | none | none | none | 0.0 | 0.0 | +0.0 to +0.0 | no |
| Map 1 size larger | 135 | 10 | 28.6 | 25.9 | none | 3.5 | 3.1 | +0.0 to +0.7 | yes |
| Map 2 sizes larger | 45 | 4 | 21.2 | 18.5 | none | 2.5 | 2.2 | +0.1 to +0.7 | yes |
| Map 3 sizes larger | 45 | 0 | none | none | none | 0.1 | 0.0 | +0.0 to +0.1 | yes |
| The Mercy Rule | 45 | 0 | none | none | none | 39.9 | 39.8 | -0.5 to +0.9 | yes |

The fit of three is carried to a start up to seven eras later, a turn
limit up to two tenths short, a map up to three sizes larger and the Mercy
Rule, each alone; not to a start eight eras later (3.7 to 5.0 on the
soonest clock: the soonest clock reads further out by the whole interval)
and a turn limit three tenths short (0.0 to 0.1 on the soonest clock: the
two means together read no closer). A value is carried as far as every
value before it is, as at a table of two.

| Three majors only conquest can win, several things set, each no further than the fit is carried to it alone | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| Starts 1 era later, beside something else | 255 | 17 | 28.7 | 20.0 | +3.5 to +15.4 | 8.6 | 8.0 | +0.3 to +0.9 | yes |
| Starts 2 eras later, beside something else | 75 | 12 | 26.6 | 21.6 | -2.1 to +12.9 | 5.2 | 4.6 | -0.0 to +1.2 | yes |
| Starts 3 eras later, beside something else | 45 | 13 | 34.3 | 17.8 | +9.3 to +24.1 | 10.1 | 8.5 | +0.5 to +2.7 | yes |
| Starts 4 eras later, beside something else | 45 | 9 | 26.1 | 14.9 | none | 5.7 | 5.5 | -1.0 to +1.1 | yes |
| Starts 5 eras later, beside something else | 45 | 13 | 24.4 | 14.0 | +5.2 to +16.7 | 7.3 | 6.5 | +0.1 to +1.6 | yes |
| Starts 6 eras later, beside something else | 45 | 10 | 34.2 | 20.0 | +7.5 to +22.9 | 8.7 | 8.6 | -1.1 to +1.4 | yes |
| Starts 7 eras later, beside something else | 45 | 5 | 31.7 | 21.6 | none | 3.7 | 3.8 | -1.0 to +0.8 | yes |
| Turn limit 1 tenth short, beside something else | 450 | 62 | 27.4 | 16.7 | +7.6 to +14.2 | 7.9 | 7.6 | +0.1 to +0.6 | yes |
| Turn limit 2 tenths short, beside something else | 180 | 16 | 28.4 | 18.7 | +6.0 to +14.2 | 5.8 | 5.5 | +0.0 to +0.4 | yes |
| Map 1 size larger, beside something else | 240 | 13 | 31.6 | 25.9 | -2.0 to +15.2 | 8.4 | 8.1 | +0.1 to +0.6 | yes |
| Map 2 sizes larger, beside something else | 60 | 4 | 21.6 | 18.4 | none | 2.3 | 1.7 | +0.3 to +1.1 | yes |
| Map 3 sizes larger, beside something else | 60 | 0 | none | none | none | 0.6 | 0.2 | +0.1 to +0.8 | yes |
| The Mercy Rule, beside something else | 180 | 0 | none | none | none | 23.1 | 23.1 | -0.3 to +0.3 | yes |

Beside something else the fit of three reads a start up to seven eras
later, a turn limit up to two tenths short, a map up to three sizes larger
and the Mercy Rule closer.

| Three majors only conquest can win, by what is set together | Games | Ended by conquest | Winner's own clock: as shown | with the fitted conquest clock | 95% taken off | Soonest clock: as shown | with it | 95% taken off | Closer |
|---|---|---|---|---|---|---|---|---|---|
| A larger map, the Mercy Rule | 15 | 0 | none | none | none | 37.6 | 37.9 | -0.8 to +0.0 | no |
| A larger map, a shorter turn limit | 120 | 7 | 18.7 | 16.5 | none | 1.1 | 1.0 | -0.0 to +0.2 | yes |
| A larger map, a later start | 120 | 8 | 34.6 | 31.3 | none | 4.2 | 3.1 | +0.6 to +1.5 | yes |
| The Mercy Rule, a shorter turn limit | 90 | 0 | none | none | none | 18.8 | 18.7 | -0.0 to +0.3 | yes |
| The Mercy Rule, a later start | 15 | 0 | none | none | none | 41.9 | 42.5 | -3.2 to +2.2 | no |
| A shorter turn limit, a later start | 315 | 69 | 28.1 | 17.1 | +8.1 to +14.1 | 6.7 | 6.1 | +0.2 to +0.9 | yes |
| A larger map, the Mercy Rule, a shorter turn limit | 15 | 0 | none | none | none | 19.1 | 18.7 | +0.0 to +1.2 | no |
| A larger map, the Mercy Rule, a later start | 15 | 0 | none | none | none | 32.8 | 32.8 | -1.3 to +1.2 | no |
| A larger map, a shorter turn limit, a later start | 60 | 2 | 41.9 | 18.0 | none | 1.5 | 1.5 | -0.5 to +0.5 | yes |
| The Mercy Rule, a shorter turn limit, a later start | 15 | 0 | none | none | none | 20.0 | 20.4 | -1.5 to +0.3 | no |
| A larger map, the Mercy Rule, a shorter turn limit, a later start | 15 | 0 | none | none | none | 12.5 | 12.1 | +0.0 to +1.0 | no |

The pairs say which kinds the fit of three speaks for beside one another:
kinds whose every pair read closer, and of such sets the one whose pairs
hold the most games. Here that is a larger map with a shorter turn limit
(120 games), a larger map with a later start (120 games) and a shorter
turn limit with a later start (315 games). Kept apart: a larger map with
the Mercy Rule (15 games, fewer than the forty the rule asks); the Mercy
Rule with a shorter turn limit (90 games, closer); the Mercy Rule with a
later start (15 games, fewer than the forty the rule asks). A pair that
reads closer among those shares a kind with a pair that does not, and of
the two sets the one with the more games is kept. The fit of three speaks
for three at once, each as far as it is carried beside others. There is no
further kind among them to set. The rule before spoke for as many at once
as every combination played read closer, so a pair with too few games held
back every other pair, a later start with a shorter limit among them. The
pairs and the three with a larger map were then played to sixty games
each. The duels, where every pair reads closer, are read as they were.

Nor is there anything to take away where another road is open. The
forecaster's own conquest clock is on 1.0% of seat readings in those 3,922
games, and with no conquest clock at all the table reads the same: the
soonest clock 13.53 turns out with it and 13.53 without (95% of what taking
it away takes off: -0.01 to +0.04), the winner's own 12.77 either way.

**The engine against the record.** The record keeps rows of readings with
the turns its model answers for each fit of conquests (`checks`), and the
engine's tests hold its arithmetic to them. The tables each fit is
published at, how far it is carried to a setup and whether it speaks under
the Mercy Rule are read from the record by the same tests, at a table of
two and at a table of three
(`a_table_of_three_only_conquest_can_win_is_read_by_a_fit_of_its_own`). So
are the list of turn limits a mirrored game is read with
(`a_mirrored_games_own_turn_limit_is_read_as_the_record_carries_it`) and
the tables the mirror's fit is published at, the ones their own few games
carry among them (`the_tables_published_to_are_the_records`).

**A build against its record.** Each time the reach of a fit moved, a
build of main was played against the record it was built from. The build
at `0ae116d145`, the commit that carries the fit of three to every
difficulty, a larger map and three things at once, played 97 games only
conquest can win (seeds 20270116000000 on): three majors as dealt, at
Chieftain, at Immortal and at Chieftain at Quick speed, on a map one, two
and three sizes larger, with a start eight eras late, a limit three tenths
short, the Mercy Rule, each pair of a later start, a shorter limit and a
larger map, the three together, a shorter limit under the Mercy Rule, a
later start on a map two sizes larger, and duels as dealt and with three
things set. It shows 306 fitted conquest clocks, each the record's
arithmetic on the build's own readings to 0.005 of a turn, 219 of them at
a table of three in the kinds the fit of three is carried to; the
forecaster's own 17 times where the record keeps it (a start eight eras
late, a shorter limit under the Mercy Rule, a later start on a map two
sizes larger); 1,548 clocks held to the game's last turn; none wrong. At
Immortal, which no build read by the fit of three before, it shows 22
fitted clocks in eight games; with a later start, a shorter limit and a
larger map together, 15 in six.

The build before it, at `bef6c7c0d7`, played 90 games of the kinds that
commit carried (seeds 20270115000000 on): 328 fitted conquest clocks to
0.005 of a turn, the forecaster's own 27 times, 1,227 held to the last
turn, none wrong.

Both builds replayed the same 38 recorded games of Civilization VI, every
recorded Immortal and Emperor game at six majors among them, and show the
same: 12,280 fitted readings are the record's arithmetic to 0.005 of a
turn, with 7,363 fitted clocks shown, 421 of the forecaster's and 1,279
held to the last turn, none wrong. The nine Immortal games as recorded
show the mirror's fit (2,691 clocks) where they showed the forecaster's,
and so do the five with a turn limit of their own that the fit reads
(2,235); the three cut at turn 120 are held to that turn, and Emperor and
the mirrored duels show the forecaster's as the record says.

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

### Early in a game: the table's usual end

For its first fifty turns a game's readings say little that its table does
not. A stock game of the engine's own usually ends near turn 170, and on 500
stock games no fit was made on (the 200 and the 300 of the section above) a
clock that knows only that reads the end of the game nearer than the fit's
soonest clock does until turn fifty:

| 500 stock games no fit saw | Winner's own clock | Soonest clock | Turns 0 to 50 | 50 to 100 | 100 to 150 | 150 to 200 |
|---|---|---|---|---|---|---|
| The forecaster | 25.33 | 18.53 | 15.08 | 20.48 | 23.32 | 12.11 |
| The table's usual end alone |  | 13.95 | 14.40 | 14.40 | 14.19 | 12.06 |
| The fit | 11.58 | 12.49 | 14.87 | 13.81 | 12.08 | 6.93 |
| The fit, a sooner clock drawn toward the usual end | 11.58 | 12.29 | 14.34 | 13.68 | 12.03 | 6.93 |

The usual end is a line on the log of the turn a game ended on, in the
speed's turn limit, the majors dealt and the difficulty's rung, each as far
as it is from the stock table's, their squares and products, and whether a
Diplomatic or a Religious victory is switched off. It was made on the fit's
own 3,922 games and puts a stock game's end on turn 170.1. Read by weights
made without its games, a table is 13.2 turns from its games' ends at the stock
table (the mean of the table's other games: 13.0), 12.1 (11.6) at the four other
tables of forty games and more, and 14.7 (13.7) at the 195 tables of fewer,
at the stock speed.

Five ways of putting it to use, on the 500. The first three draw a clock
toward what the usual end leaves, on the scale the clocks are fitted on, the
fitted clock keeping half the weight at the first turn and all of it once
eight tenths of the usual end have gone by; the last two are lines made on
half the games and read on the other half, both halves given:

| | Winner's own clock | Soonest clock | Clocks of the seats that did not win, run out before the game ended |
|---|---|---|---|
| The fit | 11.6 | 12.5 | 10.3% |
| Every clock drawn toward the usual end | 10.5 | 12.3 | 16.2% |
| Every clock of a table moved by what draws its soonest | 11.4 | 12.3 | 11.1% |
| Only a clock sooner than the usual end drawn toward it | 11.6 | 12.3 | 10.2% |
| The soonest clock read through a line of the turn and the usual end, every clock of the table moved with it | 12.8 and 14.6 (the fit: 11.3 and 11.8) | 11.9 and 11.7 (12.7 and 12.2) | 8.3% and 5.8% (11.2% and 9.3%) |
| Each road's clock read again through a line that knows the phase, fitted as the clocks are | 12.3 and 14.5 | 12.4 and 11.8 | 8.5% and 6.9% |

The soonest clock of a table is the least of several uncertain clocks, and so
it reads short: by 3.8 turns at the median, 4.2 in the first fifty turns and 5.4
between the hundredth and the hundred and fiftieth. The winner's own clock
does not (Science +0.1, Diplomacy +0.6, Religion +4.2, Culture +8.1). Whatever lengthens
every clock mends the first and breaks the second, by one to three turns.
Drawing every clock in toward the usual end mends the winner's and puts the
clocks of the five seats that will not win before the game's end. Drawing
only a clock that reads sooner than the usual end touches neither, and is
the one of the five that was taken further.

**How far.** Twenty draws were tried on the 500 (the fitted clock keeping
none, a quarter, a half or three quarters of the weight at the first turn,
and all of it by four tenths to twelve tenths of the usual end), and the one
kept is the one closest by the soonest clock among those that leave the
winner's own no further: a half, and eight tenths. The soonest clock goes
from 12.49 to 12.29 (0.14 to 0.25 taken off, 95% over games), from 14.87 to 14.34
in the first fifty turns; the winner's own stays at 11.58.

**Where.** Judged on 726 games nothing was chosen on: the other tables of
the same two days and 510 played for this, at nine setups as dealt. A speed
would be published at where its games read no further on either clock and
closer on one, the soonest by more than chance:

| Turn limit | Games nothing was chosen on | Winner's own clock: the fit | drawn | 95% taken off | Soonest clock: the fit | drawn | 95% taken off |
|---|---|---|---|---|---|---|---|
| 250 | 521 | 13.07 | 13.12 | -0.10 to -0.00 | 9.83 | 9.81 | -0.06 to +0.09 |
| 330 | 24 | 19.02 | 19.00 | -0.44 to +0.40 | 16.66 | 16.45 | -0.39 to +0.76 |
| 500 | 81 | 24.93 | 25.07 | -0.39 to +0.07 | 23.70 | 23.57 | -0.14 to +0.36 |
| 750 | 60 | 33.01 | 32.93 | -0.30 to +0.48 | 26.15 | 25.85 | -0.13 to +0.75 |
| 1500 | 40 | 57.13 | 58.06 | -2.55 to +0.58 | 61.58 | 61.86 | -2.03 to +1.29 |

At none. At the stock speed it divides: the 341 games with every victory on
read 12.84 to 12.83 and 10.21 to 10.11 (0.04 to 0.16 taken off the soonest
clock), and the 180 with a Diplomatic or a Religious victory switched off
13.49 to 13.64 and 9.16 to 9.28. The usual end is why. The fit's own stock
games ended on turn 171 with every victory on, on 176 without a Diplomatic
victory and on 181 with neither, and the line puts a game with neither on
turn 187. The sixty played now with neither end on turn 170 and the sixty
without a Diplomatic victory on 169, as the stock games beside them do (171
and 168). What a table's games usually end on moves with the roster that
plays them, as the road they are won by does (the section above), and a turn
built into the engine from one day's games is a draw toward the wrong turn on
another's.

**Nothing was changed.** Where it holds, the draw is worth a tenth of a turn
on the soonest clock and nothing on the winner's own; where the usual end has
moved it costs more than that. The first fifty turns stay as the fit reads
them: half a turn further from the game's end than the table alone, and two
tenths closer than the forecaster.

**The 510 games, unseen.** Played by the build of the table as it ships, and
read by the fit of the engine's own games, which saw none of them:

| Set up as dealt | Games | Mean end | Winner's own clock: forecaster | the fit | 95% taken off | Soonest clock: forecaster | the fit | 95% taken off |
|---|---|---|---|---|---|---|---|---|
| The stock table | 60 | 171 | 38.8 | 13.1 | +17.8 to +34.2 | 18.4 | 8.4 | +8.3 to +11.6 |
| The stock table again | 45 | 168 | 35.9 | 13.7 | +14.2 to +30.9 | 20.7 | 9.8 | +8.8 to +13.3 |
| Four majors | 60 | 158 | 29.6 | 11.0 | +13.8 to +24.3 | 29.6 | 13.5 | +11.5 to +21.0 |
| Eight majors | 60 | 177 | 27.2 | 16.0 | +6.5 to +16.2 | 13.2 | 8.7 | +3.7 to +5.1 |
| Deity | 60 | 120 | 28.1 | 11.0 | +12.7 to +22.8 | 22.1 | 7.0 | +12.7 to +17.5 |
| Standard speed | 45 | 295 | 47.7 | 25.1 | +14.9 to +31.5 | 52.0 | 21.5 | +22.7 to +38.0 |
| No Diplomatic victory | 60 | 169 | 28.9 | 14.1 | +9.3 to +22.9 | 23.0 | 9.9 | +10.9 to +15.5 |
| No Religious victory | 60 | 176 | 21.8 | 9.6 | +7.8 to +17.9 | 13.3 | 7.0 | +5.0 to +7.6 |
| Neither | 60 | 170 | 22.6 | 16.9 | -0.8 to +18.5 | 23.5 | 10.7 | +11.0 to +14.6 |

Every group reads closer on both clocks; with neither victory on, where
Culture won 51 of the 60, the winner's own clock is closer by less than the
games' spread allows for chance.

## What was decided

- **Mirrored Prince games at six majors read by the played table**
  (`MIRROR_BORROWED_TABLES`), by a rule the record carries and tests work
  again. Today's live games at Prince show fitted clocks where they showed
  the forecaster's.
- **The mirror's own fit made again** on 85 Deity games with a board to read,
  and again on 89 with the four of the night after.
- **Mirrored Prince read through lines of its own.** The lent table's clock
  for Religion and for Diplomacy goes through a line made on the table's own
  twenty-one games: 19.2 to 17.5 for the seat that wins and 16.8 to 14.1 for
  the soonest clock, each game read through lines made without it.
- **The fit published for a map one size smaller or up to two larger, a
  start in the Classical Era, and a turn limit past the speed's own**, in the
  engine's own games, alone or together.
- **The fit published under the Mercy Rule and for a game of teams.**
- **A third fit, with the setup among its readings, for a setup of the
  player's own:** a start in any era, teams, two victory types needed (each
  road behind a seat's soonest waiting 25 turns), a map one size smaller or
  up to two larger, a turn limit past the speed's own or up to three tenths
  short of it, any of them at once up to all five, at every table the fit of
  the engine's own games is published at. It was made again once games of
  several at once at other tables showed the first one reading them no closer
  than the forecaster, and again with games of a shorter turn limit.
- **A turn limit up to three tenths short of the speed's own is read by the
  fits**: alone by the fit of the engine's own games (the seat that wins
  9 to 19 turns closer on 240 games), with other things set by the fit that
  reads the setup. Four tenths short and more a game ends on its limit and
  keeps the forecaster, whose clocks are held to the limit.
- **Two things that read no closer together are kept apart**, whatever each
  does alone: a shorter turn limit with two victory types needed, 38 of 45
  games of which ended on the limit.
- **A longer turn limit and teams stay carried at any value.** Games with a
  limit up to four times the speed's own, and with teams of unequal size,
  which the fit was made on none of, read closer by it on every measure.
- **A live rival met and not found has a Science clock**, read from the
  figures the game reports of it (`science_unseen`), at the tables the
  mirror's fit is published at: 250 readings of a seat that went on to win
  that had no clock are 7.9 turns out, and the table's soonest clock is 0.3
  to 1.3 turns closer on 90 games.
- **A live rival not met has a Science clock**, read from the turn and the
  table (`science_unmet`), at the tables the mirror's fit is published at:
  the seat that wins has a clock on 93% of its readings where it had one on
  64%, and the table's soonest clock is 0.2 to 1.1 turns closer on 90
  games, 2.0 in the first fifty turns. Regimes that fill a road in are judged
  in order, each with the earlier ones in place.
- **An interval over few games is drawn more often, and mirrored games are
  read in the order of their names.** A verdict that hangs on the sign of an
  interval's end (the lent Prince table's) turned with the order its games
  were replayed in, on 2,000 draws; it does not on 180,000.
- **No published clock runs past the game's last turn, and the Score clock
  is the top score's** (`last_turn::hold`), whichever fit or the forecaster
  gave the clock. On the readings that had a clock, the seat that wins reads
  3.4 turns closer with a turn limit three tenths short (16.1 to 12.7), 6.9
  at four tenths (8.1 to 1.2), 1.6 wherever the forecaster is shown in a game
  set up as dealt, and a tenth of a turn by the fit there. In the 376 games
  the limit ended, the seat it crowned has the Score clock on 58% of its
  readings where it had it on 33%; a rival crowned in a recorded game of
  Civilization VI, which had none on any turn, on 43%.
- **A road is held against the forecaster on its own** before a fit's sizes
  are judged, so that a road newly eligible and badly fitted is left alone
  and does not take the fit's tables with it. Mirrored Religion reached
  twenty wins and was left this way.
- **Kept on the forecaster, each on its measurement:**
  - *Mirrored Culture.* Thirty fitted Culture clocks each read the Deity
    table's soonest clock and its winner's own further out by the whole
    interval; at Emperor and Immortal the best of them gains nothing the
    mirror's fit without a Culture clock does not.
  - *Mirrored Religion at Deity.* Twenty-four fitted clocks: twenty-two read
    the soonest clock further out by the whole interval, and the other two
    leave it within chance and read the seat that wins further out.
  - *Mirrored duels.* Twenty-eight fits made on them, alone and together
    with the engine's duels, leave the soonest clock where the forecaster
    has it, and the fit of conquests lent to them takes -1.0 to +3.7 turns off
    the two clocks together: not beyond chance.
  - *Mirrored Emperor.* Three games on record, and by the mirror's fit
    the seat that wins reads 9.3 to 11.1 and the soonest clock 13.6 to
    14.4: further out on both in two of the three. By the fit of the
    engine's own games twice as far out again.
  - *A turn limit four tenths or more short of the speed's own, and three or
    more victory types needed.* Both end on the turn limit, where the
    forecaster, held to it, calls the turn and has the soonest clock on the
    table within a turn.
  - *Domination with another road open, or at four majors and more.* 1 of
    3,922 games with another road open ended by conquest, and the table
    reads the same with no conquest clock at all; none of 72 games at four
    to eight majors that only conquest can win was taken.
  - *A conquest duel begun eight eras late.* The fit reads the seat that
    wins closer there and the table's soonest clock further out by the
    whole interval (eight eras late on 135 games, the soonest clock 25.7 to 27.6 (-2.9 to -0.9)).
  - *Three majors only conquest can win, with a setup the fit of three is
    not carried to.* Each by its own games, read by a fit made without their
    fifth: a start eight eras late (the seat that wins 25.1 to 18.5, the
    soonest clock 3.7 to 5.0 (-2.0 to -0.6)); a turn limit three tenths
    short or more (every game runs to its limit, where the forecaster's
    clock, held to it, reads the turn); the Mercy Rule beside something else
    (a kind is spoken for beside others where every pair of it reads closer:
    a larger map with the Mercy Rule, 15 games, fewer than the forty the
    rule asks; the Mercy Rule with a shorter turn limit, 90 games, closer;
    the Mercy Rule with a later start, 15 games, fewer than the forty the
    rule asks).
  - *Score.* The last turn's rule reads it (above).
- **Domination has a fitted clock where only conquest can win, at a table
  of two and at a table of three** (`Fit::Conquest`,
  `Fit::ConquestOfThree`): the kinds of game the roster's agents conquer in.
  It stands in for the forecaster's conquest clock where the forecaster has
  one; every other road of the game is read as before. Duels at every speed and every difficulty:
  the seat that wins 69.9 turns out by the forecaster and 39.5 by the fit,
  the soonest clock 112.2 and 86.3, on 614 games the weight was not chosen on.
  Three majors at every speed and every difficulty: 82.7 and 77.5 for the seat
  that wins, 50.2 and 42.6 for the soonest clock (closer by the whole interval),
  on 1038.
- **Each size of table is fitted by its own games, with a weight of its
  own.** What a seat that did not conquer counts for is chosen on a fifth of
  the size's games set aside, by the loss every other road's weight was
  chosen by and the one-standard-error rule: 0.1 at two seats, 0.2 at
  three. The fit is kept on the other games: the two headline means
  together closer by the whole interval, neither further out by the whole
  interval. Three majors, left to the forecaster by the study before on 177
  games and the duels' weight, are carried on 1,302.
- **A fit of conquests is made on the games with a setup of the player's
  own as well, the setup among its readings,** and speaks for a duel so set
  up as far as duels played so read closer by it, each read without its
  fifth: a start up to seven eras later, a turn limit up to six tenths short, a map up to three sizes larger and the Mercy Rule, and all four together. At three majors: a start up to seven eras later, a turn limit up to two tenths short, a map up to three sizes larger and the Mercy Rule, and three at once of a start up to seven eras later, a turn limit up to two tenths short and a map up to three sizes larger.
- **A recorded game's own turn limit is read by the mirror's fit** at the
  tables that fit is published at, where the limit is one the fit of the
  engine's own games reads alone (`MIRROR_OWN_LIMITS`): on the 6 recorded
  games with such a limit the seat that wins reads 20.9 turns out by the
  forecaster and 8.4 by the fit, the soonest clock 24.4 and 15.7.
- **The mirror's fit is published at six majors, Immortal, by that
  table's own games** (`mirror_small`). Forty games carry a table; a table
  with fewer is published to when every recorded game the fit would read
  there reads closer by the rule a fit of conquests is kept by, on ten
  games at least. Immortal's 14: the seat that wins 18.7 turns out by the
  forecaster and 13.2 by the fit, the soonest clock 20.6 and 15.2 (closer in
  10 games, further in 4), the two together +0.3 to +22.0 turns closer.
- **The played table is not refitted.** Its level cannot be moved, the day of its games does not matter at equal size, and the day's own games added to it change the day's readings by less than a tenth of a turn. A scheduled refit, or readings exported from the continuous self-play batch, would buy nothing the table does not have; both are dropped as ways to mend its age.
- **An early clock is not drawn toward the table's usual end.** In the
  first fifty turns the fit's soonest clock reads no closer than the turn a
  game at the table usually ends on. Drawing a sooner clock toward that turn
  takes a tenth of a turn off where every victory is on and adds as much
  where one is switched off, because the usual end moves with the roster:
  on 521 games at the stock speed that nothing was chosen on, the winner's
  own clock was 0.05 further and the soonest closer by no more than chance.
- **A build replaying today's live games shows what the record says:**
  28 games of Civilization VI played today, replayed through the mirror by a build of main at `d351e7f1e9` with this change, show 9,901 fitted clocks at Prince (the played record's arithmetic on the build's own readings to 0.005 of a turn) and 1,700 at Deity (the mirror's own), none wrong. Sixteen games that build played with a setup of the player's own show the fitted clock where the record carries the setup (a Classical start, a 400-turn limit, a map one size smaller, one and two larger) and the forecaster's where it does not (a Medieval start, a 150-turn limit, a map three sizes larger). Those runs had one setting each; several at once are held to the record by the engine's test.
- **What the deployed site shows** is read off its engine by
  `tools/victory_clock_fit/deployed.py`: at 12:50Z on the day both `/` (commit `ec8ebf05c0`) and `/test/` (`ff1509fa67`) carry the refitted table of the study before, all eleven of its model constants in the served engine. Earlier the same day `/` still carried the first study's table: the site is promoted every six hours.

Judgements, and what each rests on:

- The borrowed rule's fifteen games is a judgement: sixteen were on record
  when the table was first lent, twenty-one when its lines were made,
  twenty-two now. Through its lines the lent table clears zero by 0.09 of a
  turn on the winner's clock (18.3 against 24.9) and reads the soonest
  clock 14.5 against 28.4. A second fit that never saw those games says the
  same of the forecaster there: by the mirror's own fit the soonest clock
  reads closer in 20 of the 22 games (28.4 to 17.0), and the seat that wins
  in 7 against 1. Each refit holds the table to the rule again.
- A recorded game's own turn limit is read by the mirror's fit on 6 games
  that did not end on their limit. The limits themselves are carried by
  hundreds of the engine's games; the recorded six are held to showing no
  harm, and show the soonest clock +3.1 to +14.3 turns closer.
- A rival not met has a clock on Diplomacy and on Science alone, and its
  Science clock is the table's, the same for every rival not met: nothing
  of it is reported. With it one in five of the Science clocks of seats that
  did not win has run out by the end of the game, where one in seven had.
- In a game the limit ends, a road read as finishing inside the limit that
  does not is what is left: the table's soonest clock is 1.4 turns out by
  the fit over the 152 games with a shorter limit that ended on it. Reading
  such a road as the limit too was tried at three margins, and costs the
  games that end before their limit more than it gains.
- A value of a setup is carried in a fit of conquests when the two headline
  means together read closer on its games and neither reads further out by
  the whole 95% interval: a clock within a draw of games of the
  forecaster's on one mean does not keep a value out where the other mean
  is turns closer. The rule before asked the soonest clock to be closer at
  all, and a start four eras late then fell on eight tenths of a turn over
  forty-five games while the seat that wins read nine turns closer.
- A small mirrored table is published to on ten games at least. The ten is
  a judgement: an interval drawn over fewer games than that says little.
  Immortal has 14, and what the fit takes off them clears zero by
  0.3 of a turn at the low end of the interval and 10.8 turns on average; the
  games as dealt alone do not clear it, the ones with a turn limit of their
  own do. The fit is published there because its own games say so beyond
  chance and the tables on either side, Deity and Prince, say the same on
  more games. Each refit holds the table to the rule again.

## The games

- Mirrored: `~/civvis-score-tools/clock-fit-runs` on the machine that recorded
  them (`mbp-m5-max-128`), replayed by `odds_export --replay` of main at
  `4cb02872bd`.
  The nine recorded after the fits: the lane's runs from
  `civvis-20261224T002222Z` to `civvis-20261224T022943Z`.
  For the rival met and not found: all 390 kept games replayed by
  `odds_export --replay` of this change (382 replay, 191 of them with a
  board to read, 21 of those with a turn limit of their own): the mirror's
  fit is made again on the 170, two more than before (`civvis-20261224T024734Z`
  at Prince and `civvis-20261224T030320Z` at Deity).
- For the rival not met: all 414 kept games replayed by `odds_export --replay`
  of this change (406 replay; 191 of them have a board to read, the same 191
  as before: the 24 kept since are games none of our seats sat in). The
  build's check on seeds 20270105000000 to 20270105000301.
- Setups: seeds 20261227000000 to 20261227007059 (sixty games a setup at the
  stock table), 20261227100000 to 20261227106023 (other tables) and
  20261228100000 to 20261228107039 (several at once).
- The setup's other rules: seeds 20261229000000 to 20261229005059, the Mercy
  Rule's games and their stock twins both on 20261229003000 to 20261229003059.
- The fit that reads the setup: two victory types needed on 20261229002000
  to 20261229002059 (played again, with the turn each road was finished) and
  20261231200000 to 20261231200059; three on 20261229005000 to
  20261229005059, four and five on 20261230000000 and 20261230001000 (forty
  each); a start in eras 4 to 8 on 20261230014000 to 20261230018039; two or
  three things at once on 20261230100000 to 20261230103904, four or five on
  20261231100000 to 20261231101804; one thing at another table on
  20261230200000 to 20261230203104. The build's check: 20261231300000 to
  20261231301701, and 20261231000000 to 20261231001802 for the table as
  first fitted; 20261231400000 to 20261231401101 for four and five at once.
  Several at once at other tables: 20261231500000 to 20261231503504 and
  20261231600000 to 20261231603504, and the build's check of the fit made
  again on 20261231700000 to 20261231701102.
  Values the fit has no game of: 20261231800000 to 20261231808044.
- A turn limit cut short: seeds 20270101900000 to 20270101905019 (nothing
  else set), 20270102900000 to 20270102906044 (other things set as well, and
  limits of 190 and 160); the build's check on 20270103000000 to
  20270103001701.
- The game's last turn: no game played for it. The games of the fit that
  reads the setup, each dated as the standings date it; the build's check
  played the seeds 20270103000000 to 20270103001701 again and replayed the
  414 kept games (406 replay; 191 have a board to read).
- Early in a game: the draw chosen on the stock games of seeds
  20261224900000 to 20261224900199 and 20261225900000 to 20261225900299;
  judged on the other tables of those days (20261224950000 to 20261224953903,
  20261225950000 to 20261225951303) and on 20261231900000 to 20261231908044
  (nine groups, sixty or forty-five games each).
- Conquest: seeds 20261226000000 to 20261226011019.
- Duels only conquest can win: seeds 20270106000000 to 20270106005209 (Prince,
  King and Deity at Online speed, and 45 games at three majors beside them),
  20270107000000 to 20270107020011 (every difficulty, every speed, Continents,
  conquest and Score) and 20270108000000 to 20270108005011 (more at Settler,
  Immortal, Epic and Marathon).
- Three majors and conquest duels with a setup of the player's own: seeds
  20270110000000 to 20270110119014 (120 games at three majors; 945 duels
  with a later start, a shorter turn limit, a larger map or the Mercy Rule,
  each alone at every value; 1,005 with two to four of them together, every
  combination at seven depths of start and limit).
- More at three majors, and duels far from the dealt setup: seeds
  20270112000000 to 20270112004119 (450 games only conquest can win at three
  majors: Prince, Warlord and King), 20270113000000 to 20270113023014 (570
  duels: a map two or three sizes larger and a start seven or eight eras
  late, ninety more games each, and each beside a later start, a shorter
  limit, the Mercy Rule and all three), and 20270114000000 to
  20270114153029 (2460 games at three majors, forty-five a set, a thousand
  seeds apart: Settler, Chieftain, Emperor, Immortal, Deity, Quick speed, Standard speed, Epic speed and Marathon speed, eighteen things of the player's own one at a time (a start one to eight eras late, a turn limit one to six tenths short, a map one to three sizes larger, the Mercy Rule), and 555 games with several at once, fifteen or thirty a set: every combination of the four at their nearest values, two of the next, a shorter limit under the Mercy Rule to forty-five games at one tenth and at two, and a start one to seven eras late with a limit one or two tenths short, forty-five games a start; then 450 more of the kinds the fit of three was not carried to on forty-five games: 135 at Immortal, 135 at Chieftain, 90 with a start eight eras late and 90 on a map one size larger; and 120 with a map one size larger beside a later start, a shorter limit and both; and 120 with a map two and three sizes larger beside a later start and beside a shorter limit).
- The day's games: seeds 20261225900000 to 20261225900299 (stock) and 20261225950000 to 20261225951303 (fourteen other tables).
