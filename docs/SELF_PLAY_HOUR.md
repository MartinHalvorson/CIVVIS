# The self-play benchmark hour

What the self-play tournament on one machine finishes in one hour, taken
every six hours.

The project owner asked for it on 2026-11-24: "we should be benchmarking
civvis self-play tournament games as well. maybe every 6 hrs or so we can do
1 hr of civvis self-play games on this machine". The machine is the one that
plays the verification games in Civilization VI and the self-play tournament
both.

It is the self-play side of the
[computer control benchmark](CONTROL_GAME_TIME.md), and its readings go to
the same place: the `ledger` branch, where the site reads them when it is
published.

## What an hour is

`tools/self_play_hour.py run` watches the tournament that
`tools/continuous_batch_scheduler.py` plays
([how that is run](CONTINUOUS_BATCH_OPERATIONS.md)) for sixty minutes and
reads what it finished in that time.

It starts and stops nothing. The games are the tournament's own: six CIVVIS
agents and nine city-states on a 74x46 Continents map at Online speed, to a
victory or to turn 250. They count for the tournament as every game of it
does.

So a reading is what this machine delivered in that hour, beside everything
else it was doing. The scheduler's governor holds the tournament's workers
back while Civilization VI is playing and while other heavy work runs, and an
hour taken then has few games. The reading carries the conditions it was
taken under, so that an hour can be read for what it was.

## Which games an hour counts

A row of the tournament carries no finish time. But a batch's rows file,
`batches/<batch>/rows-continuous.jsonl`, is only ever added to, and a
finished game's six rows are written to it in one piece, in finishing order.

So the games of the hour are the rows between the file's length when the
hour began and its length when it ended. A game is a seed, and its first row
is the game.

| Case | What is read |
| --- | --- |
| One batch through the hour | The rows between the two lengths of its file. |
| The batch was cut during the hour | The rest of the first batch's file, any batch played whole in between, and the start of the last one's. |
| The hour began or ended while a game's rows were being written | Whole lines only. A line cut at the start is skipped, and one cut at the end is left for the next hour. |

## The reading

One JSON object on one line.

| Key | What it is |
| --- | --- |
| `taken` | The moment the hour began, UTC. |
| `minutes` | How long it ran by the wall clock. More than sixty if the machine slept, or if the hour ran on (below). |
| `asked` | The minutes it was asked to watch. Readings from before 2026-11-25 have none. |
| `games`, `games_an_hour` | The games finished, and that count scaled to an hour. |
| `p` | A game's wall-clock seconds at the 10th, 50th and 90th percentile, nearest rank. They include time a worker was held by the governor, so they are long on a busy machine. |
| `spans` | From 2026-12-23: the same games counted by how long they took, forty spans of time to a tenfold: span `i` is 10^(i/40) seconds up to 10^((i+1)/40). |
| `cpu_a_turn`, `cpu_a_game` | The middle game's processor seconds for one turn and for the whole game, by the game thread's own clock (`cpu_secs`). The machine's load does not stretch these. |
| `turns` | The middle game's length. |
| `workers`, `running`, `cores` | The tournament's workers, how many were running, and the cores they were given. |
| `host_busy`, `load` | The share of the whole machine in use, in percent, and the one-minute load. |
| `civ6`, `battery` | The share of the hour Civilization VI was running, and the share on battery. |
| `reserved` | Whether the hour was set aside for self-play. `false` for an hour taken beside the machine's other work. |
| `build`, `batch` | The tournament's source commit and batch. |
| `host`, `machine`, `machine_cores` | The machine. |
| `charts` | From 2026-12-09: the hour's games as the self-play charts read them. `seats` is the seats counted; `city2` and `city3` (the turn of a seat's second and third cities, 0 for never), `religion` (`1` founded, `0` not) and `civs` each give `[seats, wins]`; `endings` gives, per victory, the games that ended on each turn. `endings_allowed` gives the same for each set of victories the games allowed, under the ones that were off (`none`, `diplomatic`, `diplomatic+religious`), in an hour that had a game with one off. Win Analytics draws the sets apart from them (`beta/research_page.py` `allowed_windows`). Only batches of the charts' table (`SETUP`: six players, Continents, Online speed, 250 turns, every seat an agent) count. Civ Analytics reads the seats past its snapshot, a batch a week (`beta/civs_page.py` `hour_batches`). |

`running`, `cores`, `host_busy`, `load`, `civ6` and `battery` are means over
samples taken every thirty seconds, from the scheduler's own `status.json`
and the system.

`cpu_a_turn` is the figure that follows the code. `games_an_hour` follows the
code and the machine's day together.

## Where a reading goes

1. **The journal.** Every reading is appended to `self-play-hours.jsonl` in
   the scheduler's state directory, before anything else.
2. **The ledger.** `run --record` then adds every line of the journal the
   branch lacks to `benchmarks/self_play_hours.jsonl` on the `ledger`
   branch, oldest first.

The push is the one `tools/civ6_ladder.py` publishes a run with: a commit on
the branch's tip, built in a scratch index, pushed as a fast forward. The
branch moves with every finished verification game. A push that loses that
race reads the tip again and rebuilds, three times at most, and is never
forced. A reading already on the branch is never rewritten.

A publish that fails leaves the journal as it is. The next hour's publish
sends both, and `self_play_hour.py publish --state-dir DIR` sends them at any
time.

## An hour the tournament was held through

The scheduler's governor stops the tournament's workers while the machine is
busy. It can stop all of them for an hour.

The first scheduled hour did that. It was taken at 20:00Z on 2026-11-24: no
worker was running at any sample, the load averaged 17.3, and one game
finished. Its line on the ledger reads 36.3 processor seconds a game. The
hour before it read 57.1 from 161 games. Nothing about the simulator had
changed. One game is not a reading of a game.

Three rules follow.

- **A scheduled hour runs on until it has games.** An hour that ends with
  fewer than twenty finished games (`--min-games`, `LEAST_GAMES`) keeps
  watching until twenty have finished. It stops at four hours in all
  (`--max-minutes`, `LONGEST_MINUTES`), two hours before the next is due.
  `minutes` is then the whole time watched and `games_an_hour` the rate over
  it. `run` by hand watches exactly its minutes unless told `--min-games`.
- **The page takes no game time from an hour with fewer than five games.**
  `beta/self_play_hours.py` calls such an hour `thin` (`MIN_GAMES`). It keeps
  the hour, its count, its rate and its conditions, and leaves `p`,
  `spans`, `cpu_a_turn`, `cpu_a_game` and `turns` empty. The 20:00Z line stays on the
  ledger as it was written and is read this way.
- **The page leads with the best `full` hour.** An hour is full when the
  workers kept at least half of the processors busy and finished a hundred
  games. The one that finished the most is CIVVIS Performance's self-play
  speed and throughput
  ([The benchmark hour](SPEEDUP_TIMELINE.md#the-benchmark-hour)).

## Running it

```bash
# One hour now, with its reading on the ledger:
python3 tools/self_play_hour.py run --state-dir ~/civvis-runs/<state> --record

# One RESERVED hour now (holds verification between games, waits for any
# in-flight Civilization VI game to finish, records reserved=true, always
# releases the hold on exit):
python3 tools/self_play_hour.py run --state-dir ~/civvis-runs/<state> --reserved --record

# Check whether a reserved-hour hold is currently active (exit 0 active, 1 idle):
python3 tools/self_play_hour.py hold-status

# Every six hours, by launchd, at 02:00, 08:00, 14:00 and 20:00 local time,
# each hour running on to twenty games within four hours (add --reserved to
# hold the verification lane between games for each scheduled hour):
python3 tools/self_play_hour.py install --state-dir ~/civvis-runs/<state> --host <fleet name>

python3 tools/self_play_hour.py show        # the readings on the ledger
python3 tools/self_play_hour.py uninstall
```

`install` writes `~/Library/LaunchAgents/com.civvis.self-play-hour.plist` and
loads it. `--host` is the machine's canonical name in `docs/MACHINES.md`,
which every reading the job takes is filed under. The job only watches, so it runs as a background process. Its log
is `~/Library/Logs/civvis-self-play-hour.log`. Run it from the checkout that
the synchronization service keeps at `origin/main`, so the job follows the
tool as it changes.

## An hour set aside (`--reserved`)

`tools/self_play_hour.py run --reserved` automates the between-game hold
handshake so self-play can be benchmarked without Civilization VI competing
for the machine and without interrupting a game in play:

1. **Atomic between-game hold with TTL + PID fail-safe.** `--reserved`
   atomically writes `~/.civvis-self-play-reserved.json` (overridable via
   `CIVVIS_SELF_PLAY_RESERVED_FILE` or `--hold-file`) carrying its PID and
   expiry timestamp (`expires_epoch`). Both `tools/ops/civvis-game-supervisor.sh`
   and `tools/civ6_civvis_climb.py` check `self_play_hour.py hold-status`
   strictly **between games** — never interrupting a game in progress. When a
   hold is active, the supervisor stops any background next-head prebuild and
   waits cleanly without triggering stall escalation. If the holder crashes or
   its TTL expires, `hold-status` fails open (exits 1) so verification can never
   be wedged permanently.
2. **Wait for in-flight games and lift governor ceiling.** Before starting the
   benchmark stopwatch, `--reserved` polls until Civilization VI exits (up to
   `--wait-civ6-minutes`, default 90 min, aborting cleanly if exceeded) and
   then waits for `continuous_batch_scheduler.py`'s Civ VI `--beside-linger`
   foreground throttle to clear (`--wait-governor-minutes`, default 6 min).
   `continuous_batch_scheduler.py`'s `CpuGovernor` watches the same
   `~/.civvis-self-play-reserved.json` file (verifying schema, unexpired TTL,
   and live PID): while Civilization VI is still finishing its in-flight game,
   the Civ VI `--beside` cap still protects it; as soon as Civilization VI
   exits, the governor clears the stale Civ VI linger immediately, raises its
   CPU ceiling to `--reserved-cpu-ceiling` (default `95%`) and lifts its base
   `--machine-load-ceiling` (or applies `--reserved-load-ceiling`), and drops
   cleanly back to the normal background ceiling as soon as the reservation
   expires or clears (use `--no-reserved-boost` to opt out).
3. **Always release and record.** The hold is released in `finally:` (verifying
   PID ownership so a concurrent holder is never clobbered), and the reading is
   recorded with `"reserved": true`.

What remains an operator decision on the continuous batch service plist itself:

- **Launchd scheduling class.** The tournament service's launchd `ProcessType`
  (`Standard` vs `Interactive`, [measured](CONTINUOUS_BATCH_OPERATIONS.md)) is
  fixed when that service starts. Dedicated peak-throughput hosts use
  `ProcessType Interactive`; shared live-game hosts opt into scheduled reserved
  hours via `self_play_hour.py install --reserved`, while
  `continuous_batch_scheduler.py` dynamically lifts and restores its CPU/load
  ceiling across each reserved window automatically.
