# The speed timeline

> **Plain-English overview:** To build a stronger Civilization VI AI without
> giving it stat cheats, CIVVIS needs to test strategies across vast numbers of
> simulated games. This document explains how the
> [CIVVIS Performance](https://civvis.ai/charts/civvis-performance/) timeline
> measures how many times faster than a human game each simulation mode runs.
> Want to play against the resulting AI inside normal Civilization VI (no modded
> units or balance changes, 100% offline, not an LLM)? Subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)).

How many times faster than a person a game of Civilization VI gets played.
CIVVIS Performance shows it at the top of the page, over the computer control
chart and its tables of sums, under the title the project owner gave it on
2026-11-27, "Synthetic Data Speed and Scale Up" (from 2026-11-24 until then
"Civ Game Speedup - Synthetic Data Pipeline"): three figures, and under them
a line with five ways of playing one game, each standing at its multiplier,
drawn in rows (four from 2026-11-27, three with arrows between their stops
from 2026-12-10): [The rows](#the-rows) and [The three
figures](#the-three-figures). It stood on the home page, over the videos, until
later that day ("move the civvis performance timeline thing from home/ to the
civvis performance section. middle of the page or so"), and went to the top
of that page on 2026-11-27 ("move civ game speedup - synthetic data pipeline
up to the top of civvis.ai performance"). Among and past them stand four stops nothing has
played yet:
[The stops past what was measured](#the-stops-past-what-was-measured).
Left of CIVVIS self-play the games play many at once, and a time there is
amortized: [Amortized games](#amortized-games). Over the line and under it
are its two other scales, and each measured stop says what it is played on:
[Two scales, native and browser](#two-scales-native-and-browser).

The readings are `data/performance/speedup_timeline.json`. The page's figures
are worked out from them by `beta/speedup_timeline.py` when the site is
published. Nothing derived is committed.

## Two scales, native and browser

The project owner, 2026-11-27: "we can also have a time / game measure along
the top and a games / time measure along the bottom". The line's tenfolds
(1x, 10x, ... 10 million x, under the line) are drawn again over the track as
the time one game takes at that pace, and under it as the games that is in an
hour, a minute or a second: 1x is a game by hand, `5 h/game` and `0.2
games/h`; 1,000x is `18 s/game` and `3.3 games/min`; 10 million x is `1.8
ms/game` and `556 games/s` (`ticks`, `per_game` and `per_time`, from the hand
stop's time). The narrow layout is a list and has no scale.

The same day: "note that firaxis (native app) and civvis (browser)", "if
thats true", "if we have different speeds for browser and native speeds too we
should note that". A measured stop says under its figures what it is played
on, from the ledger's `runs`: `native app` for the two Civilization VI stops
(computer control and Firaxis self-play), `native` for CIVVIS self-play and
the parallel games, whose games are timed on the native `civvis` program, not
in a browser. The site's games run in the browser, on its WebAssembly build of
the same engine, and take longer there: the ledger's `browser` on CIVVIS
self-play is the measured ratio, and the line says `native · 59 s in the
browser`, the stop's reading times it.

The ratio was measured on 2026-11-27 with one game played both ways, through
the routes the site uses (`/new`, then `/step` ten turns at a time until it is
finished), six seats on 74x46 Continents at Online speed: a release build of
main (`civvis play --no-open --port N`) and the site's `civvis.wasm` from /test
in Node's V8, the engine Chrome runs it on, with nothing changed in the engine
between them. Seed 20261127 played the same game both ways (130 turns, a
culture win): 17.0 s native and 29.5 s in the browser's engine, 1.74 times as
long. Seed 31415 played 195 turns native in 43.6 s and 201 in the browser's
engine in 71.7 s (the two builds part ways in that game), 1.59 times as long a
turn. The ledger keeps 1.7. To measure it again, play the same seeds both ways
with a script that times `/new` and `/step` against the native server and
against `civvis.wasm` called through its `civvis_request` export, and put the
new ratio and how it was measured in `browser`.

The CIVVIS Performance page opens on the same readings as two tables, each
figure beside the sum that gives it. They are described under
[The tables on CIVVIS Performance](#the-tables-on-civvis-performance). A
third table there puts the same benchmarks on other processors:
[Processor by processor](#processor-by-processor). A fourth estimates what
renting the rest of the way to the goal would cost:
[The goals and the cloud's cost](#the-goals-and-the-clouds-cost). Under the
tables each stop is charted over time: [Each stop over time](#each-stop-over-time).

## The rows

The project owner, 2026-11-27: "we should split the synthetic data pipeline
up into a few rows. first row is today's software scale-up, second row is
hardware scale up, third row is additional optimizations (hyperscale can
start where hardwaer scale up ends and point left (Many OOMs). third row
should also have start from civvis self-play (which can be a range (6s-34s)
and point left to "Civ 6 computational irreducability). can have a range
here, with maybe 1-10x???? being the width. maybe actually add a top row for
firaxis (human player, CIVVIS->Firaxis..., Firaxis self play. the old first
row is now second row and can be CIVVIS. change name to synthetic data speed
and scale up".

That was four rows, and on 2026-12-10 the project owner rearranged them:
"in civvis performance, move civvis -> firaxis compute control down a level",
"hyperscale many oos up a level to hardware scale up", "branching from civ in
the second row we can have computional irreucablity", "computaionl
irerducibliity can be directly left of civvis self play. lets make the
estimate 3x. and a dashed line beacuse it is theoretical.", "parallel games
m5 max should be on hardware scale up row", "lest move the theoretical
1000000x line label up to the top firaxis row", and "for civvis row and
hardware scale up, we should have subrows of today on top and theoretical on
bottom. the dashed lines should cross from top row left to bottom row". Later
the same day he turned the parts over and had the rows drawn closer: "lets
put theoretical on top in the subrows and experimental on bottom. more compact
verically please. maybe pull 30% of the spacing".

The line is three rows, top to bottom, all on the one scale of multipliers,
right to left, and the CIVVIS and hardware rows are each in two parts: what
is only theoretical over what was played, experimental, the word the
processor table under the line has for a run. The ledger's `lanes` say which
entries stand in which row:

| Row | Part | What stands in it |
| --- | --- | --- |
| Firaxis | | Human Player (me) and Firaxis self-play: the real game. The 1,000,000x goal's words stand in this row; its place is a broken gold rule down every row. |
| CIVVIS | Theoretical | Civ 6 Computational Irreducibility, a guess three times past CIVVIS self-play. |
| | Experimental | CIVVIS → Firaxis computer control and CIVVIS self-play: one game on one core, CIVVIS playing. |
| Hardware scale-up | Theoretical | The M5 Max's theoretical most, Reasonable Local Hardware Scale-up Theoretical, and hyperscale. |
| | Experimental | Parallel games, M5 Max, all 18 cores: many games at once. |

A row has its `key`, its `name`, and the stops, projected stops and goals it
holds (`entries`). A row in two parts is two lanes of one `name`, each with
its `part` (`Theoretical`, `Experimental`); the second is drawn under the
first with a faint broken rule between them, the row's name over the first
part only and each part's name level with its own line. On the page a row's
name stands at the left and its
line runs between its entries in pieces (`rails`): solid between two stops
that were played, broken where either is a guess. A lane may still carry on
from a stop of another row (`after`), with a faint broken hand-off from that
stop's place; none does now, as the arrows join the rows. The tenfolds are
faint rules down every row, and the scale's marks stand once, under the last.
In the narrow layout each part is its row's and its part's names over its
list, and there are no arrows.

### The arrows

The project owner, 2026-12-10: "we should have an arrow from firaxis self play
to civvis self play labeled with the speedup (about 10x from the looks of
it)", "we should have an arrow from civvis self play to parall egam
ethourghput too", "solid line from civvis self play in civvis row to paralle
games m5 max in the hardwware row. dashed line from prallel games to m5 max
theoretical max", and "dashed line from parallel games to reasonable local
hardware...".

The ledger's `arrows` each join two entries, the slower first (`from`, `to`),
and `speedup_timeline.arrows` gives each its places (`start`, `end`), the row
it ends in (`lane`) and how many times faster the second is (`times`):

| From | To | Drawn |
| --- | --- | --- |
| Firaxis self-play | CIVVIS self-play | Solid gold, down from Firaxis self-play into the CIVVIS row and along it, with its figure. It is the gap explained under the line, and its figure is a link there. |
| CIVVIS self-play | Civ 6 Computational Irreducibility | Broken gold, slanting from experimental up to theoretical. A guess: its figure, 3x, is in the irreducible game's words. |
| CIVVIS self-play | Parallel games, M5 Max, all 18 cores | Solid gold, down through the hardware row's theoretical part into its experimental part and along it, with its figure. |
| Parallel games | M5 Max, Theoretical Max Civ 6 Throughput | Broken gold, slanting from experimental up to theoretical. |
| M5 Max, Theoretical Max Civ 6 Throughput | Reasonable Local Hardware Scale-up Theoretical | Broken gold along the theoretical part. |

An arrow between rows (`out_of` names the row it leaves, `through` the rows
it crosses) runs straight down from its first point and along the second's
row, and a guess between rows (`slant`) runs straight from point to point; the
page places a slanted one once the rows are laid out. The line's own piece
between two entries an arrow joins is left to the arrow. An arrow with an
entry the line does not have, or the wrong way round, is not drawn.

An entry's words keep off the side of its line an arrow between rows runs
through (`speedup_timeline.crossings`, `sides`). Where an arrow runs through
both sides near it, they end or start at its point, away from the arrow
(`flush`), and where an arrow runs straight through the point itself, just
short of it (`clear-end`, `clear-start`). Where nothing on their side clears
them they take the other side (`settles`): CIVVIS self-play's words, with
the slant up to the irreducible game over its line and the arrow down to the
M5 Max under it, stand under the line and end just short of its point. In
rows the words stand closer to their point and their lines closer together,
and each row's room over and under its line is no more than its words take,
which made the rows about 28% shorter on 2026-12-10 (875px to 630px at
1440px wide).

Where an arrow between rows runs through one side of a row's line
(`speedup_timeline.crossings`), the words of an entry that would stand on it
take the other side (`speedup_timeline.sides`), and where it runs by both
sides, they end or start at their point and run away from it
(`speedup_timeline.flushes`, the entry's `flush`): the irreducible game's
words, which the arrow down from CIVVIS self-play passes on both sides, end at
its point. Every line of words stands on the panel's own colour, so a rule
behind it, a tenfold's, the goal's or the one out to words a row further out,
passes under it.

### The span

A span has no single figure (`spans` of a row). One is left on the line:
**an open arrow** (`open`, hyperscale) from an entry, the scale-up, to the
line's end, worded "Many OOMs" and with no figure. Until 2026-12-10 a bottom
row of additional optimizations also drew CIVVIS self-play as a range
(`range`, from its own reading to the fastest game on record) and the
irreducible game as a guess past it (`after` and `times`, 1x to 10x past the
fastest game); `speedup_timeline.spans` still works both kinds out. The
range is the figure under the title now (see below).

Each row's words take their sides in turn along that row
(`speedup_timeline.sides`), and stand a row further out where they would meet
(`speedup_timeline.rows`): words are given 170px (`ROOM`) of the 880px line,
which is the panel less the rows' names (`GUTTER`, 120px).

`speedup_timeline.lanes` works the rows out and `speedup_timeline.spans` the
spans; `speedup_timeline.timeline` returns them as `lanes`, `spans` and
`arrows`, and every entry with the `lane` it stands in. A ledger with no
`lanes` keeps the one line, with no arrows.

## The three figures

The project owner, 2026-11-27: "below the title and above the chart, lets
track: self-play speed: Nx (range ok), self-play games throughput: answer,
person-played games throughput scaleup: answer".

| Figure | What it is | From |
| --- | --- | --- |
| Self-play speed | How many times faster one game on one core is than a game by hand, as a range out to the fastest game on record while that one is faster: `522x – 3,000x`. The middle game passed it on 2026-12-22 and the figure is one number, `3,600x`. | The self-play stop, and the record videos named by the ledger's `head` (`fastest`). |
| Self-play games throughput | The games a second one machine plays on every core, with a day of games at that rate: `0.41 games/s`, `35,000 games a day`. | The every-core stop. |
| Person-played games throughput scale-up | How many times as many games one machine plays as a person by hand: the page's one number until then, `7,299x`. | The every-core stop's multiplier. |

The ledger's `head` names the two stops (`speed`, `throughput`), and
`speedup_timeline.headline` works the figures out as the record's `head`.

## The five stops

The project owner named them on 2026-11-24: "we should have: human player 5
hrs, Firaxis Computer control: 10-15mins but we should benchmark this with
our games, Firaxis self-play (test how long this take), CIVVIS self-play,
"Parallel games, M5 Max, all 18 cores"." The two Firaxis stops are the real
game. The two after them are the simulator.

The simulator's game is six players and nine city-states on a 74x46
Continents map at Online speed, played to a victory or to turn 250. The
verification games in Civilization VI are six players on Continents as well.
The first stop is the one every other is divided into.

| Stop | What plays the game | How it is timed |
| --- | --- | --- |
| Human Player (me) (`hand`) | One person, in Civilization VI: the project owner. | His own figure for a game: five hours. The stop says so under its figures, in his words: "Some are faster, some are slower. I'm a bit on the slower side but 5h seems reasonable." |
| CIVVIS → Firaxis computer control (`control`) | Civilization VI itself, Firaxis's game, with CIVVIS at the controls of one seat. | The computer control benchmark (`beta/control_times.py`, [`docs/CONTROL_GAME_TIME.md`](CONTROL_GAME_TIME.md)): the middle game of the games played to a victory in the last seven days, or in the days it takes to hold 50, each timed end to end, from launching the game to its ending. The stop names it (`"benchmark": "control"`), so a finished game moves the stop with the next publish. A clone without the run ledger shows the newest reading written in the ledger instead. |
| Firaxis self-play (`firaxis_self_play`) | Civilization VI itself with Firaxis's own AI in every seat. | One game played by the verification lane between two of its own (`tools/civ6_play.py --firaxis-self-play`): the lane's setup at Lv 8, our seat handed to the game's autoplay manager on its first turn. Timed end to end by the harness's run clock, the clock the computer control games are timed by. See [Timing a Firaxis self-play game](#timing-a-firaxis-self-play-game). |
| CIVVIS self-play (`self_play`) | The simulator, one core: every seat a CIVVIS AI agent. | The middle game of the best self-play benchmark hour (`"hour": "game"`, see [The benchmark hour](#the-benchmark-hour)). Before one was faster: the mean of twelve games, `gene_screen --jobs 1` with its defaults, from each game's `secs`. |
| Parallel games, M5 Max, all 18 cores (`all_cores`) | CIVVIS self-play on every core of one machine at once. | Sixty seconds over the record of `data/performance/games_per_minute.json` (`docs/GAMES_PER_MINUTE.md`), or the best self-play benchmark hour where that is faster (`"hour": "machine"`): the time from one finished game to the next. |

### The benchmark hour

The two simulator stops take the self-play benchmark hours
([`docs/SELF_PLAY_HOUR.md`](SELF_PLAY_HOUR.md)) as their newest reading. A
test run by hand is only as new as the day somebody ran it: those of
2026-12-10 (27 s a game, 31 games a minute) stood on the page for twelve days
while the tournament on the same machine came to play six times as many.

An hour is `full` when its workers kept at least half of the machine's
processors busy and finished a hundred games or more
(`self_play_hours.FULL_SHARE`, `FULL_GAMES`). One the tournament was held
back in, while Civilization VI played or on battery, says nothing of what the
machine can play. The full hour that finished the most games is the reading
(`self_play_hours.best`), of the machine the stop names (`chip`), and both
stops read the same one:

- `"hour": "game"`: the middle of that hour's games, each on one core.
- `"hour": "machine"`: the hour over the games finished in it.

It is taken where it is newer and faster than the stop's reading before it.
A clone without the hours shows the readings in the ledger. A stop's goal
says the day it was first met, by a reading or by a full hour: `goal 10 s,
1,800x: met 12-15`.

The last stop is a rate, not one game's time: eighteen games are in play at
once and one finishes every few seconds. It is the stop the page's number is
read from, because it is what one machine delivers.

The second stop's name is the project owner's of later that day: "lets also
call Firaxis computer Control inside CIVVIS->Firaxis computer control". His
arrow is drawn as one, on the line and in the tables over it.

## Amortized games

The project owner, 2026-11-24: "starting left of CIVVIS self-play (but not
including that), we should note that estimates are amortized games". And the
same day: "on the left side of the timeline, at more than 1 game / second, we
should also provide the games per second as the standard measure and (time
per game amoritized as the second measure)".

Up to CIVVIS self-play a stop's time is how long one game takes. Left of it
the games play many at once, and a stop's time is the stopwatch's time over
the games finished: the time from one finished game to the next. No single
game is that fast. The ledger marks those entries `amortized`: the every-core
stop, the 1,000,000x goal, and a projected stop that plays many games at once.
A projected stop that multiplies an amortized stop is amortized with it.

An amortized entry has two measures, its games per second (the multiplier
over the baseline's seconds) and its time per game. It leads with its games
per second, and its time per game stands in brackets under them with the word
amortized: `4.1 games/s`, `(247 ms a game, amortized)`. That holds under a
game a second as well, so the M5 Max as it ran in November read `0.41 games/s`,
`(2.5 s a game, amortized)`, and its goal is worded the same way, `goal 1
game/s`. Until 2026-11-24 an entry under a game a second led with its time;
the project owner asked for the M5 Max's stop to lead with its games that
day: "lest have m5 max blurb list amortiized games per second as the primary
unit. as this is really amortiization at play".

`speedup_timeline.amortize` works both out (`rate`, and `lead`, which says the
games lead). Under the line the page says once what the word means. The irreducible
game, below, is left of CIVVIS self-play and is not amortized: it is one game
on one core.

One more stop is kept in the ledger and off the line (`"line": false`):
`deity_sim`, the simulator on one core with a CIVVIS seat against five Deity
rivals that play as Civilization VI's AI does. It stood on the line as
"Firaxis Civ 6 Deity sim" until the real game's self-play was named as the
stop. The Performance page's tables still show it, as "CIVVIS against Deity
rivals".

### A reading that was worked out

A reading with `"worked": true` was worked out from other measurements and
not timed itself. The line draws its stop as a broken ring and says
"worked out, not yet timed", and the tables over it mark its row. A timed
reading added after it takes its place, and the mark goes with it.

### A game timed next to another

A stop with `"beside": {"of", "ratio", "taken", "from"}` was timed next to
another stop on one build, and has that ratio of the other's newest time
(`speedup_timeline.beside`), marked as worked out. `deity_sim` is timed next to
`self_play`: both play the one engine, so what makes one faster makes the other
faster. Timed by hand alone, it stood at its 27 s of 2026-11-24 while self-play
went from 34.5 s to 5 s, and the table had the quicker game as five times the
slower. A timed reading of its own, later than the other's newest, takes the
place of the ratio. To take the ratio again, play the two commands of "Adding a
reading" at one time on one build and divide the median `secs`.

Firaxis self-play began as such a reading on 2026-11-24, 549 s, worked out
from the turns Firaxis's AI takes in our own computer control games. The same
day the lane played one for real, and the timed reading took its place:
331.9 s. The sum had been too slow by two thirds. With no seat of ours in the
game, a turn took 1.61 s, where the AI's share of a turn in our games is
2.1 s.

### Timing a Firaxis self-play game

The control harness plays one when asked (`--firaxis-self-play`, #5795): the
lane's own setup, with our seat handed to the game's autoplay manager on its
first turn and no order issued. The lane starts it from a one-shot marker:

```bash
touch ~/.civvis-firaxis-self-play-once
```

At its next game boundary the lane removes the file, plays one self-play
game, and goes on to its ordinary game. The run is kept beside the lane's
own, in `~/civvis-civ6-runs/firaxis-selfplay/<tag>/summary.json`, under
`firaxis_self_play`: whether the autoplay took the seat, how the game ended
and on which turn, `play_seconds` from the first turn to the victory,
`run_seconds` for the whole run, and the machine's load at both ends. It is
not a game of ours, so it writes no ladder row and no result to the run
ledger, and no rating reads it.

It is counted, though. Since 2026-12-20 a finished one puts one line on the
automated testing record (`hotseat_testing.jsonl` on the `ledger` branch,
`tools/hotseat_testing_ledger.py record <run folder>`): a table with no
CIVVIS seat, the turn it ended on, and both times. Home and Charts/General
count those lines as **Firaxis self-play**, the row that stands for what
self-play could do before CIVVIS (the project owner, that day: "Firaxis
self-play should represent the previous potential speed/ability of self-play
games within firaxis. say like 6 firaxis ais competing in a hotseat game or
whatever"). The harness starts the record in the background as the run ends;
the same command puts an older run's folder on it.

The reading in the ledger is `run_seconds`, the whole run, so that it stands
beside the computer control games' end-to-end time. The first game, run
`firaxis-selfplay-20261124T174852Z`:

| Part | Seconds |
| --- | ---: |
| Setup, from launching Civilization VI to the first turn | 48.0 |
| Play, 171 turns to a science victory | 275.2 |
| The ending | 8.7 |
| The whole run | 331.9 |

It is one game. A game's length moves with the turn it is won on (our own
Lv 8 games end between turn 135 and turn 219), so a few more games would
give a middle one.

Ten more were played one after another on 2026-12-26, for the time a game on
Home (`firaxis-selfplay-20261226T212106Z` to `firaxis-selfplay-20261226T224118Z`,
the same setup, an M5 Max at a mean load of 9 to 21). Half took under 6 min
51 s from launching Civilization VI to the ending, the fastest 5 min 17 s and
the slowest 10 min 18 s; the play alone was 5 min 29 s in the middle, and the
middle game was won on turn 182. The turn it is won on explains less than how
long a turn takes, 1.47 s to 2.86 s: two games won on turn 193 took 6 min 22 s
and 10 min 18 s. Home reads its row from every recorded game
(`general_page.firaxis_self_play_time`): the middle game, "~7 min", over the
middle nine in ten, "5–10 min".

This stop shows the middle game of the twelve on record since the same day
(the project owner: "let's change our time estimate to 7 minutes then on the
website (range can be 5-10)"), run `firaxis-selfplay-20261226T213818Z`:

| Part | Seconds |
| --- | ---: |
| Setup, from launching Civilization VI to the first turn | 64.6 |
| Play, 168 turns to a science victory | 335.7 |
| The ending | 9.1 |
| The whole run | 409.4 |

That takes the stop from 54x to 44x. Civilization VI did not get slower: the
first reading was one game, and a quick one. So the new reading stands in the
first one's place, and the ledger keeps the first inside it (`replaces`, which
nothing draws): as two readings, the chart over time would say a game had
become 1.2 times slower.

## Why CIVVIS self-play is faster than Firaxis self-play

The project owner, 2026-11-24: "what is the main reason civvis is so much
faster than firaxis civ 6? please try to explain that gap in the
chart/timeline".

The figures of this section are those of 2026-11-24, when it was written: the
page works its own out from the newest readings of both stops.

The two stops stood 9.6 times apart: 331.9 s for a real game with Firaxis's
AI in every seat, 34.5 s for a simulator game. On the line the gold arrow
from the one down to the other carries that figure, and the figure is a
link to the part under the line ([The arrows](#the-arrows)), where the two games are bars to one scale.
The real game's bar is in three parts. Each accounts for a factor of the gap,
and the three multiply to it:

| Part of the real game | Seconds | Left without it | Factor |
| --- | ---: | ---: | ---: |
| Launching Civilization VI, its menus, loading the map, and the ending | 56.7 | 275.2 | 1.2x |
| The play, its game thread off the processor | 130.0 | 145.2 | 1.9x |
| The play, its game thread on a processor | 145.2 | the simulator's 34.5 | 4.2x |

So the main reason is the turn itself. Firaxis's game thread is on a
processor for 0.85 s of an average 1.61 s turn, and the simulator's whole
turn, six AI seats and the rules, takes 0.178 s. The second reason is that
the same thread is off the processor for nearly half of the play: it is one
thread of an application, parked until the rest of it wakes it. The third is
that a real game has to be launched, set up and loaded, and a simulator game
begins at once.

Three pairs of figures stand under the bars:

| | Firaxis self-play | CIVVIS self-play |
| --- | ---: | ---: |
| One turn | 1.61 s | 178 ms |
| Processors kept busy while it plays | 3.2 | 1 |
| Game thread on a processor | 53% of the play | 99% |

The second is why the last stop of the line is so far from this one: a
simulator game needs one core, so eighteen play at once on the M5 Max, where
one real game keeps more than three busy.

### How it is read

The real game's source is not ours, so its time is read from outside the
process as it plays, by `tools/civ6_thread_time.py`:

```bash
touch ~/.civvis-firaxis-self-play-once                  # the lane plays one at its next game boundary
tools/civ6_thread_time.py record PID > threads.jsonl    # PID of Civ6_Exe_Child, as soon as it is up
sample PID 5 1 -file stacks-1.txt                       # a few times while it plays
tools/civ6_thread_time.py read threads.jsonl ~/civvis-civ6-runs/firaxis-selfplay/<tag>
tools/civ6_thread_time.py stacks stacks-*.txt
```

`record` asks the kernel once a second how much processor time each thread
has used so far. Those are running totals, exact over any stretch, and
reading them does not stop the game. `read` takes the stretch from the first
turn the recording covers to the last. The game names its own threads:
`Game Core` plays the rules and the AI, `WinMain` is the window's, which
draws the frame and runs the interface, and the `TBB` threads are workers
either hands jobs to. `stacks` reads macOS's `sample` and says in how many
samples a thread was parked until woken and in how many it was passing its
turn while it waited on a job. The second is counted as processor time and
is not work.

The reading is the ledger's `gap.threads`, from the run
`firaxis-selfplay-20261125T034803Z` (2026-11-25, the lane's setup as for the
first game, a science victory on turn 188), over turns 30 to 188:

| Over 491.1 s of play | Processor seconds | Of one processor |
| --- | ---: | ---: |
| The whole process | 1,592.9 | 324% |
| Game Core | 259.1 | 53% |
| WinMain | 407.4 | 83% |
| Four TBB workers | 739.2 | 151% |

In three five-second samples of the stacks, on turns 46, 102 and 179, the
game thread was parked until woken in 1,338 of 4,489 samples (30%) and
passing its turn in 238 (5%). The window's thread was never parked and was
passing its turn in 2,457 of its 4,489 (55%), so half of its 83% is waiting
on jobs too.

What the page draws from it (`speedup_timeline.gap`, the record's
`timeline.gap`): the slower stop's newest reading gives the times (its
`parts`: 64.6 s to the first turn, 335.7 s of play, 9.1 s of ending, and its
`turns`), and `gap.threads` gives the game thread's share of the play,
259.1 / 491.1. The simulator's reading gives its `turns` and its
`cpu_seconds`. No share and no factor is written in the ledger.

### What it does not say

- **Why Firaxis's turn takes that much more work.** The two are not the same
  program doing the same sums: the simulator is its own engine with its own
  agents, following the game's rules. The measurement says how much
  processor time each spends on a turn and not what Firaxis's is spent on.
- **The share on a quiet host.** The second game was not a timing. The host
  was busier than for the first (load 22 to 25, where the first had 13) and
  the game was sampled as it played: it took 600.3 s, 63.5 s to its first
  turn, 529.0 s of play at 2.81 s a turn and 7.8 s of ending. A busy host
  also keeps a thread off a processor, so some of the 47% is waiting for a
  core and not for the application. The stacks put the waiting to be woken
  at 30%. With that in place of 47% the factors would be 1.2x, 1.4x and
  5.6x: the turn itself is the main reason either way.
- **The first 29 turns.** The recording began on turn 30.

A newer reading of either stop moves the bars with it. A new thread reading
replaces `gap.threads`.

## The number

A stop's multiplier is the first stop's seconds over its own. The page's
number is the largest. The line is a scale of multipliers by tenfolds, 1x at
its right end and its end at its left, so a stop stands at
`log(multiplier) / log(end)` of the way across. The marks from a
million up are worded (`1 million x`), so that ten of them fit along the line.

The line's end is the largest goal, or the ledger's `line_to` where that is
further out (`speedup_timeline.end`). It is 10,000,000x, a tenfold past the
one goal, since the project owner asked on 2026-11-24: "maybe extend timeline
out to 10,000,000x". `line_to` is no goal: nothing is aimed at it and nothing
is costed to it. It is seven tenfolds of line where there were six, so every
entry stands a seventh nearer its neighbours.

The line runs far past the fastest stop, so the stops stand in a short
stretch of it. Words that would meet their neighbour's on the same side of
the line stand a row further out, at the end of a rule from the stop's point
(`speedup_timeline.rows`). How far out that is, and how much room each side
of the line takes, the page measures from the words once they are written in
(`fit` in `beta/performance.html`): a name is one line or three, and a stop may
have a second measure and a goal under its figures. The line is drawn from a window 1120px wide, where
the panel it stands in is 1000px or more inside, the length the words were
given their room on (`speedup_timeline.ROOM`). A narrower window shows the
stops as a list.

## The stops past what was measured

The project owner, 2026-11-22: "add to out speedup timeline: 10x theoretical
scale up from local hardware ... hardware scaleup is to the left of m5 max.
potential distributed RL fleet: up to 1000+x".

And on 2026-11-24: "somewhere to the left of CIVVIS self-play, through down
Civ 6 Computationl Irreducability - ??? not sure where this is. Maybe just
guess a 10x improvement? Maybe through down a "M5 Max, Theoretical Max Civ 6
Throughput" somewhere like 10x to the left of Civ 6 Computational Irr...".
The same day he renamed the scale-up: "lets change hardware scale-up to
"Reasonable Local Hardware Scale-up Theoretical". And on 2026-11-26 he moved
it onto the M5 Max's theoretical most: "reasonable local hardware scale-up
theoretical should be 10x left of m5 max theoretical max civ 6 thorugh".

The ledger's `projected` are stops nothing has run at. Each is another stop's
multiplier times one figure, so it moves when that stop does. The stop it
multiplies (`over`) is a measured one, or a projected one listed before it.

| Stop | What it is | The sum |
| --- | --- | --- |
| Civ 6 Computational Irreducibility (`irreducible`) | One game on one core with nothing left in it that the game does not need. A guess: nobody knows where it is. | `3 × CIVVIS self-play's multiplier` (10 until 2026-12-10) |
| M5 Max, Theoretical Max Civ 6 Throughput (`m5_max`) | The most games one M5 Max could finish: the irreducible game on every core at once. A guess on a guess, and amortized. | `10 × the irreducible game's multiplier` |
| Reasonable Local Hardware Scale-up Theoretical (`scale_up`) | Hardware of our own, scaled up within reason past the one M5 Max. Theoretical. | `10 × the M5 Max theoretical's multiplier` |

Every figure is the project owner's. The first two are his guesses and stand
on CIVVIS self-play, so the M5 Max's theoretical most is thirty times one
self-play game (a hundred until 2026-12-10, when the irreducible game went
from ten times self-play to three), whatever the M5 Max measures today. The scale-up is ten times
that theoretical most (until 2026-11-26 it was ten times the M5 Max as
measured, which left it close over the theoretical stop). No machine was
sized or priced for it.

A fourth, the distributed RL fleet (`fleet`, "potential distributed RL fleet:
up to 1000+x", a thousand times the M5 Max's every-core stop and more), stood
on the line from 2026-11-22 until 2026-11-27, when hyperscale took its place
as an arrow with no figure on the bottom row ("hyperscale can start where
hardwaer scale up ends and point left (Many OOMs)"), which went up to the
hardware row's theoretical part on 2026-12-10.
What a game takes now, in steps and instructions, and the plan for taking
steps out of it, is [`docs/PATH_STEPS.md`](PATH_STEPS.md).

On the line they are rings in the line's own colour. Each entry of the
line, a stop, a projected stop or a goal, takes its side of the line in turn
(`speedup_timeline.sides`), so two that stand close together go one over the
line and one under it. The page's number is never a projected stop: it is the
fastest stop that was measured, and the line is drawn solid only as far as
that stop. A stop past the end of the line stands at its end as an arrow that
points on from it (`past` in the record), with its own figure beside it.

A projected stop is an entry of `projected`:

- `key` is the name the page knows it by.
- `over` is the key of the measured stop it multiplies.
- `estimates` are dated, oldest first, and the newest is shown. Each has the
  day it was `taken`, the figure (`times`), `or_more` when the figure is open
  at its top (the fleet's "1000+" was shown as `1,000x+`), and `from`, which says whose
  figure it is and what it stands for.

A changed figure is a new estimate after the ones there, as a new reading
is. `speedup_timeline.projected` works the rows out, and
`speedup_timeline.timeline` returns them as `projected`. The Performance
page's tables do not show them.

## The goals and the cloud's cost

The ledger's `goals` are the multipliers the line is marked with, each under
a `key` the pages name it by. There is one: 1,000,000x, a game every 18 ms,
which is 3,333 games a minute. It was the line's left end until the line was
run out a tenfold past it (see The number), and stands six sevenths of the
way along now. A billion
stood beside it from 2026-11-22 until the project owner took it off on
2026-11-24: "Change the timeline to just scale to 1,000,000x (drop the
1bX)." Two stops have goals of their own as well, a self-play game in 10 s
and a game a second on every core (18,000x).

Each goal says what renting the rest of the way to it would cost. This is an
estimate and not a measurement: nothing has been run in a cloud. The pages
say so, and say who made it. The project owner asked for it as "a Fable 5.2
best estimate of the numbers", and the entry in the ledger was written by
that model. It is the newest entry of the ledger's `cloud`:

- `by` is who made the estimate and `taken` the day.
- `machine` is the machine rented and `cores` its cores.
- `of` is the one-core stop whose game those cores play.
- `single_thread` is the score of the machine's processor on the website of
  `data/performance/processors.json`.
- `dollars_an_hour` is its list price for an hour, and
  `spot_dollars_an_hour` its spot price, if it has one.
- `scaling`, when it is `measured`, says a machine's cores are not taken to
  play as fast as one core does alone (see below).
- `from` says where each figure was read and what the estimate leaves out.

`speedup_timeline.rented` works the cost out, and the Performance page shows
each step with its sum:

| Step | The sum |
| --- | --- |
| One game on one rented core | `the one-core reading's seconds × the measured processor's single thread score ÷ the rented one's` |
| The share of its cores a machine delivers | `the every-core record's games a minute ÷ (its cores × 60 s ÷ the one-core reading's seconds)` |
| One rented machine | `cores × 18,000 s ÷ the seconds of one game on one of them × that share` |
| The rest of the way | `the goal − the fastest stop's multiplier` |
| Machines | `the rest ÷ one machine`, a whole machine for any part of one |
| Cost for an hour | `machines × the price for an hour` |
| Cost for a year | `the cost for an hour × 8,760 h` |

The first step is the sum the processors' table uses for a processor the
benchmarks were not run on.

The second step is what changed when the project owner asked for the cost to
be worked out again (2026-11-24: "reclauclate the cloud costs to make sure
they are accurate"). The first estimate took every core of a rented machine
to play as fast as one core alone. The only measurement of that is our own
every-core run, and it falls short: eighteen busy cores finish fewer games
than eighteen times one core. So the estimate of 2026-11-24 takes a rented
machine to reach the same share of its cores that the M5 Max reached of its
own. That may be hard on the rented machine, whose cores are all of one
speed and have nothing else to do, and it is the cautious side to err on. An
entry without `scaling` is still worked out the first way.

What was checked that day: the list price (unchanged), the spot price (two
cents higher), and the processor's single thread score, which still rests on
two samples. Two processors of the same generation with many samples, scaled
to the rented one's top speed, land within two parts in a hundred of it.

The estimate leaves out storage, network traffic and the work of running a
fleet, and it assumes the price holds for the machines it counts.

To change the estimate, add a newer entry to `cloud` after the ones there:
another machine, a price read again, or a score with more samples behind it.
A goal is added to `goals` with a key, and an entry for it to the
page's line (`beta/performance.html`, by `data-goal`).

## The tables on CIVVIS Performance

The Performance page (`beta/performance.html`) answers one question at its
top: how many times faster than a game played by hand. It names the three
simulator-side stops as the project owner does: Deity computer control
(`control`), Deity self-play (`deity_sim`) and CIVVIS self-play (`self_play`).
`speedup_timeline.worked` builds both tables from the ledger, and
`python3 beta/speedup_timeline.py --worked .` prints them.

**One game at a time** has a row for every stop with readings of its own. The
multiplier is the baseline's seconds over the row's, and the row shows that
sum:

| Row | The sum |
| --- | --- |
| By hand | `5 h = 18,000 s`, the baseline |
| Any other | `18,000 s ÷ the seconds one game takes` |

**One machine, every core** holds the experimental throughput against the
theoretical one, and then against the goals.

| Kind | What it is | The sum |
| --- | --- | --- |
| Experimental | A run: the every-core record (`all_cores`), games counted as they finish. | `games a minute × 60 × 5 h` |
| Theoretical, one core | A calculation: every core of that machine as fast as the stop's one-core reading. | `cores × 18,000 s ÷ the seconds one game takes on one core` |
| Theoretical, alone | The same, at the speed of one game that had the machine to itself, playing games as long as the run's. | `cores × (turns ÷ seconds, alone) × 18,000 s ÷ the run's turns a game` |
| Goal | The run's own goal, then each goal of the line. | `18,000 s ÷ the goal's seconds` |

Games an hour times the hours one game takes by hand is the multiplier, so
the two columns say the same thing. A theoretical row also gives the share
of it the measured run reaches.

The two theoretical rows for self-play differ because of where and when
their speed was measured. The one-core reading is taken on the host as it
works, with a game on most of the other cores. A game alone has the machine
to itself, and eighteen times its speed is the ceiling a run is held
against. No machine reaches it whole: the workers have 14 to 16 of the 18
cores, and twelve of the eighteen are of the slower class
(`docs/GAMES_PER_MINUTE.md`). Deity self-play has a theoretical row and no
experimental one, because no run has played it on every core.

The self-play rows are of one build, because the one-core reading and the
run are the same benchmark hour. A game alone counts only while it is no
older than the one-core reading: one of an older, slower build is no ceiling
for this one, and a run would reach several times all of it. Each row carries
the day of its reading. A new game alone needs the machine to itself.

Three ledger keys are read by these tables alone:

- `cores: 1` on a stop marks the simulator on one core. Only such a stop gets
  theoretical rows.
- `of` on a stop that follows a benchmark names the one-core stop whose game
  the benchmark plays. The machine's core count, its chip and the turns its
  games ran are read from the record run.
- `alone` on a one-core stop is a list of readings of one game played with
  the machine to itself: `taken`, the `turns` it ran, the `seconds` it took,
  and `from`. The newest is used.

## Processor by processor

The third table on the Performance page lists the benchmarks across
processors: the one they were run on, and others they have not been run on.
The processors are `data/performance/processors.json`, and
`speedup_timeline.processors` works out the rows.

Each processor has two scores from PassMark's CPU benchmark charts
(cpubenchmark.net): the Single Thread Rating and the Multithread Rating of
its page there. A score is the website's average over the machines its users
tested, so the list keeps the number of samples and the margin for error the
page gives beside it.

A row is one of two kinds.

| Kind | What it is | The sums |
| --- | --- | --- |
| Experimental | The processor the benchmarks were run on. Its one-core games are the readings of the timeline, and its games a minute are the every-core record among the runs on its chip. | None: the figures are counted. |
| Theoretical | A processor the benchmarks were not run on. A calculation from the two scores, not a run. | One game on one core: `measured seconds × measured single thread score ÷ its own`. Every core: `measured games a minute × its multithread score ÷ the measured one`. |

The multiplier is the row's games a minute, times 60, times the hours one
game takes by hand, as in the table above it.

A theoretical row says what the scores predict. PassMark's tests are not
this simulator, and a score is an average over other people's machines, so
the row stands until the benchmark is run on that processor. When
`tools/games_per_minute.py --record` is run on a listed processor, its row's
every-core figure becomes the run's: the tool writes the chip's name into
the run, and a processor whose `chip` matches it shows the record among its
runs. Its one-core games stay worked out until the one-core readings are
taken there too.

The age in the last column is counted by the page on the day it is read,
from the oldest reading a row's figures rest on. A theoretical row is as old
as the measured readings it is worked out from.

The list's keys:

- `scores` names the website: `site`, `address`, what it calls each score,
  and `from`, how a score is read there.
- `measured` is the key of the processor the one-core readings were taken on.
- A processor is a `key`, the `name` the table shows, `cores`, `threads`, and
  `scores`: dated readings of its page, oldest first, the newest shown.
  A reading is the day it was `read`, `single_thread`, `multithread`,
  `samples`, `margin` and the `page`.
- `chip` is the name `tools/games_per_minute.py` gives the processor in a
  recorded run (`machine.chip`). `fleet` is the machine's ID in
  `docs/MACHINES.md` when the project has one.

To add a processor, add an entry with one reading of its page. To refresh a
score, add a newer reading after the ones there. The page of a processor is
found from `https://www.cpubenchmark.net/cpu.php?cpu=<its name there>`, with
`+` for each space.

## Each stop over time

The project owner, 2026-11-24: "in civvis performance, we should have charts
studying the improvements rates of each of these over time".

The Performance page has a small chart for each stop after the baseline
(`speedup_timeline.history`, `python3 beta/speedup_timeline.py --history .`).
A chart draws every reading of its stop by the day it was taken, on a scale
of seconds that goes by tenfolds, so a steady pace of improvement is a
straight line. Each chart has its own run of days and its own scale: one
stop has readings since the summer and another since yesterday, and a
12-minute game and a 3-second one do not fit one scale.

Over each chart stands the pace its readings have kept
(`speedup_timeline.pace`): how many times faster the newest is than the
first, over how long, and from a week's span up the time in which a game's
time halves at that pace. Readings within two parts in a hundred of each
other are called steady. A pace that is over is not given as one still kept:
a line that has got no faster for three weeks says since when, in place of
its halving (`control_times.still`, for the computer control games and the
benchmark hours), and a line that ended a fortnight before its chart says on
which day.

| Stop | What its chart draws |
| --- | --- |
| CIVVIS → Firaxis computer control | The middle game of every day of the computer control benchmark's record (a day is drawn from three games up). Its pace is from the middle game of the record's first seven days to that of its last seven, because one day is a noisy thing to measure a pace by. A clone without the record draws the readings in the ledger. |
| Firaxis self-play | The stop's readings in the ledger. |
| CIVVIS self-play | Its one-core benchmark readings, and beside them the self-play tournament's finished batches, the middle game of each on the day it ended (`data/performance/self_play_times.json`; `"tournament": true` on the stop). The tournament plays the same game seven or more at a time on a busy machine, so it reads slower, and it reaches back to October. A third line is the self-play benchmark hours ([`docs/SELF_PLAY_HOUR.md`](SELF_PLAY_HOUR.md)), each as the processor seconds one game took. |
| Parallel games | Every run of `data/performance/games_per_minute.json`. The pace is kept over the records among them. A second line is the full benchmark hours as the time from one finished game to the next. The hours the tournament was held back in are not drawn: they stood four tenfolds over the rest and set the chart's scale and its pace. |

The benchmark hours' pace is from the middle hour of their first seven days
to the middle hour of their last seven, once they span two weeks
(`speedup_timeline.weekly`): one hour's figure moves by a third with the
build and with what else the machine is doing. A stop's goal is a line across
its chart, with the day it was met.

So a stop's chart grows by itself with every reading added to the ledger and
every run recorded.

## Adding a reading

A reading is one line in a stop's `readings`, after the ones already there:
the day it was `taken`, the `seconds` one game takes, and `from`, which says
how it was measured closely enough to measure it again. The newest reading is
the one shown. The older ones stay: they are the track of how far a stop has
been pushed, and the page says where a stop started once it has moved.
One that times the same game better, where nothing was made faster or slower,
takes the older one's place and keeps it inside itself as `replaces`.

`all_cores` has no readings to add. Record a run with
`tools/games_per_minute.py --record` and the page follows it when it is
a record, and both self-play stops follow the benchmark hours by themselves.
A reading written for `self_play` is the fallback for a clone without them.

`control` needs none either: every computer control game is timed, and the
stop reads the benchmark's record when the site is published. Its readings
in the ledger are the fallback for a clone without the run ledger, so add
one now and then to keep the fallback near the truth.

The two simulator stops, on a build of `gene_screen` (`cargo build --release
--features developer-tools --bin gene_screen`):

```bash
# CIVVIS against Deity rivals (off the line): twelve games on one core.
gene_screen --games 12 --target-games 12 --start-seed 9101 --jobs 1 \
  --players 6 --width 74 --height 46 --city-states 9 --map continents \
  --difficulty deity --rivals firaxis-faithful --handicap rivals \
  --rival-chairs 5 --rival-rung -2 --rival-pace --out deity.jsonl --quiet

# Self-play: twelve standard games on one core.
gene_screen --games 12 --target-games 12 --start-seed 20261122000000 --jobs 1 \
  --out self.jsonl --quiet
```

Each game writes one row per seat with the game's `secs`. The reading is the
mean over the games. Say in `from` what else the machine was doing: a game on
a busy host takes longer than the same game alone.

The headless benchmark plays the same twelve self-play games, each as a
program of its own (`tools/headless_benchmark.py --only latency --setup
standard --mode sequential`, [`docs/HEADLESS_BENCHMARK.md`](HEADLESS_BENCHMARK.md)).
Its `mean_game_seconds` is this reading, and a run of it may be written here
as one.

A game alone on the machine is one more reading, in the stop's `alone`: one
`gene_screen --jobs 1` game with nothing else running, its turns and its
seconds. One seed is a thin reading; the mean of several is a better one.

`python3 beta/speedup_timeline.py .` prints what the line will show, and
`python3 beta/speedup_timeline.py --worked .` the tables over it,
the processors among them.
