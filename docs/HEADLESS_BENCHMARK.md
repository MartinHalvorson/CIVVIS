# The headless benchmark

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
and for two (`CIV6_MAP_SIZES` in `src/setup.rs`: Tiny and Duel), on maps the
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

The Performance page shows each game's record among the runs: the latency run
whose fastest game took the fewest seconds, and the throughput run with the
most games a second (`performance_page.headless`). For the standard game's
every-core figure it reads the games-per-minute ledger too. Its first two
tiles are the two records over every game: the fastest latency and the
highest throughput.

A new record is a new run. Nothing is edited.

## The record

RECORD
