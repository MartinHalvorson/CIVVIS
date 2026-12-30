# The computer control benchmark

> **Plain-English overview:** This document tracks how fast CIVVIS plays a full
> verification match inside the real Sid Meier's Civilization VI (from launch to
> victory screen), powering the benchmark chart on
> [CIVVIS Performance](https://civvis.ai/charts/civvis-performance/).
> Just want to play against CIVVIS AI yourself in Single Player? Subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI
> rules (no modded units or balance changes), 100% offline inside Civ VI (not an
> LLM), proven beating Lv 8 Deity with zero AI bonuses.

How long one game takes with CIVVIS at the controls of Civilization VI
itself, end to end.

The project owner asked for it on 2026-11-24: "we should be benchmarking our
civvis computer control games time end to end and that number show flow
through to a performance chart (civvis comptuer control games speed over
time) and be a top chart for civvis performance".

It is the second part of the
[CIVVIS Performance page](https://civvis.ai/charts/civvis-performance/), under
the speed timeline (first since 2026-11-27): four tiles and a chart of every
day's games.

## What is timed

One run of the harness, `tools/civ6_play.py`, from the moment it starts to
the moment it writes its summary. That is everything the machine spends on
the game:

| Part | From | To |
| --- | --- | --- |
| Setup | The harness starts. Civilization VI is not yet running. | The game is hosted, set up and checked ("in a configured game"). |
| Play | The first turn. | The watch loop ends: a victory, a defeat, or a stop. |
| Ending | The final screen is held through the game's own victory film. | Civilization VI has quit and the summary is written. |

Two things are outside it. Publishing the result to the `ledger` branch
happens after the summary is written. The pause before the lane launches its
next game belongs to no game.

## The clock

`civ6_play.RUN_CLOCK` is one monotonic clock for a run. `play` starts it as
its first statement. Two marks split it: `configured`, where setup ends, and
`ended`, where play does. `run_timing()` reads it as the summary is built.

The summary carries the reading as `timing`, in seconds to a tenth, and the
moment the clock started as `started_utc`:

```json
"started_utc": "2026-11-24T15:00:36Z",
"timing": {"seconds": 755.2, "setup_seconds": 47.9, "play_seconds": 679.0, "end_seconds": 28.3}
```

A run stopped before a mark has only the parts it reached. A run stopped
during setup has `seconds` alone. A run that attached to a game somebody else
started has no reading, because it did not time that game from its start.

`civ6_ladder.result_row` copies `seconds`, `setup_seconds` and `play_seconds`
onto the run's line of `results.jsonl` on the `ledger` branch. The ending is
what is left of the whole. A run from before the clock keeps the line it had.

`tools/test_civ6_play_timing.py` holds the clock, and that `play`, the two
marks and both summaries are wired to it.

## From a run to a game

A game is the lines of `results.jsonl` that share a `game`. Most games are
one run. A game reloaded from its autosave is several.

`beta/control_times.py` gives a game a time in one of two ways:

- **By the clock.** Every run of the game has `seconds`, and the game is
  their sum. This holds for a reloaded game too.
- **By two stamps.** A run from before the clock has none, so its time runs
  from the stamp in its tag, which is when it was launched, to the stamp of
  its result. This holds for a game of one run only. A continuation's tag
  carries the first run's stamp, so a reloaded game from before the clock has
  no time and is left out. The page says how many.

On a game of one run the two agree to about a second, so the chart does not
step where the clock begins. The lane stamps a tag as it launches the
harness, and the harness takes the game lock inside `play` about a second
later: run `civvis-t7-20261124T152452Z` held it from 15:24:53Z. Both ways end
on the same moment, the summary's `finished_utc`.

## Which games count

The games played to a victory, ours or a rival's. A game we were eliminated
from, one the harness conceded early and one somebody stopped all end sooner
than a game does, and would read as speed.

A game on a busy computer does not count either. Civilization VI and CIVVIS
then wait for a processor, and the game times the other work. A run notes the
computer's load average about every 30 seconds, and its line of
`results.jsonl` carries the median over the number of processors as `load`
(`civ6_play.run_load`). From 2.5 (`control_times.BUSY`) the game is drawn as a
ring on its day and is in none of the figures.

| Load | Games read | Seconds a turn, the middle game |
| --- | --- | --- |
| under 1.0 | 207 | 4.8 |
| 1.0 to 2.5 | 62 | 4.8 |
| 2.5 or more | 13 | 12.6 |

Those are the 231 clocked games that took 4.5 s a turn or more and 51 faster
ones, read on 2026-12-23, so the middle games of the first two rows are slower
than the usual 4.2. `data/performance/busy_games.json` names the 13:
twelve of 2026-12-16, which took 28 to 61 minutes while the five other games of
that day took 9 to 14, and one of 2026-12-04.

Every Civilization VI level and every setup counts. The games were four
players on Pangaea for some weeks and six on Continents for others, and the
level has climbed from Settler to Deity. The chart's other measure, the time
of one turn, is a game's seconds over the turn it ended on. It does not move
with how long the games happened to run.

## The figures

A day is the UTC day a game ended on.

| Figure | What it is |
| --- | --- |
| A day's point | The middle game of the day, and the times one game in ten beats and one in ten runs past. A day needs three games to be drawn. |
| The reading | The same three over the last seven days, back from the newest game, and over as many whole days more as it takes to hold 50 games, four weeks at most. This is the benchmark's number. The 50 are since 2026-12-22, when the last seven days held twenty games, seventeen of them of one slow day, and the number doubled overnight. |
| The green line | The reading as it stood each day (`lately`): the middle game of the days the reading counted then, every game once, so its last point is the reading. Like the day's own line it stops where a stretch has no games. |
| Faster than by hand | The seconds of a game played by hand (`data/performance/speedup_timeline.json`, its first stop) over the reading's middle game. |
| When the record began | The same three over the first seven days of the record. |
| No faster since | The first day of the weeks, back from the newest game, in which no week was slower than the weeks after it (`control_times.still`), and the fastest and slowest of those weeks at their medians. A week is slower when its median is more than 5 parts in a hundred over theirs and a rank-sum test puts it beyond luck (2.5 standard errors). Said from three weeks up, for a game and for a turn. |
| Where the time goes | The middle setup, play and ending of the reading's clocked games, shown from three of them. While fewer games are clocked than the reading holds, the line says how many it is drawn from (`split_games`): the parts of a few games do not add up to the middle game of them all. |

Percentiles are nearest rank on the games themselves, as the page's
self-play times are.

## Where a turn goes

The chart under the days says what a turn's time is spent on. A turn runs from
the end of our turn before to the end of this one, and has three parts:

| Part | From | To | Seconds a turn |
| --- | --- | --- | --- |
| Civilization VI plays the other seats | Our turn ends (the mod's last row before `end_turn_wait`) | Our units have their moves again (`moves_restored`) | 2.45 |
| Civilization VI carries out CIVVIS's orders | The rest: the orders, the deals and dialogs, and the next board written out | | 0.97 |
| CIVVIS decides | A board is out (`state`) | Its orders are back (`orders`) | 0.37 |

Measured on 2026-12-24 on 69 games of December 11 to 22: the games of the
reading that are one run by the harness's clock, 99% of their turns. Each
figure is the mean over games of each game's own mean, so a long game counts
once. The other seats' share was 55% to 72% in eight games of ten.

So a CIVVIS that decided at once would shorten a turn by a tenth. The other
seats' part grows from 1.1 s in the first 25 turns to 4.0 s from turn 176.

Civilization VI can tell the mod that our turn is over long after the mod
asked for its end, with the other seats already playing. Until 2026-12-24 the
turn was taken to end when it was told, which gave our orders 1.05 s a turn in
the first 25 turns (0.27) and the other seats 0.31 (1.09). In 16 games of
2026-12-23, turns 2 to 75, the wait and the other seats' part came to the same
sum whether the game told it at once or a second late. There is no idle second
of ours to save there.

How long the other seats take depends on what plays them. The same three parts
over turns 1 to 150, on up to ten games at each of Lv 4 to Lv 8, the levels
counting alike:

| The other seats played by | Games | Their seats | Our orders | CIVVIS decides |
| --- | --- | --- | --- | --- |
| Civilization VI's own AI | 49 | 1.87 | 0.67 | 0.31 |
| Real Strategy v2.3.1 | 49 | 2.11 | 0.72 | 0.31 |
| AI+ (2019-03-15) | 50 | 2.03 | 0.81 | 0.33 |
| RHAI v3.2.8 | 48 | 2.17 | 0.75 | 0.31 |
| RHAI v5.222 Beta | 45 | 3.23 | 0.97 | 0.32 |

From December 13 nearly every game was against a mod, and from December 20
against RHAI v5: that is why a game takes longer since, and not CIVVIS. So the
games against a mod are a line of their own on the chart, and in no other
figure.

`tools/turn_split.py --record` takes the reading again, from the recordings on
the `ledger` branch, into `data/performance/turn_split.json`. It is a
measurement with its days on it, not worked out at each publish: the 285
recordings are a gigabyte.

## How it reaches the page

But for where a turn goes, nothing is committed. `beta/publish.sh` fills the page with
`beta/performance_page.py`, which calls `control_times.control` on the run
ledger as the clone last fetched it. A finished game is on the chart with the
next publish of the site.

```bash
python3 beta/control_times.py .      # the record, as JSON
```

A clone that never fetched the `ledger` branch has no record, and the page is
published without this part. So is a ledger the script cannot read: that is
said on stderr and costs the page this part alone.
