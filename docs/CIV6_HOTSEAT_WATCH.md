# Watching the CIVVIS seats play (`--watch`)

> **Want to play against CIVVIS AI in Civilization VI?** You do **not** need
> any command below. For Single Player, subscribe to the free
> [CIVVIS AI fix Steam Workshop mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI
> rules (no modded units or balance changes), 100% offline inside Civ VI (not an
> LLM), proven beating Lv 8 Deity with zero AI bonuses, no separate app needed.
> This page documents the optional `--watch` mode used to record or inspect
> Hot Seat AI turns step by step.

`tools/civ6_hotseat.py --watch [SECONDS]` makes a Civilization VI hot seat game
watchable. Every CIVVIS seat's turn is played one action at a time, from that
seat's own view, with the camera on each action and every action named on
screen. Without the flag a seat's whole turn is over in about a second, and its
units all start moving at once.

```
# Nobody at the Mac: three CIVVIS seats play each other, slowly enough to follow
civ6-hotseat.sh --self-play --players 3 --watch --tag watch-<utc> --no-notify

# You play seat 0 and watch every CIVVIS turn between yours (no cover)
civ6-hotseat.sh --players 4 --name dev --watch 2 --tag watch-dev-<utc> --no-notify

# Afterwards: every seat's turn side by side, and every action, per turn
python3 tools/hotseat_watch.py ~/civvis-civ6-runs/hotseat/<tag>
```

## What is on screen

**One CIVVIS window** (since 2026-12-29), on the right under the score panel:
the turn and the leader, which CIVVIS player it is, and the turn so far, newest
last: `Policies: out Agoge; in God King`, `Uruk builds Settler`, `Scout moves 3
tiles`. The game's own yield icons are on in every CIVVIS seat's turn.

`--watch-all-panels` adds the four other panels:

| Where | What |
|---|---|
| Top, under the game's bar | Whose turn: `Turn 23 · Hammurabi of Babylon · CIVVIS 2 (holy)`, the stripe in that civ's colour |
| Bottom centre | The action happening now: `Archer fires on Barbarian Spearman`, `Settler heads for Uruk`, `Warrior moves 3 tiles`, with `action 4 of 11` under it |
| Centre, as a card | A change of policies or government: what went **out** and what came **in**, by name. A policy put in an empty slot shows "(an empty slot)" under out; one taken out shows "(left empty)" under in. The card is as tall as its longer column |
| Top centre, at the end of a round | **Every seat's turn side by side**, yours included: research, civic, government, policies in and out, cities founded, what each city started building, wars declared and peace made, envoys sent, pantheon and religion founded, gold and faith spent, units moved / new / lost (a Settler that founds, a Builder's last charge: used) |

A seat's turn follows the order a person plays one. First come the choices the
frame made that are not a unit's: research, civic, government, policies, each
city's production, a city founded, a unit bought, a war declared or peace made,
envoys sent, a pantheon or religion founded, gold or faith spent. Each is read
off the board, so an order the game refused is never named as done, and each gets a beat, with the
camera on the city where there is one. Then the units, one at a time: the
camera goes to the unit and the caption names the action. The order goes out
a moment later, and the next unit waits until this one has finished moving.

During your own turn the list on the right fills in the same words: what you
researched, built, slotted and spent, and each unit you moved. The board is
read once a second (`HotseatWatchMine`). So a turn reads the same for you and
for every CIVVIS seat, on screen and in the log.

The side-by-side panel ("sync", with `--watch-all-panels`; the log always has it) reads your turn and each CIVVIS seat's turn
the same way, from the board at the turn's start and end. It appears when your
next turn begins, or, with nobody at the Mac, when the first seat of the next
round begins. `--no-watch-round` turns it off.

## Pace

`SECONDS` (default 1.5, from 0.5 to 6) is about how long one action takes.
A seat with many units is sped up, so its turn stays near 75 seconds, but never
below 0.35 s an action. A long walk takes as long as the walk itself, up to
3 s, before the next unit starts. The seat watch's long-turn rule
(`SeatLongTurnSeconds`) waits 600 s instead of 180 under `--watch`.

## What it changes and what it does not

- **The same orders, in the same order per unit, with every check the order
  queue makes.** Only the timing changes. Every unit's first order goes
  through the queue (`CivvisPace.routes` in `CivvisControlAgent.lua`) instead
  of out of `applyOrders` at once. If that first order is refused, the rest of
  that unit's orders are refused by name (`queue_prior_refused`), as they are
  without the flag. The `orders` record therefore counts unit orders under
  `orders_queue` rather than in `applied`.
- **No cover.** With a person at the table, the CIVVIS turns are shown (their
  fog, their cities). Your own hand-over is still pressed for you.
  `--fast-animations` and the see-through wait (on by default) are set aside,
  because they hurry or hide those turns.
- Ticks spent waiting on the pace do not count against `OrderQueueMaxTicks`,
  which bounds stalls, not pacing. Every wait the watch adds is bounded by a
  clock. If the overlay never clears its busy flag, it holds nothing past 20 s
  (`HotseatWatchBusyMax`).
- The overlay (`CivvisWatch.lua` / `.xml`) takes no click or key, issues no
  order and changes no setting. It reads the board, moves the camera and draws
  text. It is installed only in a `--watch` game. The person-facing
  `--manual-lobby` install and the Workshop build never carry it.

## Records (the run's events)

| kind | when | fields |
|---|---|---|
| `watch_armed` | the overlay loads | pace, budget, round, seats, people |
| `watch_seat_begin` | a CIVVIS seat's turn starts | pid, turn, banner |
| `watch_beat` | a non-unit change shown (or, `unshown`, one the turn ended before showing; `mine` for the person's own) | pid, turn, text, card, unshown, mine |
| `watch_action` | a unit action shown | pid, turn, unit, verb, from, to, text |
| `watch_seat_turn` | any seat's turn ends (the person's too) | pid, turn, name, person, gov, line, moved, new, lost, used, research, civic, policies_in, policies_out, founded, builds, diplomacy |
| `watch_round` | the side-by-side panel shown | turn, seats, lines |

Every record also carries `ui`, the game's own clock (`UI.GetElapsedTime`).

`tools/hotseat_watch.py <run_dir>` prints them per turn. `--chapters` prints
chapter lines for a recording.
