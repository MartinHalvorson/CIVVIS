# The headless benchmark

> **Plain-English overview:** This benchmark measures how fast the CIVVIS
> simulator plays full games in the background (with no graphics drawn) on one
> CPU core and across all cores, powering the speed charts on
> [CIVVIS Performance](https://civvis.ai/charts/civvis-performance/#perf-headless).
> Want to watch a game live or play against the resulting zero-cheat AI inside
> normal Civilization VI (no modded units or balance changes, 100% offline, not
> an LLM)? Open [civvis.ai](https://civvis.ai/) or
> [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/).

How fast the simulator plays one game, and how many games a second one
machine plays, with no screen to draw.

The project owner asked for it on 2026-12-09: "we should visibly benchmark
headless game fastest latency and highest throughput."

The figures are on the
[CIVVIS Performance page](https://civvis.ai/charts/civvis-performance/#perf-headless).
The harness is `tools/headless_benchmark.py`. The recorded runs are
`data/performance/headless_benchmark.json`, newest last.

A headless game is the simulator playing by itself: `gene_screen`, the
program the self-play tournament plays on. Nothing is drawn and nobody
watches. The record videos on the same page are the other thing, the site
playing a game in a browser in real time.

## The two figures

| Figure | What it is | Unit |
| --- | --- | --- |
| Latency | One game, from launching the program to its exit, by which time the finished game is on the disk. | Seconds a game |
| Throughput | Every core of one machine playing at once, one game after another on each. | Games a second |

They are the two ends of the same program and they pull apart. The fastest
single game uses several cores for one game. The most games a second gives
every core a game of its own, and each of those games is slower than one
played alone.

## Latency

1. **One game is one process.** The harness launches `gene_screen --games 1
   --jobs 1`, waits for it to exit, and takes the time between the two. The
   launch, reading the game's data, making the map, playing, and writing the
   rows are all in it. The game's own clock (`secs` in its rows) is kept
   beside it as `game_seconds`; the difference is what a game costs before
   its first turn and after its last.
2. **Twelve games, one after another.** Seeds `20261122000000` to
   `20261122000011`, the block the speed timeline's one-core reading plays
   (`docs/SPEEDUP_TIMELINE.md`). So the standard game's sequential run is
   that reading's twelve games, and its mean `game_seconds` is that reading.
3. **The fastest game is the figure.** It is also the luckiest: a game won
   on turn 120 is shorter than one that runs to the clock. So the middle
   game stands beside it (`median_seconds`), and the fastest game says the
   turn it ended on and how.

## Throughput

It is the games-per-minute test, unchanged
([`docs/GAMES_PER_MINUTE.md`](GAMES_PER_MINUTE.md)): one `gene_screen --jobs
1` worker on every core, each playing one game after another, a game counted
in the minute its rows reach the disk, a cold first minute and then the
measured ones. The harness calls that tool's own `play`. Games a second is
its games a minute over sixty.

The standard game gets three measured minutes, as its record runs have had. A
smaller game is over in seconds, so one measured minute already holds
hundreds of them.

A standard-game run that meets that test's terms for a record run (a worker
on every core, `--quiesce`, mains power, a clean stamped build) is written
to `data/performance/games_per_minute.json` as well, because it is one. The
speed timeline's every-core stop follows that ledger.

## The games

| Key | Game | `gene_screen` arguments |
| --- | --- | --- |
| `standard` | 6P Continents: six players and nine city-states on a 74x46 Continents map | none: its defaults |
| `tennis4` | 4P Tennis Ball: four players and six city-states on a 60x38 Tennis Ball map | `--players 4 --width 60 --height 38 --city-states 6 --map tenins_ball` |
| `duel` | 2P Pangaea duel: two players and three city-states on a 44x26 Pangaea map | `--players 2 --width 44 --height 26 --city-states 3 --map pangaea` |

All three are at Online speed, to a victory or to turn 250, every seat a
CIVVIS agent with a drawn genome, all victories on.

The standard game is the one every other benchmark on the Performance page
plays. The two smaller ones are Civilization VI's own rows for four players
and for two (`CIV6_MAP_SIZES` in `crates/civvis-rules/src/setup.rs`: Tiny and Duel), on maps the
site already plays them on: the fastest game on video is 4P Tennis Ball, and
the scoreboard's duels are 2P Pangaea. `tools/test_headless_benchmark.py`
holds the arguments to those rows.

## The two ways of taking a turn

| Mode | What it is | Threads for one game |
| --- | --- | --- |
| `sequential` | The game as the tournament plays it: one seat after another. | 1 |
| `simultaneous` | The fast self-play mode (`--turn-structure simultaneous`, [`docs/SIMULTANEOUS_TURNS.md`](SIMULTANEOUS_TURNS.md)): every seat plans its turn at once against the board as the turn began, and the plans are committed in seat order. | One a seat |

Simultaneous is a different game under the same rules, with the same agents.
A seat does not see what the seats before it did this turn. Its games do not
end on the same turn as the sequential ones from the same seed, so the two
latencies are of two games and are shown side by side, never as one.

Throughput is measured sequentially only. With a game on every core there is
no idle core for a second planner.

## A quiet machine

`--quiesce` is the games-per-minute tool's. For the length of the run it
holds the live Civilization VI game through the operator's Pause, switches
the CPU-headroom guard off, and stops compilers and other simulator batches.
It puts all of it back when the run ends, however it ends. If the harness
itself is killed:

    tools/games_per_minute.py --release <run directory>/quiesce.json

Every-core throughput needs it: the headroom guard parks batch work once the
host is busy, which this test makes it on purpose. One game on one thread
does not need it, and one game on six threads gains a little from it. Every
run records whether it was quiesced, the load before it, and what else was
taking processor time, so a figure taken on a busy host can be told from one
taken on a quiet one.

## Running it

    cargo build --release --features developer-tools --bin gene_screen
    tools/headless_benchmark.py --list
    tools/headless_benchmark.py --binary target/release/gene_screen --only latency
    tools/headless_benchmark.py --binary B --only throughput --quiesce --record
    tools/headless_benchmark.py --binary B --only latency --setup duel --quiesce --record

`--setup` and `--mode` choose games and ways of taking a turn, and may be
given more than once. `--games` is the games of a latency run (default
twelve) and `--minutes` the measured minutes of a throughput run.
`--record` appends every run to the ledger. A run is also kept in its run
directory (`runs.json`), recorded or not.

The binary stamps its rows with the commit of the tree it was built in, read
when it runs. A build made in a task worktree should be run with
`CIVVIS_COMMIT` set to the commit of `main` it was built from, so a recorded
run names a commit that stays on `main`.

## Reading the ledger

A run is one line of `runs`:

- `kind` is `latency` or `throughput`, `setup` the game's key and `mode` the
  way of taking a turn.
- A latency run has `fastest_seconds`, the fastest game (`fastest`: its
  seed, the turn it ended on, its victory, its own clock), `median_seconds`,
  the means, `ms_per_turn` by the games' own clocks, `threads`, and every
  game in `games`.
- A throughput run has `games_per_second` and every figure of a
  games-per-minute run.
- Both have the `machine`, the `build`, what the header says was `played`,
  and the `conditions`.

The Performance page shows each game's newest latency run of all twelve seeds,
so that its bars are of one build and of today's, and each game's record among
the every-core runs, the one with the most games a second
(`performance_page.headless`). For the standard game's
every-core figure it reads the games-per-minute ledger too, and the best full
self-play benchmark hour of the same machine
([`docs/SELF_PLAY_HOUR.md`](SELF_PLAY_HOUR.md)). Its first two tiles are the
two records over every game: the fastest latency and the highest throughput.
Every figure has its day, and where the throughput was set after the
latencies were timed the page says how far it has risen since.

A new record is a new run. Nothing is edited.

## The record

**Fastest latency: 0.24 s.** One 2P Pangaea duel, a seat at a time, won by
religion on turn 78 (2026-12-23).

**Highest throughput** is on the
[Performance page](https://civvis.ai/charts/civvis-performance/#perf-headless),
which reads it off the self-play benchmark hour every six hours. The two
smaller games have not been run on every core since 2026-12-10.

### Latency again, 2026-12-23

On an M4 Max (MacBook Pro, 16 cores, 128 GB, mains power), build
`6171766223`, main of that day, run once and recorded whole. The fastest of
twelve games and the middle one, with the middle one of 2026-12-10:

| Game | A seat at a time, one thread | Every seat at once |
| --- | --- | --- |
| 6P Continents | 2.14 s, middle 2.84 s (was 28.11 s) | 1.20 s, middle 1.44 s (was 8.84 s) |
| 4P Tennis Ball | 1.28 s, middle 1.84 s (was 14.20 s) | 0.95 s, middle 1.20 s (was 7.47 s) |
| 2P Pangaea duel | 0.24 s, middle 0.86 s (was 5.30 s) | 0.72 s, middle 0.86 s (was 3.06 s) |

- **The standard game is 9.9 times as fast, and its turn 7.7 times.** A turn
  went from 123.5 ms to 16.0 ms. The rest is a shorter game: the same twelve
  seeds end after 178 turns where they took 217.
- **It was not the machine.** The chip is the older of the two.
- **Planning at once is worth less than it was.** It was three times faster
  for the standard game and is twice now, on six threads. It uses 5.8 s of
  processor time a game against 2.9 s on one thread, where the two were
  level before. For the duel there is nothing left in it.
- **Launching costs half what it did.** 0.05 s for a duel, from 0.11 s fifty
  minutes before: the program reads its own file through the processor's
  SHA-256 instructions to name its build. It is a quarter of the fastest
  duel.
- **The fastest game says little.** Fifty minutes before, build `e3b38c4999`
  (also in the ledger) had the luckier standard game, 1.86 s, and the slower
  middle one, 3.21 s. The seeds are the same and the games are not, as a
  change to the AI plays them another way.
- **The machine was not quiet.** A live Civilization VI game and other
  sessions' work had 1.0 to 1.4 cores between them, and 1.9 to 4.2 fifty
  minutes before.

### The first runs, 2026-12-10

These were on an M5 Max (MacBook Pro, 18 cores, 128 GB,
mains power), build `0d32f97250`, main of that day.

**Fastest latency: 0.74 s.** One 2P Pangaea duel with both seats planning at
once, won by religion on turn 78.

**Highest throughput: 2.3 games a second.** 2P Pangaea duels on 18 workers,
138 a minute.

Latency, the fastest of twelve games and the middle one:

| Game | A seat at a time, one thread | Every seat at once |
| --- | --- | --- |
| 6P Continents | 14.20 s, middle 28.11 s | 4.63 s, middle 8.84 s, six threads |
| 4P Tennis Ball | 5.17 s, middle 14.20 s | 4.27 s, middle 7.47 s, four threads |
| 2P Pangaea duel | 2.52 s, middle 5.30 s | 0.74 s, middle 3.06 s, two threads |

Throughput, 18 workers:

| Game | Games a second | Games a minute | Turns a second | Middle game on its worker | Cores the workers had |
| --- | ---: | ---: | ---: | ---: | ---: |
| 6P Continents | 0.517 | 31 (32, 28, 33) | 108.9 | 33.9 s | 16.16 |
| 4P Tennis Ball | 0.75 | 45 | 145.0 | 23.1 s | 14.3 |
| 2P Pangaea duel | 2.3 | 138 | 417.3 | 6.5 s | 16.07 |

What they say:

- **The fastest game is a lucky one.** The 0.74 s duel ended on turn 78. The
  middle duel of the same twelve took 3.06 s, and the slowest 5.99 s. Read
  the middle game as what a game costs and the fastest as how low it goes.
- **Planning at once is about three times faster for the standard game.**
  The middle game goes from 28.11 s to 8.84 s on six threads, and a turn
  from 124 ms to 47 ms. A game uses 28.3 s of processor time across its six
  threads, against 26.7 s on one thread: the speed comes from spreading the
  work, not from doing less of it.
- **The two ends pull apart.** Six threads finish a standard game in a
  middle 8.84 s, so three such games at once on eighteen cores would be about
  0.34 games a second. One game a core gives 0.517. The machine finishes half
  as many games again when no game is in a hurry, and each of them takes
  nearly four times as long (33.9 s on its worker).
- **A smaller game is faster by less than its size.** The duel's map is a
  third of the standard one and it has a third of the players, and its middle
  game takes a fifth of the time. The four-player game takes half.
- **Launching the program costs about 0.12 s.** That is the time between a
  game's own clock and the stopwatch. It is nothing to the standard game and
  a sixth of the fastest duel.
- **The standard game's every-core run is the games-per-minute record**, 31
  where it was 24.33 (`docs/GAMES_PER_MINUTE.md`). Its sequential latency
  run is the speed timeline's new one-core reading, 26.8 s a game by the
  games' own clocks, where it was 34.5 s.
- **A quiet machine is a fifth faster for one game.** Three of the standard
  game's twelve were played again on one thread with the machine quiesced,
  for the speed timeline's game-alone reading: 28.6 s, 28.4 s and 15.2 s,
  where they took 35.1 s, 36.0 s and 18.9 s beside the live game. That run
  was not recorded here, being three games and not twelve.

How quiet the machine was:

- The every-core runs and both duel latency runs were taken with
  `--quiesce`, the live Civilization VI game held. Each hold lasted two to
  four minutes and the game played on afterwards.
- The standard and four-player latency runs were taken beside the live game
  and other sessions' work, which had 3.4 to 6.7 of the 18 cores between
  them. A quiet machine should beat them.
- The four-player every-core run had the least room: its workers got 14.3
  cores, where the other two got 16.1. It is one measured minute and is the
  figure most likely to rise on a second run.
