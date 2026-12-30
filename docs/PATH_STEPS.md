# The path through one game

> **Plain-English overview:** A full Civilization VI game consists of thousands
> of individual turns and unit/city decisions. This document explains how
> [CIVVIS Performance](https://civvis.ai/charts/civvis-performance/#perf-path)
> tracks the total computational steps and memory footprint of a complete
> simulated match so AI self-play testing stays fast. Just want to play against
> CIVVIS AI yourself in Single Player? Subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI
> rules (no modded units or balance changes), 100% offline inside Civ VI (not an
> LLM), proven beating Lv 8 Deity with zero AI bonuses.

How many steps one game of CIVVIS is, how big that is, and how few steps it
could be.

The project owner asked for it on 2026-11-24: "we should try to reduce the
path of civvis through civ 6 down to the computatoinal irreducability and
should have a chart tracking the size/num of steps."

The chart is on the
[CIVVIS Performance page](https://civvis.ai/charts/civvis-performance/#perf-path).
The readings are `data/performance/path_steps.json`, and
`tools/path_steps.py` takes them.

This page is about the path. The other half of the same question, the
smallest state a game can be played from, is
[`docs/CORE_STATE.md`](CORE_STATE.md).

## What the path is

A game is one function applied over and over: `next(world, action) -> world`.
The **path** is the list of actions it was applied to, from the first turn to
the end. The engine keeps that list as it plays (the action log), so the path
is counted, not estimated.

A **step** is one action in the log: a unit moves one hex, a city is told
what to build, a seat ends its turn.

A step is **reducible** if the game reaches the same final world without it,
either dropped or folded into its neighbours. The irreducible path is what is
left when no step can go. Nobody can compute that minimum for a game this
size. What can be done is to find a class of steps that can go, show by
replay that the world comes out the same, remove it, and count again. The
chart tracks that count.

## What a reading counts

`tools/path_steps.py` plays whole games with `civvis core-probe record`: six
players on Continents at Online speed, 250 turns at most, the stock agent on
every seat. The seeds are fixed (the games-per-minute benchmark's), so two
builds are counted on the same worlds. A reading is the mean over its 24
games, with that mean's standard error (`steps_error`,
`instructions_error`): one game of the build of 2026-12-23 took 32,583 steps
and another 72,933. It stands on the day its build was committed (`built`),
so a past build can be counted at any time.

| Figure | What it is |
| --- | --- |
| Steps | The actions in the log. |
| Bytes | The log written down, each action as compact JSON. |
| Walks | A unit's consecutive one-hex moves inside one seat's turn are one walk. |
| A walk as one step | The steps there would be if every walk were one step: `steps − one-hex moves + walks`. |
| Instructions to play | What the processor retired to play the game, agents and rules together. |
| Instructions for the path alone | The same actions applied to the same opening world with no agent in the loop. |

The path is the same on any machine for a given build and seed. The
instructions and the seconds belong to the machine. Instructions do not move
with how busy the machine is, which seconds do.

The path alone is measured with `civvis core-probe ablate` stopped at once.
That is two replays of the whole game and nothing else, so the figure is half
of what it retires. The probe holds the first replay against the world the
game itself ended on. A reading is recorded only if no action was refused and
nothing differs but the agents' own notes among the players' counters
(`commit:made`, `raid_wars` and the like), which the agents write outside any
action. Which keys are notes is the engine's own list, `is_agent_note` in
`src/game.rs`, and the tool reads it from the source.

The replay updates what each seat sees once a turn, at its end, because that
is how an agent plays it (`with_deferred_visibility`). Until 2026-12-23 it
did so after every action. That made the path look dearer than it is (4.3
billion instructions against 3.6, on the same 24 games of one build), and in
two of those games a seat met a rival or saw a tile in passing that it had
not in the game.

## The readings

Five builds, counted on 2026-12-23 on the same 24 worlds. "±" is two standard
errors.

| Built | Build | Steps in one game | A walk as one step | Instructions to play | The path alone |
| --- | --- | ---: | ---: | ---: | ---: |
| 2026-11-24 | `f55bc35436` | 70,569 ±5,196 | 48,508 | 170.0 billion ±15.2 | 21.3 billion |
| 2026-12-01 | `7fe2927824` | 69,855 ±5,466 | 47,820 | 160.2 billion ±14.3 | 19.5 billion |
| 2026-12-08 | `f2c66b94cf` | 68,213 ±4,542 | 47,357 | 139.0 billion ±10.6 | 15.2 billion |
| 2026-12-15 | `3e0b7f03c9` | 67,317 ±2,416 | 47,462 | 43.0 billion ±2.2 | 5.6 billion |
| 2026-12-23 | `17239ef221` | 60,274 ±4,278 | 42,814 | 25.2 billion ±2.1 | 3.6 billion |

Between the first and the last a game takes 15% fewer steps and 85% fewer
instructions. The steps came down on their own: nothing was removed from the
path on purpose, and the agents play a different game than they did. From one
week to the next the change in steps is inside the margin. The instructions
fell for the agents' deciding and for the rules alike, most of it between
2026-12-08 and 2026-12-15.

The first reading, on 2026-11-24, was three games: 80,347, 66,935 and 78,536
steps, a mean of 75,273. The same build played the same three games again on
2026-12-23, step for step. Its 24 games replace them, because three left the
mean 7% too high.

Nearly three quarters of the path is units walking one hex at a time (the
build of 2026-12-23, over 238 turns, 253 steps a turn, 2.37 MB written down):

| Kind of step | Steps | Share |
| --- | ---: | ---: |
| One-hex moves, in 25,987 walks | 43,447 | 72% |
| End of turn | 3,687 | 6.1% |
| Fortify | 2,944 | 4.9% |
| Choose what a city builds | 1,441 | 2.4% |
| Slot a policy | 1,197 | 2.0% |
| Take a policy out | 1,109 | 1.8% |
| Ranged attacks | 778 | 1.3% |
| The other 54 kinds | 5,671 | 9.4% |

## What can go, in the order the reading shows it

Nothing has been removed on purpose yet. This is the plan the readings support.

1. **A walk as one step.** 29% of all steps are the second and later
   hexes of a walk already begun. The engine already has a go-to action
   (`move_to`), and the agents use it for under one step in a hundred. Worth
   at most 17,460 steps a game. It is an upper bound, and it cannot be had by
   rewriting a finished path. Tried on one recorded game on 2026-11-24:
   every walk replaced by one go-to to its last hex (80,347 steps down to
   53,308), then replayed. The replay left the game at its 274th step, on
   turn 6, where a unit walks out and back to look around and the go-to is
   refused as "already there"; from there the two games are different games.
   A go-to also picks its own route, which need not be the route the hops
   took. So the saving has to come from the agents choosing to go to a tile
   where they do not need what the hops in between show them, and the count
   after that change is the real figure.
2. **Steps that change nothing.** A fortify order to a unit already
   fortified, a policy slotted and taken out in the same turn. The log cannot
   show these: it needs the engine to compare the world before and after a
   step. That is the next thing to add to the probe, and it gives the first
   real count of steps that can simply be dropped.
3. **Policy cards.** Slotting and taking out are 2,306 steps a game, about
   ten a turn. Some of that is a seat rebuilding its whole government to
   change one card.
4. **End of turn.** One per living seat per turn, majors and city-states
   alike. This is the skeleton of the game and it stays.

The instructions tell the other half. Six sevenths of the work of a game is
the agents deciding what to do, and one seventh is the rules doing it. So the
path itself costs about 3.6 billion instructions, and fewer steps and cheaper
rules lower that. The deciding is a separate lever: it is what the speed work
in [`docs/SIMULATOR_PERFORMANCE.md`](SIMULATOR_PERFORMANCE.md) pushes on.

## Taking a reading

```bash
cargo build --release --bin civvis
tools/path_steps.py --binary target/release/civvis            # measure and print
tools/path_steps.py --binary target/release/civvis --record   # and add the reading
```

The 24 games take about a minute on one core. `--games N` plays more or
fewer. `--summarise DIR ...` counts games already recorded with
`civvis core-probe record`.

A recorded reading needs the build's commit (the binary's source tree, or
`--commit`), the standard seeds, and replays that come out the same. Take one
after any change meant to shorten the path, and whenever the agents change
how they move. Give a past build its own `--commit`, and take the reading with
that build's own source tree beside it: the list of agents' notes is read from
there.

On macOS the instructions come from `/usr/bin/time -l`. Elsewhere a reading
has the steps and the bytes and leaves the instructions out.
