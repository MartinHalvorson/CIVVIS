# Simultaneous turns

`--turn-structure` names a rules variant of the turn cycle, chosen at setup
like a map script and recorded on the save. The stock regime — `sequential`
— lets each civilization act on the world exactly as the previous one left
it. The simultaneous regime freezes the world at the top of each game turn,
lets every seat plan its complete turn against that same snapshot, and then
commits the plans in seat order under the ordinary rules.

Nothing defaults to it any more. #1347 hard-committed the product to
sequential turns: every command surface — including the throughput ones,
`simulate`, `soak`, and a spectated `play` table, which used to default to
`simultaneous` — now starts a sequential game, as do a played game, every
rating instrument (`benchmark`, `tournament`, `league`, `elo`, `selfplay`,
`evolve` — the Glicko-2 table is a sequential-regime instrument) and
`TurnStructure::default()` itself, which is the anchor a field-less legacy
save deserializes through. The driver below is intact and supported, but it
is a research regime reached only by an explicit
`--turn-structure simultaneous`.

`gene_screen --turn-structure simultaneous [--planners N]` (2026-11-22) plays
the screen's own production players this way as a probe — the fast self-play
mode: one planner per major by default, the rows filled exactly as a sequential
batch fills them (`simultaneous::run_simultaneous_observed`), and the header
marked `turn_structure: simultaneous`, which makes the batch `legacy` to
`shape_of` and to `tools/genes.py`, so it never prices a gene. A six-major game
of the deployment genome took 8.7 s on four planners against 22-29 s
sequential, the same game at any planner count.

It exists for throughput. Roughly two thirds of simulator runtime is the
AIs' own deliberation (`docs/SIMULATOR_PERFORMANCE.md`), and under the
sequential regime that deliberation cannot be parallelized across seats,
because each seat's information set includes the previous seat's whole
turn. Freezing the information set at the top of the turn removes exactly
that dependency and nothing else: seat deliberation becomes independent
work, fanned across up to `--jobs` threads (`run_structured_jobs`).

The multi-worker cycle is *pipelined*: each engine phase is still strictly
serial in itself — one prepare walk, one commit cursor — but all three
phases run at once. A persistent prepare thread empty-forwards the rolling
world through the seats and ships each seat's private world to the planner
fleet the moment it is cloned; the fleet deliberates; and the simulation
thread commits every plan in turn-cursor order the moment it is available,
blocking only while the seat under the cursor is genuinely undecided.
Before the pipeline, the two serial phases ran back to back around the
fan-out and had come to dominate it — at 16 seats they were about 60% of
the parallel run's wall clock. Every planning world and RNG stream is
still fixed before its worker starts, and every commit decision reads
accumulated state (which seats are planned, each seat's actions), never
event arrival order, so the pipeline remains an execution detail:
`jobs = 1` and `jobs = N` produce byte-for-byte the same game and census
(tests: `parallel_planning_is_an_execution_detail`,
`pipelined_planning_is_an_execution_detail_on_eliminating_boards`). The
scoped seat-planner fleet and its prepare thread are started once for the
whole headless game; each request carries an owned private world. Under
`simulate`, a simultaneous game takes `--jobs` at the full batch default
(one per core) and skips the AIs' inner WorkPool, while sequential games
keep the intra-turn frontier pool with its measured knee of four. (Handing
the planning seats the leftover budget as a shared inner pool was tried
and rejected: pool-present AIs play differently than pool-absent ones —
`fleet_parallel` only promises equivalence across pool *sizes* — so it
would have made `--jobs` change the game, and it measured no faster.)

`soak` uses the same budget without nested oversubscription. If there are at
least as many games as jobs, it retains the ordinary one-game-per-worker
batch. If there are fewer simultaneous games than jobs, it starts only that
many outer games and divides the remaining worker budget among each game's
seat planners. Thus `civvis soak --games 1 --turn-structure simultaneous
--jobs 128` can use up to one worker per ready civilization instead of
silently running its one game's turns serially. The real ceiling is the number
of seats ready in a cycle: 16 civilizations cannot keep 128 planners busy,
but 64 simultaneous civilizations can use 64 independent planning workers.

## What it changes, and what it deliberately does not

A simultaneous game turn runs in two phases, both in
[`src/simultaneous.rs`](../src/simultaneous.rs):

1. **Plan.** One rolling clone of the world advances through the seats
   with *empty* turns — each seat's upkeep (unit refresh, growth, income,
   research settlement) runs in the stock order, but nobody acts. Each
   seat receives a private copy of that world, with a seat- and turn-keyed
   RNG stream (the same derived-stream discipline disasters and meteors
   use), and its AI plays its whole turn against the copy. The actions it
   applied there are its plan.

   The forward is *upkeep-only*: the rolling world and the seats' private
   copies carry a `PlanningRole` marking them as scaffolding, and their
   `EndTurn` closes shed the work nothing on the planning path reads —
   the every-seat sight sweep (headless planning reads sight live, never
   the swept caches; the sweep's one gameplay product, contact recording,
   still runs authoritatively at commit), the monopoly census, the wrap's
   world systems on the walk's way out, and everything past the cursor
   move on a seat's copy once its plan is harvested. The one observable
   consequence: a contact that would first arise *from mid-walk upkeep*
   (a levied or spawned unit appearing inside a frozen rival's sight)
   reaches planning worlds one cycle later than it used to; the committed
   game records it at exactly the same turn as before.
2. **Commit.** The plans land on the authoritative world in the same seat
   order, through the very same `Game::apply` calls a sequential game
   makes, each seat closing with the ordinary `EndTurn` so upkeep, the
   world-turn wrap, and victory checks run exactly where they always run.
   An id allocated **during** the cycle is local to its planning copy.
   If a rival buys a unit first, another player's new city or Builder can
   receive a different number. A private trace records each unit, city and
   spy at the end of the action that made it. The commit matches it only
   within the corresponding upkeep or successful order, by owner, kind and
   tile. Missing or ambiguous matches drop the dependent order. A settler
   must also reach its planned city site. The log records only the ordinary
   actions with their actual ids. Neither the trace nor the mapping survives
   the cycle, changes the allocator, or gives another seat a new observation.

   A planned action the world has outrun — the tile is now occupied, the
   target is dead, the city fell to somebody faster — simply fails
   `apply` and is **dropped, not reinterpreted**. A mandatory choice the
   plan never made (a captured city's fate) is resolved with the first
   legal answer and counted.

Nothing in `game.rs` branches on the regime for a committed action: the
authoritative world never carries a `PlanningRole`, so every committed
action goes through the ordinary rules in full, which is what buys the
guarantees below. The role branches exist only on the driver's scaffolding
worlds, which are discarded without ever being saved, replayed, observed,
or committed.

## Guarantees

- **The committed game is an ordinary game.** Its action log replays
  through a plain `apply` loop bit-for-bit (test:
  `a_simultaneous_log_replays_bit_for_bit`), saves round-trip, and the
  engine's determinism invariants — failed applies consume no RNG, one
  serialized stream — apply unchanged.
- **Same seed, same game** (test: `a_simultaneous_game_is_deterministic`).
- **The sequential game is untouched, and the anchor stays sequential.**
  A sequential game through the structured driver is byte-for-byte the
  game `run_game` plays (test:
  `the_default_structure_is_sequential_and_unchanged`), and
  `TurnStructure::default()` — what `GameOptions`, a field-less legacy
  save, and the Elo setup contract deserialize through — stays
  `Sequential`. Since #1347 no surface defaults to the regime at all
  (test: `the_turn_structure_default_is_the_callers_and_the_flag_still_wins`
  still holds: the caller's default is what applies, and an explicit flag
  still wins), so no save, played game, or rating ledger changes meaning.

## The census

Every simultaneous run reports a `SimultaneousCensus`: actions planned,
applied, and dropped (by action kind), plus rare-path counters (forced
mandatory resolutions, seats that could not be planned or were eliminated
mid-commit). `simulate` prints the full summary line; each `soak` line
carries `SIMUL drops=X/Y`. The drop rate is the regime's health
instrument: it is the price of planning against a frozen world, it should
be low and stable, and a rise is the first sign the regime is distorting
play. Read it before trusting any result measured in this mode.

## Boundaries

- **The regime is fixed at game start.** Changing the turn structure is a
  rules change, and a running world never changes its rules mid-game — the
  same commitment a map script makes, and the deliberate answer to "should
  a game be able to switch regimes in flight?" (no). The spectator's
  `Turns:` select therefore only ever starts a *new* game under the chosen
  regime ("Restart now", `/new`) or stages it for the automatic next game
  ("After this game", `/next-game-settings`); it never mutates the world in
  flight, and a resumed save keeps the regime it was created under.
- **A played game is sequential by construction.** A human seat is
  consulted live, one seat at a time, so `civvis play` without
  `--spectate` refuses the flag and `--resume` refuses a simultaneous
  save, rather than quietly stepping a simultaneous world one seat at a
  time. A *spectated* table has nobody at the keyboard: `civvis play
  --spectate` plays the regime as one whole planned turn per pace tick,
  the viewer's turn plate names it (`Turns:`) and carries the census,
  and `/new` / `/next-game-settings` accept `turn_structure` for
  spectated worlds only. A simultaneous exhibition game rates nobody —
  the league's Glicko-2 table stays a sequential-regime instrument.
- `simulate` and `soak` honor the option. `benchmark`, `tournament`,
  `league`, `elo`, `selfplay`, and `evolve` play sequential games, and
  their ledgers and corpora must not silently mix regimes: a simultaneous
  result is a result about a different game. The Elo setup contract pins
  defaults, so the ledger is unaffected while the default stands.
- `StrategicAi`'s internal rollouts model sequential play regardless of
  the outer regime; its speculation was already approximate and is not a
  correctness input.
- Within one turn, commit order is the stock ascending seat order, so an
  earlier seat's orders land first. Seat identity is seed-random under
  `randomize_civs`, which washes the priority out across a corpus; a
  rotating commit order is a possible follow-up if measurement shows it
  matters.

## Using it

```bash
civvis simulate --players 6 --seed 7311002      # sequential, like everything
civvis simulate --players 6 --seed 7311002 --turn-structure simultaneous
civvis soak --games 20 --turn-structure simultaneous
```

## Measured (2026-08-06, ci profile, shared host — directional)

One 74×46-class 150-turn online game, seed 7311002, wall clock:

| Players | Sequential | Simultaneous `--jobs 1` | Best simultaneous | vs sequential |
|---|---:|---:|---:|---:|
| 6  | 13.7s | 14.5s | **7.6s** (jobs 8) | **1.79×** |
| 10 | 42.4s | 48.6s | 28.1s (jobs 18) | 1.51× |
| 14 | 41.5s | — | 32.4s (jobs 18) | 1.28× |

Normalized output was byte-identical across jobs 1/8/18 at both measured
sizes, and the drop rate holds near 5% at every scale (94–96% of planned
actions applied). The advantage currently *shrinks* as seats grow: the
serial prepare walks one empty `EndTurn` per seat per cycle, each touching
the whole world, so its share rises with seat count. Making that forward
cheaper (an upkeep-only step, or preparing seats concurrently) is the
standing follow-up if very large games are the goal. A 20-paired-seed
semantics A/B (drop rate 3.6–5.7%, city counts indistinguishable, no
seat-0 advantage, religious closes rarer) is recorded in
`~/civvis-turn-structure-ab-preregistration.md`.

### 9985WX scheduling validation (2026-08-06, ci profile)

The local validation host is an AMD Ryzen Threadripper PRO 9985WX (64 physical
cores / 128 logical CPUs). A 16-civilization, 64×40, zero-city-state,
100-turn simultaneous game at seed 7,311,002 produced the same normalized
`simulate` SHA-256 at jobs 1 and 16:

```text
99a53801956a1d9407848371ab5c23d58a5349acb2d9d2990bff1f597fd62b71
```

The job curve was 10.34s at one planner and 4.60s at 16 planners (2.25×).
At 32 civilizations / 40 turns on the automatic map, the same comparison was
17.28s versus 9.50s (1.82×), again with identical state and census. The
persistent fleet is performance-neutral versus the old transient fan-out on
the 16-seat `simulate` workload itself; its important throughput change is
that `soak` now reaches the seat frontier when the game batch is narrow.

For the 16-civilization one-game soak above with `--jobs 16`, current `main`
spent 10.26s because its only outer game worker ran its seats serially. This
change completed in 4.55s (2.25×). Both normalized soak reports hash to:

```text
1a8a2d18591f551812bcd0224f3132c13b0998b0347bf1e51daae1846d2b56dc
```

These are local directional measurements, not a promise that every map shape
has the same knee. Always use an explicit `--jobs` when calibrating a new
machine or player count, and compare normalized reports before trusting a
throughput result.

### 9985WX pipeline validation (2026-08-07, ci profile)

Phase timing on the 16-seat workload above showed the parallel run
spending ~1.5s in the serial prepare walk, ~2.2s in the serial commit, and
~2.2s of wall on deliberation — the two serial phases, run back to back,
had come to dominate the fan-out they bracket. The cycle was therefore
pipelined (persistent prepare thread, streamed planning worlds, in-order
commit on arrival), and the headless runner stopped re-syncing the
narrated war ledger per action, matching `run_game`. Interleaved
binary-vs-binary A/B on this host, 16 civilizations, 64×40, no
city-states, 100 turns, seed 7,311,002, `--jobs 16`:

| Binary | Wall clock (interleaved runs) |
|---|---:|
| before (#1326) | 5.35s / 5.48s / 5.52s |
| pipelined | **4.04s / 4.08s / 4.13s** (~1.33×) |

A heavier table — 32 civilizations with stock city-states on the
automatic map, 40 turns, `--jobs 32` — went 148.6s/150.1s before to
132.3s/133.7s pipelined (~1.12×; that workload is deliberation-bound, so
the serial phases the pipeline hides are a smaller share of it). The
normalized output of the two binaries is identical at both sizes, which
also confirms the war-ledger skip is invisible to reports and saves.

Normalized `simulate` output stays byte-identical across `--jobs 1/16/32`
on the pipelined driver: the pipeline is scheduling, not semantics. The
prepare walk and the commit cursor are now the two irreducible serial
chains, and the prepare walk is the slightly longer one — an upkeep-only
forward (touching only the seat being opened, rather than one whole empty
`EndTurn` per seat) remains the standing follow-up for very large tables.
The sequential regime's intra-turn knee was re-measured on this host and
holds at four: 16-civilization 50-turn sequential runs at `--jobs` 4/8/16
land at 3.4s/3.2s/3.3s, within host noise of one another.

### 9985WX scaffold shedding (2026-08-07, ci profile)

Phase timing on the pipelined driver (16 civilizations with stock
city-states, 64×40, 100 turns, seed 31337, `--jobs 16`, ~48 planning
seats per cycle) split an 8.7s wall into: 6.2s prepare-thread closes,
5.2s commit-thread closes, 2.3s commit waiting on plans, 0.9s applying
them — and 18.7s of aggregate worker deliberation that 16 workers cover
in ~1.2s. The closes, not deliberation, were the wall: per boundary the
engine ran one every-seat sight sweep (`refresh_all_visibility`, the
single largest cost at 7.6s across all worlds), the next seat's full
upkeep, and — once per cycle on a world about to be discarded — the whole
world-turn wrap. That scaffolding is now shed (the upkeep-only forward
above), the sweep's per-viewer suzerain poll is memoized for the duration
of any sweep (an every-major envoy scan per city-state per viewer
otherwise), and the same workload lands at **7.0s**, with the prepare
thread down to 2.2s of closes and the commit — the authoritative chain —
left as the pacing serial phase. Full 500-turn budget on the same table:
104.2s → 98.0s. The census stayed byte-identical to the pre-change binary
across seeds 31337/7/12345 at 100 turns and across the full 500-turn run,
so the theoretical mid-walk-contact timing shift has yet to fire on any
measured seed.

What remains on the serial floor, per 100 turns of this table: ~2.8s of
authoritative sight sweeps (contact recording at commit boundaries),
~1.5s of authoritative upkeep, ~0.9s of applies — the committed game's
own state evolution. The sight floor is now addressed by a per-seat vision
input stamp and compact immutable `TileBits` frame. The stamp covers the
map/city sight geometry, each viewer's units and owned rings, suzerain
city-state rings, spies, shared-viewer set, and mirrored host sight. Turn
timestamps remain a publication input but do not evict a frame whose sight
sources stand still; moving a source or changing geometry does. The same
frame is used by refresh publication and read-only visibility consumers, so
sequential and simultaneous boundaries share the optimization.

City infrastructure upkeep now follows the same derive/reduce/apply shape:
each `process_city` derives its post-completion district/building charge, the
turn reducer sums those stable per-city answers, and the existing unit and
nuclear charges are applied afterward. A rare wonder that grants a building to
an earlier city returns a correction to the ledger, so the optimization does
not change the stock city-order semantics.

### The same change on 18 CPUs (2026-08-08, ci profile)

Scaffold shedding was re-measured before merge on an Apple M5 Pro laptop
(18 logical CPUs) against a binary built from that day's `main`,
alternating paired fixed-seed runs, candidate first, machine warm. The
size of the win depends heavily on how many cores there are to hide the
serial chains behind:

| Workload (16 civs, stock city-states, 64×40, `--jobs 16`) | main | shed | wall | CPU |
|---|---:|---:|---:|---:|
| simultaneous, 100 turns, seed 31337 | 6.68s / 25.82s CPU | **6.28s / 22.40s** | 1.06× | −13.2% |
| simultaneous, 300 turns, seed 12345 | 66.21s / 259.45s CPU | **65.67s / 226.09s** | 1.01× | −12.9% |
| sequential, 100 turns, seed 31337 | 12.89s / 17.63s CPU | **12.76s / 17.08s** | 1.01× | −3.1% |

The CPU reduction — the work actually removed — is stable near 13% and is
the host-independent number. Wall-clock gain is not: with 18 CPUs rather
than 128, seat deliberation is a much larger share of the wall, so
shedding serial scaffolding converts to far less wall time than the 1.24×
the 9985WX measured, and by 300 turns it is inside noise. Sequential runs
pick up the suzerain memo alone, worth about 3% of their CPU.

Every normalized report above was byte-identical between the two binaries,
as were `--jobs` 1/16/32 on the candidate and a four-game simultaneous
soak's whole report (drops 1.4–1.9%, no aborts).

Before comparing regimes, run paired seeds both ways and read the drop
rate alongside the outcome distributions — one seed is never a result.
