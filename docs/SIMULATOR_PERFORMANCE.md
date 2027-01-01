# Simulator performance

> **Plain-English overview:** Historical engineering notes on profiling and
> speeding up the CIVVIS Rust simulator so strategies can be tested across far
> more games. For current live speed numbers, see
> [CIVVIS Performance](https://civvis.ai/charts/civvis-performance/); to play
> against the resulting zero-cheat AI inside normal Civilization VI (no modded
> units or balance changes, 100% offline, not an LLM), see
> [Steam Mod: CIVVIS AI fix](https://civvis.ai/steam-mod-civvis-ai-fix/).

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

This note records the July 2026 simulator profile, the changes kept from that
work, the production-catalog follow-up, and the next optimization targets.

## Compare two tournament engines

Use two `gene_screen` executables built under the same profile. Keep the
compiler, training procedure, strategy registry and deployment defaults fixed
when testing a speed change. Run on a quiet host when possible.

```sh
python3 tools/speed_ab.py --workload tournament \
  --baseline old/gene_screen --candidate new/gene_screen \
  --seeds 91334000 --games 15
```

The two builds alternate which goes first. Each process plays one independent
six-seat draw on 74×46 Continents with nine city-states, Online speed and a
250-turn cap by default. Consecutive seeds rotate through all victories open,
Diplomatic off, then Diplomatic and Religious off. A multiple of three games
covers each setting equally. Use `--turns` for a shorter diagnostic.

The tool reads the lobby and all seat rows back from fresh temporary files.
It checks the draw settings, masks, seat coverage, winner and turn count,
then compares the full reports after sorting by seat and removing elapsed
times and build identity. Registry fingerprints, strategy assignments, priors
and outcomes still count. A different report fails the command above. Investigate
any difference before attributing a change in time to faster simulation.

The primary reading is median paired change in user CPU per completed turn.
It includes process startup. The pooled comparison and spread help assess how
much weight to give it. Games per hour on the scheduler also depend on worker
count, competing load and game length. A single-seed draw starts a fresh
random stream. Use `--replay-game` with the original worker's first seed and
game count to reconstruct an archived game. This optional benchmark leaves
the standard paired-cost gate and its absolute timing ledger unchanged.

## Check that play stayed the same

Keep two release builds made with the same compiler, features and rules.
Use one checkout for the comparisons so both workers receive the same
deployment settings. Record the two commit IDs, compiler version, seeds and
the revision of `origin/ledger` alongside the measurements.

For a route change, compare the actions as well as the game summaries.
Choose `--reach` text produced by the changed code. Each string must appear
in at least one game.

```sh
python3 tools/compare_games.py old/gene_screen new/gene_screen \
  --games 60 --journal-detail --reach 'Settler marching to' \
  --reach 'Settler begins an escorted expedition'
```

### Compare workers on recorded boards

On a Mac, select the recordings once into a fresh directory and use that
directory for all three tests. Each file's name supplies the victory target.
The two rounds reverse which build goes first on each file.

```sh
games=$(mktemp -d)
git rev-parse origin/ledger
python3 tools/live_decisions.py games --out "$games" --per-lane 2
python3 tools/speed_deciders.py old/civvis_orders new/civvis_orders \
  --games "$games" --rounds 2
python3 tools/speed_deciders.py old/civvis_orders new/civvis_orders \
  --games "$games" --rounds 2 --all-frames
python3 tools/speed_deciders.py old/civvis_orders new/civvis_orders \
  --games "$games" --rounds 2 --complete-file
```

The first run grows the log a board at a time through turn 170. This
exercises replanning within a turn. `--all-frames` keeps going through every
playable board, including late replans and reloads. It retains terminal
exports in the log and issues no decisions for them.

`--complete-file` gives the worker the entire file up front and asks for
the last frame of each playable turn. This
exercises lookups in recorded history. Report each workload separately.

The tool checks the requested turn and frame, the full replies and the
`[why]` lines before reporting pooled instructions and cycles. A mismatch
stops the comparison. Also run `tools/compare_deciders.py` with
`--from-events` on unpacked recordings, first on independent turns and then
with `--whole-games`. Use `--reach` to check the relevant orders. These tests
can detect changes in play on the recorded boards. Measuring wins requires
new games.

## 2026-12-24: strikes are asked for alone

A commander looking for a shot from a walled city or an Encampment asked for
every core action: upgrades, spy missions, and all the technologies and civics
on offer, most turns without a wall standing. `ActionFamilies::STRIKES` lists
the shots alone, in the order `CORE` has them.

`civvis site-bench` does **0.32%** less over 100 turns (seven globes, -0.04 to
-0.57%), and **0.62%** less on four flat maps, every game and document the same.

## 2026-12-24: known technologies are counted once, and a path is read from a table

- **How far a civilization has come** sets the price of every plot and
  district: its share of all technologies or civics. Pricing the plots a city
  could buy counted both again for each plot. The share is kept now with what
  else is read off a seat's technologies (`PlayerFacts`), which is worked
  out again when one of them changes.
- **What a technology still costs** adds up everything on the way to it, and
  the standings ask that several times for every civilization on every frame.
  Each step was looked up by its text. `Rules::tech_paths` holds the places of
  every technology's path, taken when the tree is.

`civvis site-bench` does **1.04%** less over 100 turns (seven globes, -0.93 to
-1.16%), about half from each, every game and document the same. Flat maps read
-0.04%.

Counted and left out, both on rivals' city yields, which are worked out again
when an alliance or a trade deal changes although nine in ten come out the
same: leaving an ally's government out of what they are kept by (-0.11%), and
going by the net goods traded, not by each deal (-0.06%).

## 2026-12-24: land areas are kept while a view only reveals more ground

Which tiles share a landmass decides how close two cities may stand. Every
seat's view asked afresh, about 790 times in 100 turns of the site's game, and
each time every tile was read and the whole globe flooded. The answer went with
the view.

The last sixteen divisions are kept on each thread now, and a view is compared
with them (`src/game/city/founding_range.rs`). About four in ten ask about land
already divided. The rest differ from a kept one only where hidden ground was
revealed:

- Hidden ground counts as a bridge, so ground that turns out to be land changes
  no area.
- Ground that turns out to be water can only split its area when the ground
  around it no longer touches, which its neighbors show. Then, and when water
  becomes ground, the map is flooded again: about 115 times a game.

**A globe leaves cells of its grid empty, and "is every cell filled" is not the
question to ask of a cache.** The cache of routing zones asked it, and so never
held a globe. Both now ask whether the layout is the very same one.

`civvis site-bench` does **1.65%** less over 100 turns (seven globes, -1.28 to
-1.77%), every game and document the same, and flat maps read +0.05%. A
stopwatch in the function read 23 ms a game before and 10 ms after.

## 2026-12-24: a city site keeps its value unless ground it reads has changed

A seat keeps what it worked out for each city site and drops it when the ground
nearby changes. Counted over six games on the site's globe, two thirds of the
228,000 values worked out again came out as before. The store dropped every
site within five tiles of any change. `ground_change_reach` now says how far a
change is read:

- three tiles for ground, the two rings a city works and the plots beside them;
- four for a Natural Wonder, which can pay Science on third-ring water;
- two for a new guess that unseen ground can be walked on;
- nowhere for a new guess that it can be sailed on. Guesses were the commonest
  change, and none of 26,000 moved a value in those games.

Instructions for 100 turns of `civvis site-bench` on seven seeds: **-1.65%**
(-1.4% to -1.8%). Three flat maps: -0.35%. Every game was the same, and six
played with `CIVVIS_SETTLEMENT_ATLAS_AUDIT=1` and
`CIVVIS_SETTLE_PREFILTER_AUDIT=1`, which work out every kept value again. If a
site's value comes to read ground further out,
`no_site_reads_ground_beyond_its_reach` fails.

Counting how often a dropped answer comes out the same, and which change
dropped it, found both this and the views that shared sight.

## 2026-12-24: a seat that shares sight keeps its view's map

A seat plans on a view of the board with the unseen parts taken out. The view's
map and the city yields on it are kept from one plan to the next and patched
where something changed, but only for a seat that shares nobody's sight. Since
a suzerain sees what its city-state sees (#9371), that is almost nobody: from
turn 60 on, 85% to 97% of views on the site's globe had several viewers. Each
rebuilt its map and worked out every city's yields again.

`player_view/shared_memory.rs` now answers what the seats who share their sight
remember, for one seat or several, and the kept map works for both. Two things
to know before changing it:

- Looking at a tile again without finding a change is no write to a memory, but
  it can make that seat's memory the newest. Tiles two memories hold
  differently are therefore listed, and asked about again in every view.
- City-states remember nothing. Empty memories are left out, so winning or
  losing a city-state does not throw the kept map away. Memories only differ
  between military allies and an emergency's members.

Instructions for 100 turns of `civvis site-bench` on seven seeds: **-2.9%**
(-2.5% to -3.4%). Three flat maps: unchanged (+0.06%). Every game was the same,
and four played with `CIVVIS_PUBLIC_RATE_AUDIT=1`, which builds every kept view
again and compares it.

Tried and left out: resetting only the cities whose Trade Routes pass a tile
that became impassable, in place of all of them. It saved nothing on the globe.

## 2026-12-24: gold spending asks the cheap questions first

The default rules spend more of the treasury since #9531, which made `main`
3.7% dearer. Three steps on the way worked out dear answers and threw them
away: a district plan for a city that is already building something (version 3
buys ground for idle cities only), every city's yields to rank them before
asking whether one can pay, and `can_produce` for every unit in every city when
only the dearest that can be built is wanted. The cheap question comes first in
each now. **-1.4%** of instructions on the globe (-1.0% to -1.8% on seven
seeds), every game the same.

## 2026-12-24: a Trade Route's reach is kept until its ground changes

Between 13:30 and 15:30 this day `main` became 13% dearer over 100 turns of
`civvis site-bench` (twelve seeds, 21.8 to 24.6 billion instructions) with the
same size of empires. Four builds along the way put 10% on #9490, and samples
of the builds before and after it put that on one function: how far a Trade
Route reaches (`game/trade_routes/range.rs`). It kept its answers by the tile
grid's epoch, which nearly every order moves, so each view of the board
searched the map again from every city of its seat.

All the search reads of a tile is four bits: a city, water, a place where land
and water meet, passable. They are kept for the whole map now, the tiles
written since are read again, and the reaches are dropped only when a bit
differs. The search runs over that table by tile index instead of over hash
maps. **-8.0%** of instructions on the globe (-4.2% to -12.2% on seven seeds)
and -4.5% on flat maps, every game the same.

`tools/speed_ab.py` passes a merge that costs up to 8%, and one of its runs is
no finer than a percent or two. To find a slowdown that got through: count a
few seeds with `/usr/bin/time -l` at several commits, then compare
`/usr/bin/sample` of the two builds beside the step.
## 2026-12-24: a Builder's jobs are measured from each other once

A Builder's next job is the first of the best run among its twelve best jobs,
and the search for that run asked the map for the distance between two jobs at
every step, up to 1,452 times for at most 66 distances. They are laid out
beforehand now (`best_run`, `ai/advanced/production_first/crews.rs`):
**-0.85%** of instructions over 100 turns of `civvis site-bench` (-0.65% to
-1.20% on seven seeds) and nothing beyond the spread on flat maps, where a
distance is a subtraction. Every game the same. The table has a fixed size on
the stack: as a vector of vectors, filled both ways, it saved 0.51%.

⚠ Built beside it and dropped: ending the Builder's walk search once every job
had its price. The search is 1.7% of a browser's samples and the change saved
0.02%, for a hundred lines. So did skipping the list of an empire's actions
for a seat with no nuclear device to launch: 0.34% of samples, 0.03% saved.

## 2026-12-24: tables worked out from the rules are kept for every seat

Since #8251 each major civilization plans on its own copy of the rules, with
its own guess at the technologies it has not been shown. Nine stores kept what
they had worked out from a ruleset by its address and had room for four copies.
Six seats take turns, so a store lost each copy just before its seat came round
again, and its tables were built anew all game long. They share one kind of
store now (`src/per_rules.rs`), with room for 32: **-0.32%** of instructions
over 100 turns of `civvis site-bench` (-0.15% to -0.41% on seven seeds), every
game the same, and nothing beyond the spread on flat maps.

A store keyed by the rules needs a place for every seat's copy.

## 2026-12-24: the page's largest lists are moved into its document

`json!` copies whatever value it is given. The rows of the players (some
seventy fields each), the wars, the world's politics and a seated view's unit
trails were built as values and then written inside the literal that makes the
document, so each was built twice and dropped once, every frame. They are
moved in afterwards now, as the tiles, units and cities already were: **-0.88%**
of instructions over 100 turns of `civvis site-bench` (seeds 7, 8, 9 and 11,
least of three counts a seed, every game and document the same).

The benchmark first read -1.6%, because it built a document no page asks for:
every tile, unit, city and trail as values, where the browser engine writes
them straight out as text. `site-bench` now writes the page's own frame
(`with_whole_map_as_text`, `write_document`). Its 100 turns cost 8% fewer
instructions for it, so counts from before this change do not compare with
counts after it.

Where 100 turns of the site go, by leaving a layer out (six seeds, the old
document, on `mbp-m5-max-128`): without the documents -23%, without the learned
rules of the deployment genome -29%, planning once on the whole board in place
of up to three times on what the seat sees -16%. Leaving out a rule changes the
game, so part of each figure is a smaller empire. No single rule stands out:
700 games with a random fifth of the 499 left out put none beyond what chance
would, though a rule that costs less than about 4% could hide in that.

## 2026-12-24: every distance on a globe comes from a few searches of it

An icosahedron can be turned onto itself in 60 ways, and a turn changes no
distance. So the tiles of a globe fall into groups of 60 that share one row of
distances: civvis.ai's 3,242 tiles need 56 searches of the map, 178 KB of rows
and 778 KB that say where each turn takes each tile. Any distance is then a few
reads (`Turns`, `crates/civvis-foundation/src/sphere/turns.rs`).

Before, a row was one tile's own. A hundred turns made 1,600 of them, each by a
search of the whole globe, and most of the code decided which tiles had earned
one: hits counted at both ends, a budget the rows of a large world ran out of,
and a second store on each thread for when they had. All of that is gone, some
700 lines. What stays is the search from one tile to another, for the
largest tetrahedron and for globes past the size table, whose rows would pass
256 MB.

Counted with `civvis site-bench` for 100 turns, least of three counts a seed,
the same games and documents, on `mbp-m5-max-128`: **-2.1%** of instructions on
the globe (seeds 7, 8, 9: -2.2%, -2.1%, -2.0%) and 0.0% on flat maps, which
have a formula. With the search for huge worlds written into `distance` itself
it was -1.6%: keep what hardly ever runs out of a function asked millions of
times a game.

The turns were found, and a row checked against a search, at every frequency of
globe to 40 and of tetrahedron to 64, and at the largest: a globe of 163,842
tiles and a tetrahedron of 80,002. Finding them takes 2 ms on the site's globe
and 51 ms on the largest stock one.

## 2026-12-24: a globe gets the short cuts flat maps had

civvis.ai plays on a globe and the tournament on a flat cylinder. Many of the
engine's fast paths were written for the tournament and ask first whether the
map is flat, so the site took the long way round each time. Two are open to a
globe now.

- **A unit asks only the enemies near enough about a tile.** Whether a unit
  should retreat depends on who can strike the tile it stands on. On a flat
  map only enemies within a bound of moves and range were worked out; on a
  globe, every enemy at war with the seat was. The bound is a count of steps,
  and a globe's distance is one too, so it holds there unchanged
  (`ReachRuler`, `src/ai/attack_envelopes.rs`).
- **The rings around a city are walked once.** Loyalty is felt nine tiles out
  and settlers look for land eleven and twelve away, past the six rings the
  globe keeps for every tile. Each asking searched outward again. A centre's
  rings out to twelve are now kept from the first walk, for at most 4,096
  centres of 1.4 KB (`KeptRings`, `crates/civvis-foundation/src/sphere.rs`).

Counted with `civvis site-bench` for 100 turns on `mbp-m5-max-128`, both arms
at once and built alike (thin LTO off, 16 codegen units), on a busy host. Every
pair, over six seeds, played the same game and wrote the same documents:

| | Instructions | Cycles |
|---|---:|---:|
| Nearby enemies only | -1.7% | -2.0% |
| Kept rings, on top of it | -1.3% | -1.1% |
| Both, as merged (three seeds, twice) | **-3.0%** | **-3.1%** |

The browser's own module, both from `wasm-qualify`, in Node 25, by the main
thread's processor time (`process.threadCpuUsage`, which a busy host does not
stretch as it does the clock): turns 1 to 100 of three seeds, twice, take
**2.3%** less in a new process and **3.3%** less in one that has played a game
already. The new module was ahead in all 12 pairs.

Flat maps pay nothing, but the first version did. It asked which kind of board
it was on at every enemy and cost a flat game 0.17% of its instructions; the
board is asked for once now, outside the walk (`ReachRuler::any_reaching`), and
15 pairs read -0.1%. A 60-turn site game with `CIVVIS_ENVELOPE_AUDIT` set, which
works every kept reach out again and compares, reported nothing.

Two things for whoever reads `site-bench` next. Its checkpoints, which hash the
save and the document, are 9% of what it counts and no visitor pays for them.
And the globe is not what makes the site dearer than the tournament: dealt the
same way on a flat map, the site's game costs 7% less, no more.

## 2026-12-24: two AI steps leave out work that cannot change their answer

- **No competition, no build list.** Each turn the AI read everything each city
  could build, to find the project of a World Congress competition. A project
  counts only while its competition runs, and early on none does. It asks that
  first now (`Game::any_host_competition`).
- **The way to a technology is marked, not sorted.** What a goal still costs is
  a sum over every technology before it. They were gathered as text, sorted and
  thinned; now each is marked by its place in the rules' own table, which is in
  the same order, so the sum adds up the same numbers in the same order
  (`tech_work_many`, `src/ai/advanced/victory_portfolio.rs`).

Together they save **0.53%** of instructions over 100 turns of
`civvis site-bench` (seeds 7, 8, 9 and 11, least of three counts a seed, every
game and document the same), and nothing on flat maps: the tournament reads
-0.06%. In a build with a switch for each they had read 0.82% and 0.73%, so
count the change that merges, not its parts in an experiment.

Counted the same way and left out: scouts and the nearest enemy measuring only
as far as the best answer so far (0.0% each), and a Settler's warning read
before its distance (0.26%).

## 2026-12-22: a volley is fired before the rest of the turn is planned

A seat's turn opens with a finishing pass: the shots that will kill a wounded
enemy. `ai::player` planned the whole turn behind those shots, fired them, and
when one landed dropped the plan and made it again on the board the volley
left. The volley now goes first and the turn is planned once, on what it did.
Only the last frame of a turn still plans before it fires, because no frame is
left to plan again. A volley opened 1,303 of 22,408 frames over nine games.

| Fired first against planned first | Games | Result |
|---|---:|---:|
| Cycles per game, paired | 84 pairs of 3 | **-4.5% (standard error 0.9)** |
| Instructions per game, paired | the same | -4.9% (1.0) |
| Win rate, seats split within each game | 1,800 | +0.5 points (z +0.7) |
| Score share, seats split within each game | 1,800 | -0.4% (z -0.6) |

**The caches that are left all pay, or cost nothing.** The table below tried 22.
Another 22 were switched off the same way (96 pairs of 3 games, identical
games, standard error 0.12%). `BOARD_SETTLING_CACHE` saves 17%, and was held on
so that its size would not blur the rest. Of the other 21, the largest savings
are `UNIT_VISION_BUCKETS` 1.8%, `GP_MARKET_CACHE` 1.1% and `BOARD_ZONES_CACHE`
1.1%, and none costs cycles beyond the error.

## 2026-12-22: a replan keeps the production the frame before it chose

`ai::player` plans a turn up to three times: again after new sight, a landed
blow or a refused order. Each time it ran the production governor from the
top, for the same cities with the same queues. That was a seventh of the time
spent planning a turn again, and 94 in 100 of those replans ordered no
production. The next frame now keeps the queues when the last one reached its
ordinary orders, had no production refused and ended with the same cities, no
queue is empty, and the frame has ordered only trades, deals or unit upgrades
so far (`src/ai/advanced/standing_production.rs`). The live ladder still plans
every frame in full. A rival of the Workshop mod keeps its queues the same way
since 2026-12-27, from its second look at a turn on.

| Kept against planned again | Games | Result |
|---|---:|---:|
| Cycles per game, paired | 84 pairs of 3 | **-2.9% (standard error 1.1)** |
| Instructions per game, paired | the same | -2.9% (1.2) |
| Win rate, seats split within each game | 1,800 | +0.3 points (0.8) |
| Score share, seats split within each game | 1,800 | +0.6% (z +0.9) |

The games are not identical, so the speed reading carries the spread of game
length. The split games were judged by a rule fixed before they ran: no loss
in win rate or score share.

These numbers include something nobody meant: the first frame of the **next** turn
kept the queues too, since the mark stayed after a turn's last frame. The live
seat plans every first look in full, so since 2026-12-27 a simulated seat does.

An earlier version kept the purchases too and planned only the units. It lost
2.4% of score (z -2.6 over 892 split games). Each purchase pass buys one thing
and returns, so a seat makes its second and third purchase of a turn in the
later frames.

## 2026-12-22: how the tournament binary is built, on mbp-m5-pro-64

Four ways to build the same `gene_screen`, each played against its control on
the same seeds with both arms running at once, so that other load falls on
both. Every pair played identical games. The first three rows differ from
their control in one option only.

| Build option | Control | Pairs x games | Instructions | Cycles (standard error) |
|---|---|---:|---:|---:|
| Profile-guided | plain release | 16 x 3 | -11.0% | -6.4% (0.17) |
| `panic=abort` | plain `ci` | 18 x 3 | -1.2% | -1.4% (0.13) |
| `panic=abort` | profile-guided | 15 x 3 | -2.9% | **-1.8% (0.09)** |
| `-Ctarget-cpu=native` | plain `ci` | 18 x 3 | | +0.2% |

`tools/continuous_batch_scheduler.py` now builds the pinned binary with a
profile and `panic=abort` together. Only that build aborts. `Cargo.toml` is
unchanged, because the server and `defence_replay` catch panics and must go on
doing so. A batch loses nothing: a panicking game already ended its segment,
and finished games are written straight to the file, with no buffer to flush.

Two things that did not help: mimalloc 2 in place of 3 (+0.1% cycles, 0.21;
15 x 3), and nine one-thread processes in place of nine threads of one process
(four alternating rounds of 36 games; neither was faster in every round).

## 2026-12-22: which of the board caches pay, counted in cycles

The 2026-12-16 section below judged a cache by its instructions, because the
cycles were too noisy to use. They are not when both arms run at the same
time on the same seeds, and they tell a different story: a table that saves
instructions can still lose, because reading it pushes something else out of
the processor's own cache.

Each of 22 thread-local caches got an off switch. 96 pairs of 3 tournament
games (victory-mask rotation, seeds 20261145000000 on, `ci` profile,
`mbp-m5-pro-64`, 8 processes at once, load 40) each played the build as it
was against the same build with a random half of the switches off. A
regression over the pairs gives every cache's own effect. All 96 pairs played
identical games.

| Cache turned off | Cycles (standard error) | Instructions |
|---|---:|---:|
| `CITY_YIELDS_BOARD_CACHE` | **-2.14%** (0.10) | -0.93% |
| `TLS_RAYS_FROM` | **-0.63%** (0.09) | -0.07% |
| `VISION_FRAME_TLS` | -0.32% (0.11) | -0.02% |
| `LOYALTY_INDEX_CACHE` | -0.25% (0.11) | -0.01% |
| `OWNER_TILE_YIELD_CTX_TLS` | -0.20% (0.11) | +0.17% |
| `STRATEGIC_RATE_TLS` | -0.10% (0.09) | +0.26% |
| `HOUSED_GW_PIECES_BOARD_CACHE` | -0.07% (0.09) | +0.07% |
| `PRODUCIBLE_FAST_CACHE` | -0.05% (0.09) | -0.03% |
| `CLOSED_BORDERS_BITS_CACHE` | -0.05% (0.10) | +0.02% |
| `ZONE_CACHE` | +0.00% (0.10) | +0.24% |
| `GW_SLOTS_BOARD_CACHE` | +0.03% (0.11) | +0.30% |
| `HOUSED_GW_BOARD_CACHE` | +0.06% (0.10) | +0.18% |
| `DISTRICT_YIELD_CACHE` | +0.08% (0.10) | +0.01% |
| `TILE_DIFF_CACHE` | +0.14% (0.09) | +0.25% |
| `PRODUCIBLE_ITEMS_BOARD_CACHE` | +0.16% (0.11) | +0.24% |
| `BUILDER_CANDS_TLS` | +0.20% (0.10) | +0.26% |
| `UNREACHABLE_COMPONENT_CACHE` | +0.23% (0.10) | +0.07% |
| `EMPIRE_LUXURY_NAMES_TLS` | +0.24% (0.10) | +0.37% |
| `LUXURY_ALLOC_BOARD_CACHE` | +0.25% (0.10) | +0.47% |
| `ADJ_YIELD_MASK_TLS` | +0.40% (0.11) | +0.32% |
| `ROUTE_CITY_MASK_CACHE` | +0.41% (0.10) | +0.86% |
| `SETTLER_LENS_TLS` | **+1.00%** (0.09) | +0.81% |

For every cache but the first, "off" still built the key it would have looked
up, so removing one outright saves a little more than its row says. With 22
rows, one near two standard errors is not evidence by itself.

**The city-yields cache is gone.** Over 200,000 reads in three games it
answered 28%. Every read built a key, at about 2.9 microseconds, and a miss
then computed the yields, at about 8.8. Its table was 256 sets of eight
entries for each worker thread. Removing it and its key, tile signatures,
reconciliation and audit (3,060 lines) was read on its own afterwards:

| Removed against kept | Games | Cycles | Instructions |
|---|---:|---:|---:|
| Tournament | 16 pairs of 3 | -2.3% (0.09) | -1.0% |
| civvis.ai's world (`--workload site`, 120 turns) | 8 pairs | -2.0% [-2.8, -1.0] | -0.6% |

The yields kept inside one read-only pass and across passes of one turn
(`query_memo`, `keep_rival_yields`, `keep_own_yields`) are unchanged.

**The district store is gone too (2026-12-27).** `DISTRICT_YIELD_CACHE` answered
22 of 512 reads in a whole Deity game and 135 to 341 of 2,048 to 4,096 among
eight of our own seats. Without it (322 lines) six games take between -0.10% and
+0.16% of the instructions, and play the same.

**The two sight tables are gone as well.** `TLS_RAYS_FROM` (2,048 sets of four
rays a thread) and `VISION_FRAME_TLS` (256 sets of eight whole frames) stood in
front of tables every board already keeps for itself: rays by where they were
cast, and each seat's last frame. The board's ray table now holds each ray
already trimmed, so a hit does not scan its words again.

| Removed against kept | Games | Cycles | Instructions |
|---|---:|---:|---:|
| Tournament | 18 pairs of 3 | -1.05% (0.12) | -0.3% |
| civvis.ai's world (120 turns) | 8 pairs | -0.6% [-4.0, +1.1] | +0.1% |

**2026-12-26: the two menu caches are gone too.** `PRODUCIBLE_FAST_CACHE` and
`PRODUCIBLE_ITEMS_BOARD_CACHE` kept finished lists of what a city can make. The
menu now reads rows of named fields and is worked out afresh. With that and a
direct look-up of the unit that replaces another, a game takes 0.65% fewer
instructions (standard error 0.05) and 1.1% fewer cycles (0.4) than on `main`:
24 games, each played on both builds at once. The board cache had
also served a stale menu: its key left out that a calibrated rival takes up an
aid request once it contests the leader.

**2026-12-26: the two luxury caches are gone as well.** `EMPIRE_LUXURY_NAMES_TLS`
and `LUXURY_ALLOC_BOARD_CACHE` cost more to key than to replace once an empire's
resources were counted in one place (`src/game/holdings.rs`), which keeps only
what each seat has connected on its land. 48 games, each played on both builds at
once: 0.07% more instructions (standard error 0.02) and 1.0% fewer cycles (0.2).

## 2026-12-16: seven speed changes that save 0.2% between them, and the count that shows it

Between 2026-12-15 and 2026-12-16, 63 pull requests titled "Fast ..." or
"Speed up ..." merged. They added 36,185 lines and deleted 11,924. Every one
played the same games as its parent in the `paired-cost` job, and none quoted
a speed measurement in its body. The job's own readings, compounded, say the
63 together took between 2% (median pair) and 7% (pooled) off a turn. Most of
them individually read inside the job's 1% noise floor, so nothing on the pull
request said whether the new cache was worth keeping.

Counting instructions settles it. `speed_ab.py` now prints them on a Mac
(`/usr/bin/time -l`); a hosted runner is a virtual machine and has no such
counter. The table is one `release` `gene_screen` of `main` at `14414d8e76`
against the same commit with one pull request reverted, on tournament seeds
91334000 onward with other work running (load average 12 to 17). Every game was
identical.

| Reverted | Net lines it had added | Games | Instructions without it, median [range] |
|---|---:|---:|---:|
| #8138 | 687 | 6 | -0.01% [-0.17, +0.04] |
| #8130 | 173 | 8 | -0.05% [-0.17, +0.03] |
| #8129 | 222 | 8 | -0.02% [-0.27, +0.02] |
| #8128 | 241 | 8 | -0.05% [-0.39, +0.03] |
| #8119 | 120 | 8 | +0.05% [-0.08, +0.20] |
| #8118 | 652 | 6 | -0.06% [-0.27, +0.03] |
| #8117 | 705 | 8 | +0.16% [+0.05, +0.20] |
| #8107 | 1,390 | 8 | +1.73% [+1.22, +2.07] |

Cycles moved by less than their own scatter in every row (single pairs ranged
from -12% to +16%), which is why the seconds could not decide any of them.
#8107 pays and stays. #8148 reverts the five largest of the other seven;
#8119 and #8128 (361 lines) stay only because newer work landed on their lines
the same evening.

The five together were then read against `main` on 32 games, twice, with the
arms swapped the second time. Taking them out costs 0.19% and 0.17% more
instructions and 0.11% and 0.16% more cycles. User seconds said more, 1.65%
pooled over the first 8 games and 0.36% over the other 24, at load 17 to 23.
That is the price paid for 2,300 fewer lines.

The profile of the same build is flat: after `memmove` (3.1%) and `memcmp`
(1.7%) the largest function is 1.5% of the samples. Another cache in front of a
1% function can save at most 1%. What is left to win is fewer calls from the
planner, not a cheaper call.

## 2026-11-24: profile-guided optimization saves 3-5% of the clock in the release build

The 2026-11-15 section below found PGO cut instructions by 9.8% but could not
see a change in seconds. This measurement counts cycles instead
(`/usr/bin/time -l`, `cycles elapsed`). Both arms ran together at `nice 19`,
so host load hits both equally; user seconds tracked the cycles within a
fraction of a percent on every pair.

Setup:

- `main` at `66a5cfa50a`, `gene_screen` in the real `release` profile (thin
  LTO, one codegen unit).
- All three builds come from one source path (`~/civvis-22-main`), each with
  its own `CARGO_TARGET_DIR`. Cargo's `-C metadata` hash, and with it every
  mangled symbol, depends on the source path and the profile settings. A
  profile trained anywhere else matches almost nothing: the earlier
  fast-profile attempt saved 17.5% of instructions in its own build and
  −0.8% / +1.9% cycles when carried over to the release build.
- Training: `RUSTFLAGS=-Cprofile-generate=DIR`, then two games on seeds 7701
  and 7702, all seats on the deployment genome, then
  `xcrun llvm-profdata merge`. Apple's LLVM 21 tool reads this toolchain's
  LLVM 22 profiles.
- The guided build used `RUSTFLAGS=-Cprofile-use=FILE`. LLVM 22 has no
  `-pgo-warn-mismatch` option, so passing it fails the build.

Every game in both A/Bs below played identical rows, timing and build header
aside (checked by md5).

Self-play, all seats on the deployment genome, two rounds per seed:

| seed | cycles, round 1 | cycles, round 2 | instructions |
| --- | ---: | ---: | ---: |
| 36 | −3.9% | −4.3% | −13.3% |
| 37 | −4.8% | −4.8% | −13.9% |
| 38 | −4.8% | −4.3% | −13.9% |

The gene screen's own draw (no genome flags), the shape the tournament
plays:

| seed | cycles | instructions |
| --- | ---: | ---: |
| 20261009638634 | −3.7% | −12.9% |
| 20261009638635 | −1.1% | −9.3% |
| 20261009638636 | −5.6% | −13.3% |

So the clock moves by about a third of what the instruction count promises:
−4.5% on the deployment genome the profile was trained on, −3.4% on random
draws. Training on random draws is the obvious way to close that gap, and is
not measured here.

What adopting it costs. A batch builds its pinned binary in its own source
worktree (`sources/<commit>`, `ensure_source` in
`tools/continuous_batch_scheduler.py`). A profile has to be trained at that
path, so a guided batch needs three steps in that worktree:

1. an instrumented build;
2. two training games, run in parallel;
3. the guided build.

Here the builds took 11-14 minutes each at three jobs, so steps 1 and 3 add
about 25 build-minutes per batch. A 2,000-game batch spends about 13 hours on
roughly 14 cores, so 3.4% of it is about 6 core-hours. The scheduler is not
changed here.

## 2026-11-15: a screen's game is a production player planning on a view

The 2026-11-11 work below priced the world civvis.ai plays and kept city
yields there. It did nothing for the games the fleet's compute goes to, and
the first line of this profile is why. `civvis simulate`, which the CI gate
and `tools/profile_civvis.py` measure, seats the stock agent, and the stock
agent plans on the board. A gene screen, a leader sweep and every other
native game of *production* players (`enable_engine_repairs`, the deployment
genome) do not: each major builds a fog-honest copy of the board
(`Game::player_decision_view`), plans its whole turn on the copy, and replays
the plan on the real board (`ai::player::take_turn`), up to three times a
turn. Neither instrument had ever sampled that.

`/usr/bin/sample` on `gene_screen`, one job, the lane's Deity recipe
(`--players 6 --width 74 --height 46 --city-states 9 --map continents
--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs
5 --rival-rung -2 --rival-pace --turns 170`), seed 9101, `main` at
`afb11185a8`, 34 s from the fifth second of a 40 s game (26,113 samples).
Inclusive, share of the game's thread:

| | Share |
| --- | ---: |
| the six majors (`ai::player::take_turn`) | 90.6% |
| ... planning on the view (`plan_observed_turn`) | 59.5% |
| ... building the view (`player_decision_view`) | 18.0% |
| ... replaying the plan on the board, and ending the turn | 9.9% |
| ... the war-finishing volley (`begin_player_turn`) | 2.5% |
| city-states and barbarians, planning on the board | 8.5% |
| `Game::city_yields`, wherever it is asked | 28.4% |
| ... by the plan on the view | 17.1% |
| ... by building the view | 9.6% |
| the unit phase of the plan (`advanced_units`) | 26.9% |
| the policy deck review (`revise_policy_deck`) | 5.2% |
| `leader_roster::uses_civ6_mechanics` | 2.6% |

That game is 931 major seat-turns and 2,081 views, 2.24 a turn: the view is
built again whenever the replay explores a tile, fights, creates a unit or a
city, or has an economic order refused.

⚠ **Keeping yields on the board a screen plays on does nothing.** It is the
obvious first move, because the session does exactly that for the site, and
it was measured before anything else: `Game::keep_rival_yields` and
`keep_own_yields` around every seat's turn in `run_game_observed`, seed 9101.
The board derived 59,165 yields and reused **none** of them, 500.3 against
500.5 billion instructions. The plans are not made there.

### What was done: four changes, the same games

Instructions retired by one `gene_screen` game of that recipe, one job:
`main` at `8986f9f46f` against that commit with the one change. All of them
are builds of the release profile less LTO and with 16 codegen units, which
takes five minutes here where the release profile takes fourteen; the host
was above load 12 throughout, which is why these are instructions and not
seconds. Two runs of one binary on one seed differ by up to 0.3%. Every pair
wrote the same rows (the md5 of the rows file less its build stamp and its
wall seconds).

| | Seed 9101 | Seed 9102 | Seed 9103 |
| --- | ---: | ---: | ---: |
| `main` | 500.50 B | 449.85 B | 420.02 B |
| the view keeps city yields (#5313) | −5.51% | −5.19% | −5.50% |
| a roster entry is looked up (#5315) | −2.61% | −4.13% | −2.30% |
| the view is built with less copying (#5311) | −2.16% | −1.80% | −2.44% |
| a city-state's type is read last (#5317) | −1.97% | −1.90% | −2.35% |
| all four on one build | −11.95% | −12.76% | −11.99% |
| all four, the release profile itself | −12.59% | −13.81% | −12.75% |

The last row is the build a sweep runs, thin LTO and one codegen unit, both
arms: 396.27 to 346.36, 362.53 to 312.48 and 334.43 to 291.81 billion
instructions. The two combined builds are of `main` four merges later
(`16e709b76e`), whose only Rust changes are to the live bridge. Nothing here
is a time: on this host on this day one binary at `nice 19` on one seed read
45 and then 67 user seconds.

**The view keeps city yields.** `ai::player::take_turn` turns
`Game::keep_rival_yields` and `keep_own_yields` on for a view once it is built
and blocked, and the view is dropped at the end of its frame. Nothing is
added to the contract below: a kept answer is dropped by every action the
plan applies to the view, by every tile write and by `Game::board_written`,
the seat's own cities also by any change to its deck, food bias or
directives, and nothing is reused while a policy trace records. A view
answers 47% of its city-yield reads from what it kept (seed 9101: 81,785
reused, 91,222 derived). All of the saving is the seat's own cities: keeping
only the rivals' saves under 0.2%, because on a view a rival's city is a
stub of what the seat has seen. Its row in the table is one binary with and
without `gene_screen --no-kept-yields`. The live Civilization VI seat calls
`plan_frame` on its own mirror board and keeps nothing, as before.

That it is the same game, and that no write to a view goes unreported, rests
on three things. One binary with the switch thrown wrote identical rows on
nine seeds: the three above and six of the bare screen, where every seat
draws its own genome (26081900 and 26081901 at −4.15% and −5.51%, and
26081902 to 26081905 as one batch at −5.42%). The same nine games ran under
`--audit-kept-yields`, the bare-screen ones ending between them on four
different victories: 1,491,945 reused answers were derived again and none
differed. And `ai::player::kept_yields_tests`
plays a 60-turn game of four production players both ways in CI and compares
the two boards byte for byte, which is the comparison that sees a caller
depending on a derivation having *run* (see the 2026-11-11 warning below).

**A roster entry is looked up.** `leader_roster::entry` walked the 105
leaders comparing names until one matched, and `Game::has_ability`,
`civ_effect` and `owns_civ_unique` all start there. It is now a table built
when the roster is read.
⚠ The first fix was a binary search over the names in order, and CI's paired
cost read it **2.0% slower** on the screen workload and 1.3% slower on the
site, with the same games. `civvis simulate` and the site seat the first
names on the roster, which the walk found in a comparison or two and a
binary search needs seven for; a gene screen shuffles its civilizations
(seed 9101 seats Macedon, the 105th name) and pays for the whole list. The
table costs the same wherever the name stands, and the same check reads it
inside the noise on the screen workload and 1.7% faster on the site.
**What a lookup costs can depend on which keys a workload asks for**, and the
gate's workload and the screen's ask for different ones.

**The view is built with less copying.** Two things in
`player_decision_view`. Every seat but the observer's is replaced by a
redacted one, and `view.players[other] = player` copied the seat it was
about to overwrite, because indexing a shared roster mutably copies first;
`Players::replace` does not. And the view's last step floods the unknown
tiles near what the seat knows (`grow_player_frontier`), holding what it had
reached in an ordered set of positions that it filled with every known tile
and searched once per neighbour: now one flag a tile, in the map's own
order. The flood opens exactly the tile writes it opened before, because the
grid's epoch counts them and caches compare epochs.

**A city-state's type is read last.** `Game::cs_type` reads the ruleset's
182 city-states by name. The Suzerain count read it for every city-state on
the board before asking who the Suzerain was, four times a city yield, and
the Envoy yields read it for city-states the seat has no Envoy at. Both now
ask the cheap question first.

### What is left

The same game on a build of all four (seed 9101, 30 s from the fifth second,
23,064 samples):

| | Share |
| --- | ---: |
| the six majors | 87.6% |
| ... planning on the view | 56.4% |
| ...... the unit phase | 28.2% |
| ...... the policy deck review | 3.8% |
| ... building the view | 16.2% |
| ...... city yields, for the view's corrections | 8.9% |
| ...... the frontier flood (was 2.5%) | 0.4% |
| ... replaying the plan on the board, and ending the turn | 11.3% |
| ...... team visibility after each replayed move | 4.3% |
| ... the war-finishing volley | 3.1% |
| `Game::city_yields`, wherever it is asked | 23.6% |
| `leader_roster::uses_civ6_mechanics` (was 2.6%) | 0.5% |
| `Game::cs_type` (was 1.1%) | 0.1% |

The unit phase is flat, as it is on the site: the military step 8.4%, the
settlers 6.6%, the Builders 5.9%. Three things stand out above it, and none
is attempted here.

**The view's corrections (8.9%).** A view models yields from what the seat
can see and then corrects the model against the board: each of the seat's
own cities is derived twice, once on each, and every city of every rival it
has met is derived on the board to read two numbers a rival, its science and
its culture. A seat builds 2.24 views a turn. Between two views of one turn
the rival half changes only when one of the seat's own actions reaches
another seat's city, so most of it could be kept from the first view to the
third. That is the write-set argument the 2026-11-11 section left open for
the site (an action-by-action account of what can reach a rival's yields,
checked by `Game::audit_rival_yields` over many seeds), and it is the
largest single thing left here.

**Visibility on the replay (4.3%).** The plan defers visibility on the view
and the replay does not: every replayed move refreshes the team's sight. The
replay also reads what each action explored to decide whether the plan is
stale, so deferring it is not a rearrangement, and it was left alone.

**Profile-guided optimization: 9.8% fewer instructions, and no seconds this
host could find.** The section of 2026-09-10 left it untried. Tried here on
`main` at `8986f9f46f` with the real release profile both ways:
`RUSTFLAGS=-Cprofile-generate=DIR` on a `gene_screen` build, two games of
the recipe on seeds nothing else here uses (7701, 7702), `xcrun llvm-profdata
merge` (Apple's LLVM 21 tool reads this toolchain's LLVM 22 profiles, so
nothing had to be installed), and a second build with
`-Cprofile-use=FILE`. Seeds 9101, 9102, 9103: 396.27 to 357.85, 362.53 to
326.73 and 334.43 to 301.97 billion instructions, **−9.7%, −9.9%, −9.7%**,
repeatable to a tenth of a percent, the same rows.
⚠ And five alternating pairs of user CPU seconds averaged 35.4 s plain and
36.0 s guided, the pairs between −3% and +9%, on a host at load 17 to 34
with both arms at `nice 19`. That is not a measurement of time in either
direction. It is recorded because the two numbers disagree about what to
expect: the four changes above remove work (derivations, comparisons,
copies), and an instruction not executed is time not spent; what a profile
takes out is mostly calls and jumps, and whether that is time depends on
what the processor was waiting for. It needs a quiet host and a clock (the
three builds took 14, 9 and 15 minutes here) before anyone builds a sweep's
binary this way. (2026-11-24, at the top of this file: counted in cycles,
which host load moves for both arms alike, the clock saving is 3-5%.)

## 2026-11-11: the speed tools could not see the world civvis.ai plays

Every reading in this file was taken with `civvis simulate` at the gene
screen's shape, because the screen is where the fleet's compute goes. A
visitor's browser runs something else, and on three counts the two disagree
about what is expensive:

| | `simulate` (the gate, the profiler) | civvis.ai |
| --- | --- | --- |
| Majors | stock `AdvancedAi::new()` | the deployment genome (`enable_native_deployment`) |
| City-states, barbarians | `AdvancedAi::new()` as well | `BasicAi` |
| After every round | nothing | the state document the page reads, the reasoning delta, the tile patch |
| Map | 6 players, Continents, flat, 74x46 | 4 players, Tennis Ball, planet, 75x32 |

So a change to the document, or to anything only a promoted gene turns on,
moved the site and read as noise on the gate. `civvis site-bench` closes that:
it is the browser build's own frame loop (`wasm.rs`, `advance_one_frame`, then
`/state`) run through the same `Session` methods on a native build.

    civvis site-bench --seed 7 --turns 150            # per-band cost, checkpoints, standings
    civvis site-bench --seed 7 --no-documents         # the same game, the page's half skipped
    tools/speed_ab.py --baseline A --candidate B --workload site --turns 150
    tools/profile_civvis.py --site --turns 150 --line-tables --lines take_turn_inner
    node tools/site_wasm_frames.mjs civvis.wasm --turns 200 --split   # the published module

Every line of its report that carries a time opens with `[` and closes with
`s]`, which is `speed_ab.py`'s rule for a line to strip. The rest is the game:
a fingerprint of the save and of the page's document every 25 turns, then the
standings. Two builds whose reports hash alike played the same game *and wrote
the same documents*, which is a stronger identity than the standings alone.

The CI gate now prints a site reading beside its verdict (three paired games
of 100 turns) and does not judge by it. The budget, the ledger and the noise
floor all belong to the screen's shape; the site reading is a sentence in the
log, so a pull request that slows every site frame no longer merges unseen.

### What the site's world costs

The published module (`/test`, commit `8210bbb15`), driven by
`tools/site_wasm_frames.mjs --split`, seed 7, on `mbp-m5-max-128` at load
average 60 to 85. The game ended on turn 178 after 57 s of frames.

| Turns | A frame | of which the document | Document | Units | Cities |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1-10 | 61 ms | 12 ms | 111 KB | 31 | 10 |
| 11-25 | 77 ms | 13 ms | 149 KB | 58 | 13 |
| 26-50 | 131 ms | 15 ms | 209 KB | 87 | 23 |
| 51-75 | 222 ms | 17 ms | 283 KB | 134 | 36 |
| 76-100 | 322 ms | 20 ms | 340 KB | 168 | 45 |
| 101-150 | 423 ms | 23 ms | 371 KB | 189 | 46 |
| 151-178 | 629 ms | 31 ms | 404 KB | 184 | 48 |

The document is 6% of the game and a fifth of the first ten turns. Everything
else is the agents and the rules.

⚠ An earlier reading from the same session put the document at 19% of the
game and 60% of the opening. It was wrong: the split paused the world with
`POST /pace` on either side of the re-read, and `/pace` answers with a whole
state document, complete map included, so each sample timed three documents
and called it one. The tool in the tree pauses outside the timed window.

### Where the agents' time goes on that world

`/usr/bin/sample`, 15 s across turns 97 to 160, the native release build at
`4ae45717c5` playing the stock world unwatched (11,417 running samples).
Inclusive, share of the stepping thread:

| | Share |
| --- | ---: |
| `AdvancedAi::take_turn_inner` | 89.2% |
| `Game::city_yields` | 38.4% |
| ... of which `city_citizen_plan_weighted` | 26.0% |
| `AdvancedAi::advanced_units` | 30.1% |
| `culture_lane_forecast_score_with` | 14.1% |
| `Game::apply` | 9.6% |
| `memcmp`, self | 9.6% |
| `BasicAi::culture_defense_theater_item` | 8.2% |
| `Game::city_amenities` | 7.8% |
| city-state and barbarian turns (`BasicAi::take_turn`) | 7.7% |
| `lane_progress_table_uncached` | 7.4% |

`city_yields` is the reading a `simulate` profile does not give at this size,
and its callers are the promoted culture and victory-lane genes. Two facts
about it decide what is worth doing:

1. **One derivation is mostly empire-wide work.** 57% of a `city_yields` call
   is the citizen plan, and 41% of the plan is `citizen_strategy`, which is
   61% `city_amenities` — the luxury allocation, a fact about the whole
   empire. A caller that asks city by city with no memo open pays that
   allocation once per city.
2. **About ten passes a seat-turn each sweep every city in the world.**
   `--lines take_turn_inner` (the pass names are the callees; none of these
   has a frame of its own in a symbol profile, because the passes are inlined
   into the one function): `culture_budgeted_base_cities` 7.4%,
   `advanced_gold_spending` 6.9%, `culture_defense_theater_item` 5.1%,
   `run_idle_queue_claims` 3.7%, `science_spaceport_production` 3.6%,
   `culture_lane_spends` 3.5% twice, `victory_focus` 2.9%,
   `research_with_government` 2.7%, `higher_level_investment_target` 2.4%.
   Each is called once a turn and each costs whole percents, because each
   prices every rival's cities to read one number.

The same unwatched game reached turn 97 in 8.3 s of CPU. The published module
needs about 11.9 s of play for turns 1 to 100 on the same host under the same
load, so WebAssembly costs about 1.4x here, not the 2x an earlier comparison
read with the document's cost still in it.

### What was done about it: a seat's planning keeps city yields

Three changes, each measured with `site-bench` and each playing the same game.

**One memo per sweep (#5063).** Fifty-five read-only helpers asked city after
city with no `QueryMemo` open, which is fact 1 above. Each now opens one for
its whole sweep. Site reading on the runner, three paired games of 100 turns:
**−2.70% per turn**, pairs between −3.15% and −2.64%, same save and document
checkpoints on every seed.

**Yields kept between passes (`Game::keep_rival_yields`, `keep_own_yields`).**
Fact 2 is not reachable with a memo: a `QueryMemo` borrows the game, and a
mutable borrow separates one pass from the next. So for the length of one
seat's turn the spectator session keeps city yields from one pass to the next
and drops them when the board changes:

* at both ends of every `Game::apply`, successful or refused, and never read
  or filled inside one;
* on every tile write, through the tile grid's epoch;
* on `Game::board_written`, which the handful of places that write the board
  without an action call (the turn-start settings, the governor's food bias
  and directives, both policy what-ifs, a rival retired or inferred by hand);
* and the acting seat's own cities additionally on any change to its deck,
  food bias or directive count, which are stamped and read back on every
  lookup, so a what-if against the deck is noticed whether or not it reports.

`Action::Produce` drops only the acting seat's own cities: it writes one of
that seat's queues, and nothing of another seat's. The live Civilization VI
seat, the gene screen and `simulate` do not turn any of this on.

One binary, `civvis site-bench --turns 150` with and without
`--no-kept-yields`, on a GitHub runner:

| Seed | Majors, nothing kept | Majors, kept | | Whole run | | Checkpoints |
| ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 7 | 37.46 s | 30.12 s | −19.6% | 46.57 → 39.23 s | −15.8% | identical |
| 8 | 34.53 s | 27.19 s | −21.3% | 42.98 → 35.91 s | −16.5% | identical |
| 9 | 38.96 s | 30.67 s | −21.3% | 49.09 → 40.76 s | −17.0% | identical |
| 10 | 36.01 s | 29.16 s | −19.0% | 44.72 → 38.18 s | −14.6% | identical |
| 11 | 35.84 s | 28.15 s | −21.4% | 44.95 → 37.09 s | −17.5% | identical |

Turns 101 to 150 alone are 24% to 27% faster for the majors (seed 7: 22.12 s
to 16.70 s). Two thirds of all city-yield reads in a seat's turn are answered
from what was kept (seed 7: 134,122 reused, 66,660 derived). Keeping only the
rivals' gives about half of it (seed 7: 37.46 s to 33.39 s).

⚠ **The audit could not see the one bug this had, and the save comparison
did.** `Game::audit_rival_yields` derives every reused answer again and
compares. The first build that kept the acting seat's own cities passed it
over 150 turns on two seeds and still played a different game from turn 26.
The values were never wrong. The policy scorer does not read the *answer* of
its baseline sweep: it opens `trace_policy_reads`, which records every policy
effect the sweep *asks*, and calls a card inert when it names none of them. A
sweep answered from what was kept asks nothing, so every card read as inert
and the seat stopped changing its deck — and under the audit every reuse
re-derives, which asks the questions again and hides the fault. Nothing is
reused while a trace records now, and `site_bench`'s tests play one seed with
and without and compare the saves, which is the test that sees a caller that
depends on a derivation having *run*.

**A browser frame steps quietly (#5067).** `advance_one_frame` cloned every
action of the turn into a `Vec` it then dropped. The state document is 6% of
a game, so this is the free part and the rest of the document was left alone.

What is left on this world after the three, in the order a profile ranks it:
the unit phase (30% before any of this, and flat: builder sweeps 8.5%, the
military step 13% across ten helpers, `plan_battle` 4.6%), the acting seat's
own cities between its own actions, city-state turns (about a tenth), and
`memcmp` under the string-keyed effect lookups.

### Genes are not the lever

Asked directly on the day: would pruning old genes speed the site up. The gene
screens already answer it, because every screen fits a compute cost per gene
(`compute_cost_pct`, percent of seconds per completed turn per seat carrying
the gene). In the 30,000-seat screen of 2026-11-04, of 651 genes exactly one
is measurable: `unit-preservation`, +16.7% a seat, z = 14.5, and it is off in
the deployment genome. The other 650 show 19 above z = 2 and 14 below −2,
which is what chance gives; the mean is 0.03% ± 0.04% a gene. A gene that is
off is one branch. The cost above is not genes as such, it is a handful of
passes recomputing the same empire-wide numbers.

### The browser build's own profile: ordered maps, not string compares

⚠ **The 39.7% below is the wrong build's number.** It was read from a module
built without LTO and without `wasm-opt`, because that was the build with
function names. #5081 then named the frames of the *published* module from
Binaryen's own function map, and #5088 replayed those profiles: ordered maps
are **8% to 10%** of the engine a visitor runs, not two fifths. Without
link-time inlining every small tree method keeps its own frame and its own
call overhead; the optimizer folds most of that away. The direction held —
`memcmp` is not the browser's problem, the tree walks are a real cost — and
the size did not. Read the table as the shape of an unoptimized build, and
size a lever from the published module's profile (`tools/site_wasm_profile.py
--symbols DIR --wasm FILE`).

The native table above put `memcmp` at 9.6% of self time, and an obvious next
guess was that WebAssembly pays more for it: there is no wide compare to lean
on there. The module's own profile says otherwise, and says the native table
would have picked the wrong lever.

A module built with function names (no LTO, sixteen codegen units: eight
minutes), driven by `tools/site_wasm_frames.mjs` under `node --cpu-prof` for
130 turns of seed 7 and read by `tools/site_wasm_profile.py` — 33.9 s sampled,
all of it in the engine:

| Self time | |
| ---: | --- |
| 39.7% | `BTreeMap` and `BTreeSet` |
| 4.0% | the allocator (`dlmalloc`) |
| 3.3% | hashing (SipHash, `specmap::hash_key`) |
| 0.4% | `memcmp`, `bcmp` |

The compare is still paid for: it is inlined into the tree search, so it
shows as the search. What the native build spreads over `memcmp` and a dozen
small tree functions, the module concentrates in the tree walk, a chain of
bounds-checked loads with no wide compare underneath. The ordered maps by
what they hold and what was asked of them:

| Self time | Asked | Holding | What that is in the engine |
| ---: | --- | --- | --- |
| 6.1% | search | `Name` | tech, civic, building, policy and district lookups |
| 4.3% | search | `String` | the string-keyed effect maps (`effects.get("…")`) |
| 4.3% | iterate | `Name` | walking a seat's techs, civics, policies, a city's buildings |
| 4.1% | iterate | `Unit` | walking every unit in the world |
| 3.9% | iterate | `City` | walking every city in the world |
| 7.7% | all | primitive keys | ids and positions |

No single caller owns it. The largest are `in_enemy_zoc_for` 1.3%,
`refresh_visibility_snapshot_with_world` 1.2%, `policy_effect` 1.1% and
`entry_at_neighbor` 1.1%, then a long tail. So this is not a hot loop to
fix but a choice of container to revisit: units and cities by dense id with
their ids kept in order (the walks are in id order and the saves depend on
it), and the `Name`-keyed sets and maps indexed by `Name::id`. Neither is
attempted here. Both are play-identical by construction and both are large.

### The same day, on the published engine

The front page was promoted to a build carrying #5063, #5065 and #5067. The
two published modules, driven by `tools/site_wasm_frames.mjs --split` on seed
7 to the end of the game (turn 178), one run each on a host at load 15:

| Published module | Frames, whole game | Turns 101-150, a frame |
| --- | ---: | ---: |
| `9092f9c72`, before | 44.87 s | 359 ms |
| `cc6647d83`, after | 40.18 s | 299 ms |

About 10% of a whole game and 17% of its late turns, on the optimized module:
less than the 16% the same change measured on a native runner, as the
optimizer had already taken some of what the change removes.

### Where a site game goes now, by line

`tools/profile_civvis.py --site --lines` on `main` at `2c24af430c` (after
#5053, #5063, #5065, #5074, #5086), seed 7, 21 s of CPU across turns 35 to
165. Inclusive share of the stepping thread:

| | Share |
| --- | ---: |
| the unit phase (`advanced_units`) | 43.6% |
| ... builders | 12.1% |
| ... military units of the majors | 15.1% |
| ... settlers | 7.9% |
| `Game::city_yields` (was 38%) | 17.8% |
| city-states and barbarians (`BasicAi::take_turn`) | 11.9% |
| `Game::apply`, the end and start of turns included | 11.9% |
| `movement_risk_frame_for_group` | 10.2% |

Inside `take_turn_inner`, by the line that called (none of these has a frame
of its own in a symbol profile):

| Line | Share | Calls |
| --- | ---: | --- |
| `advanced.rs:26394` | 6.6% | `advanced_gold_spending`: every legal purchase scored every turn, a `speculative_clone` for each that survives the first cut |
| `advanced.rs:26754` | 4.7% | `culture_budgeted_base_cities` → `BasicAi::cities` |
| `advanced.rs:26612` | 4.4% | `run_idle_queue_claims`, 4.2% of it `backlog_builder_claim_candidate` (#5093's subject) |
| `advanced.rs:26592` | 3.2% | `science_spaceport_production`, 2.8% of it reading the race on its first line (fixed in #5099) |
| `advanced.rs:26335` | 2.6% | `research_with_government`, 2.1% of it `revise_policy_deck` |
| `advanced.rs:26097` | 2.5% | `victory_focus`, the turn's own reading |

And in the unit phase: `builder_step_toward_job` 5.7% (a risk-aware route
for every Builder every turn), `worthwhile_improvements` 5.1%,
`best_settler_target_cached` 4.2%, and for the city-states `healing_step`
5.3% and `tactical_step` 3.4%. `retreat_step` spends 3.8% of the thread at
one line, fetching `enemy_attack_envelopes`.

### Shortcuts were tried, against a bar, and none is on

Everything above plays the same game faster. What is left of that kind is
small and flat, so the operator approved the other kind for the site:
shortcuts that change what a seat decides a little, each to be tried against
seats that do not take it. `SiteShortcuts` (`src/ai.rs`) is the per-seat
switch, `civvis site-bench --shortcuts NAME --shortcut-seats IDS` plays it,
and `tools/site_pair.py` reads the verdict: every seed twice with the chairs
swapped, a pair scored +1 when the shortcut's seats win both games, −1 when
the others do, 0 when one civilization wins both. The bar was written into
the tool before a game was played: the lower end of the 95% interval of the
mean pair difference above −0.15.

**`race-read-once-a-turn`: dropped unmeasured for strength, because it saved
nothing.** Reading the lane table once per phase of a seat's turn instead of
after every change to the board: 271.9 to 270.6 and 214.2 to 212.9 billion
instructions on seeds 7 and 8 over 150 turns, −0.5%, with the same saves. The
table's cost is its first reading; the repeats were already cheap once the
yields under them were kept. Removed from the code.

**`envelopes-across-own-moves` on the majors: does not pass.** This is
`BasicAi::envelope_cache_across_own_moves`, which the gene screen's world
rejected in August at 43.8% (below). On the site's world it read as saving
11.3% and 8.5% of a 150-turn game's instructions with every seat taking it —
⚠ two seeds, each a comparison between two *different* games, which the
correction below shows is not a measurement. Two runs of the paired test,
different seeds, the bar fixed before both:

| Run | Pairs | Up, level, down | Mean pair difference | 95% interval | Shortcut's seats won |
| --- | ---: | --- | ---: | --- | --- |
| this host, seeds 77200000+ | 60 | 7, 45, 8 | −0.017 | [−0.144, +0.111] | 59 of 120 (49.2%) |
| GitHub runner, seeds 77210000+ | 44 | 4, 31, 9 | −0.114 | [−0.273, +0.045] | 39 of 88 (44.3%) |
| both | 104 | 11, 76, 17 | −0.058 | [−0.157, +0.042] | 98 of 208 (47.1%) |

The first run alone clears the bar by six thousandths and the two together
miss it by seven. That is not a pass: the point estimate is below even in
all three rows, it is the direction August measured, and the seats that took
it were only about 4% quicker than the seats beside them (median 0.961 of
their seconds), because two thirds of the whole saving is not theirs —

**— it is the city-states' and the barbarians', and giving it only to them
changes the game.** With the shortcut on for the small seats alone the same
150 turns cost 252.5 billion instructions against 271.9 (−7.1%; ⚠ one seed,
and wrong — see the correction below), and no major decides anything
differently. But the world they play in is not the same world. Twenty-two
seeds played to the end both ways:

| | City-states standing at the end, of 8 | |
| --- | ---: | --- |
| runner, 10 seeds | 3.8 → 5.2 | up in 7, level in 2, down in 1 |
| this host, 12 seeds | 4.5 → 5.2 | up in 6, level in 5, down in 1 |

About one more city-state survives a game. A barbarian that reads an enemy's
reach against where its own band stood when the pass began walks into more of
it, and a weaker barbarian is a different opponent for everybody, not a
faster one. It was offered to the operator as a 7% that buys a visible change
to the game. It is off, and the 7% was not real:

**⚠ Correction, the same evening: the small seats' shortcut saves under half a
percent, and the "7%" was the noise of comparing two different games.** The
operator took the offer, and the branch that seated it (#5118, closed) was
measured before it shipped — five seeds, 150 turns, one binary with and
without `--plain-seats`:

| Seed | Plain | Small seats take it | Instructions |
| ---: | ---: | ---: | ---: |
| 7 | 323.1 B | 325.5 B | +0.7% |
| 8 | 287.1 B | 269.2 B | −6.2% |
| 9 | 299.4 B | 321.8 B | +7.5% |
| 11 | 299.3 B | 315.0 B | +5.2% |
| 12 | 281.0 B | 289.2 B | +2.9% |

Median +2.9%. Once a game plays differently its total moves by several
percent in either direction — another city-state alive is another roster of
units for every seat to plan around — and a single seed's −7.1% was one draw
from that. What the shortcut does to the seats that take it is the honest
reading: the small seats' own turns were 1.2%, 5.7% and 4.5% quicker on the
three seeds the host did not park, and they are a tenth of a game. The same
goes for the 11.3% and 8.5% above: the majors that took it were 4% quicker
than the majors beside them, which is the whole of it.

⚠ **A change that alters play cannot be sized from the instruction count of
one game against another.** Size it from the seats' own seconds inside one
game (`site-bench` prints them), or over enough seeds for the divergence to
average out. A same-game change has no such problem: its two runs are one
game, and each of the three below reads within a point of itself across
seeds.

What the readings say together: the cheap staleness that remains is in the
tactical layer, and the tactical layer is where staleness costs.
⚠ This paragraph first said the exact route — an enemy's envelope recomputed
only when a move lands inside the tiles it is sensitive to — "is the one that
is left". It was not left: #2163 built it in August and
`compute_enemy_attack_envelopes` has run on it since. What its recomputes
cost today is the price of moves that really do land in an enemy's reach.

### Three passes that did the same work many times (−12.2% together)

The profile of the day's `main` (`8732a09d22`, seed 7, turns 40 to 170, the
city limit off so the majors hold 11 to 18 cities) put a fifth of the
stepping thread in `city_citizen_plan_weighted` and named three passes. Each
is fixed the same way — the work is done once instead of many times, and the
game is the same game. Instructions for 150 turns of the site's world with a
document every frame, each change alone against the commit it branched from,
every save and document checkpoint identical:

| | Seed 7 | Seed 8 | Seed 9 | Runner, site, 100 turns | Runner, gene-screen world |
| --- | ---: | ---: | ---: | ---: | ---: |
| the Builder backlog, counted once a pass (#5122) | −5.26% | −4.53% | −4.73% | −2.38% | noise |
| the gold pass prices before it scores (#5123) | −6.48% | −6.90% | −6.59% | −4.35% | −2.29% |
| a strike reach read off the board (#5126) | −1.03% | −0.84% | −1.10% | noise (−0.31%) | −3.23% |

**The Builder backlog (9.0% of the thread).** `worked_backlog_builder`
decides whether *one* city trains a Builder by counting the unimproved worked
tiles of the *empire*, a citizen assignment for every city, and two passes
ask it once per city: C cities, C × C assignments. `codex-speed` had already
written the memo for that count (#5093) and closed it for showing no gain.
It showed none because nothing held a query scope around either pass, so
each city's call was the outermost scope of its own and the memo never
answered. #5122 is that memo plus the two scopes.
⚠ A memo that lives in a query scope does nothing for a caller that holds no
scope. Before concluding a cache does not pay, count its hits.

**The gold pass (8.6%).** Every turn each major listed every legal purchase,
valued each one with the whole production scorer, cloned the game and bought
it on the clone — and then refused it for leaving the treasury under its
reserve, which is where most of a menu fails for most of a game.
`gold_purchase_score` now reads `Game::purchase_quote` first, and the loop
stops before listing anything when the treasury is already under the
reserve. Separately, `BasicAi::buy_gold_plot` listed that whole menu to keep
only the plots; `Game::legal_plot_purchases` lists the plots (that alone is
2.3 of the 6.6 points). `CIVVIS_PURCHASE_AUDIT=1` takes the long way round
and reports any disagreement; three games to turn 200 reported none.

**The strike reach (4.6%).** `strike_reach_of` needed a board it could write
to — it wrote the hostile's turn state fresh, flooded, and wrote it back —
so the movement-risk table copied the whole game the first time it had to
recompute an enemy, and each enemy's flood opened a query scope of its own
on the copy. `Game::approach_arrivals_on_a_fresh_turn` asks the flood for
that turn directly: five fields were being written, and on that path they
have two readers. The table's floods now run on the board under one scope.
It is worth three times as much on the gene-screen world, which has six
majors at war, as on the site's four.

As one build the three are −12.82%, −12.04% and −12.19% of those same three
games, again with every checkpoint identical. What the same profile still
shows:
the citizen plan is computed afresh for every `city_yields` that is not kept
or memoized (20% of the thread before the backlog fix, which accounts for 5.5
of it), `pick_item` still takes the backlog census once per city with a
`Produce` between cities (1.2%), and the full purchase menu is still listed
up to twice a seat-turn (3.5%).

### What a kept yield is made of is kept with it (−2.1% when written, −0.5% when merged)

After the three cuts above the citizen plan was still the largest single
cost in a site game. `Game::keep_rival_yields` kept each city's *yields* between a seat's passes
and threw away the two things a yield is made of that other callers ask for
by themselves: the citizen plan (the Builder census, the worked-tile test and
the state document ask for the plan and never the yield) and the luxury split
(every city's amenities ask for the whole empire's, so a caller holding no
query scope across the cities re-split the empire once per city).

`KeptDerivations` holds all three in the same two maps, filled and read under
the same conditions and dropped by the same events, so nothing new decides
when a kept answer is stale. `--audit-kept-yields` re-derives every reused
plan and split as it does every reused yield. Instructions for 150 turns,
every checkpoint identical: −2.06%, −2.12%, −1.97% (seeds 7, 8, 9).

⚠ **Those three readings are 2026-11-11's, and the site's world has shrunk
since.** The change waited four days for a merge. Measured again on
2026-11-15 with `main` at `afb11185a8` merged in, the release build, one run
a seed, base and candidate alternating: 169.92 to 169.10, 154.29 to 153.46
and 152.52 to 151.69 billion instructions, **−0.48%, −0.54%, −0.54%** (seeds
7, 8, 9), every save and document checkpoint identical, and three audited
games (seeds 7, 8, 11) reported nothing. It is a quarter of the first
reading, and the game it is measured on is a smaller one: the majors end
seed 7 on 9 to 14 cities where the profile above found 11 to 18, and that
game's planning asks for 84,871 city yields with keeping on (37,802 reused,
47,069 derived) where the table further up counted 200,782 (134,122 and
66,660). Fewer cities asked about less often leaves less to keep. The
profile shares in the next paragraph are the earlier world's as well.

**What is left, and why it is not in this change.** A profile of the result
(seed 7, turns 40 to 170) still has 26% of the thread deriving city yields
(the plan is 17 of those points and the luxury split 5), and 8 points of the
26 is one caller: the culture forecast, which reads every
*rival* city's culture. Counted over one 150-turn game, the four majors
issued 35,303 actions, the lane table was rebuilt 1,127 times and the
forecast ran 1,801 times, three a seat-turn, and each run found the rivals'
kept yields already dropped: every action but `Produce` drops them, and so
does any tile write anywhere (27,000 of those actions were a unit moving).
Almost none of those can change what a rival's city yields, but "almost" is
not a rule. Keeping rival yields across the acting seat's own unit moves and
its Builders' improvements needs a write-set argument per action type and a
finer tile rule, checked by the audit over many seeds; that is the next 5
points and it is a change to review on its own.

⚠ **One cargo target directory cannot be shared between worktrees.** Cargo
decides a crate is fresh by comparing its sources' modification times with
the last build's, by path *relative to the package*, so a second worktree
whose files are older than the first one's build is reported `Finished`
without being compiled and the binary is the first worktree's. That produced
a "candidate" here that was byte-identical to its base. `touch` a source
file before each build, and check the binary for a string only the change
has.

## 2026-09-09: the flood paid for arrivals it threw away (−4.30%)

A call-tree profile of the real batch workload — `gene_screen --games 6
--turns 250`, release binary, `/usr/bin/sample` over a 150s window, 114,225
samples — put four families at the top. Three were acted on, and the results
are a lesson in how far a self-time share is from a saving.

### The one that paid: `relax_movement_into`

`relax_movement_into` ran `passable`, `unit_step_cost`, `capped_moves_at` and
the zone-of-control walk for **every** neighbour, and only then applied the
improvement test. Every interior tile is reached from all six of its neighbours
and re-pushed on each improvement, so much of that work was computed and
discarded — and `in_enemy_zoc_for`, the expensive part, visits all six
neighbours of the arrival, every unit standing on them, and a
`zone_of_control` effect lookup per neighbour. Measured under
`approach_reach ← strike_reach_of ← movement_risk_frame_for_group`:
`in_enemy_zoc_for` 2.0%/4.7% self, `defensible_district_owner_at` 1.1%/2.6%,
`entry_at_neighbor` 1.8%/2.9%, the family 7.5–15.0% inclusive depending on how
much fighting the sample caught.

The guard is an arithmetic proof rather than a heuristic. `unit_step_cost` ends
`cost.max(0.0)` and asserts "a step never grants movement"; `rem > 0` is already
guaranteed; `(rem - cost).max(0.0) ≤ rem`; `.min(capped_moves_at(..))` only
lowers it; and both `FloodArrival::arrival` implementations either keep the value
or zero it for a zone of control. So `score ≤ rem` unconditionally, and a tile
already holding `rem` or better can never lose the strict `>` test. Skipping
there writes nothing the test would have written and pushes nothing it would
have pushed, so the LIFO order, the `nbrs` order and the strict `>` that decide
which parent `path_to` returns are untouched — the same argument the sibling BFS
already makes for its own early skip.

| | gate shape, 15 pairs, 120t, `--shape flat` |
| --- | ---: |
| baseline | 159.71s user CPU / 1800 turns = 0.088726 s/turn |
| candidate | 152.41s user CPU / 1800 turns = 0.084673 s/turn |
| **median** | **−4.30%** per completed turn |
| spread | IQR 1.71pp, resolves ±0.65% |
| pooled / whole game | −4.57% / −4.57% |

Same game on all 15 pairs.

### The one that did not: a loop-invariant city-state predicate

`regional_building_effects_uncached` asked
`grants_city_state_unique_bonus(city.owner, "Mexico City")` once per building of
every city, expensive-side-first in an `&&` so the cheap district test could
never short-circuit it. The profile put that predicate at **7.2% self**, the
largest single self-time entry under `regional_building_effects` (15.6%
inclusive), and the expected saving was 5–9%.

**It measured −0.55%.** The reason is the shape of the function, not the shape of
the loop: its first line returns early when that city-state was never drawn into
the game, and the 7.2% was aggregate across all twelve call sites of the
predicate. **Mexico City is in none of the gate's five seeds.**

| workload | median | resolves | verdict |
| --- | ---: | ---: | --- |
| gate seeds, 120t | −0.23% | ±0.34% | inside its own resolution |
| seed 900011, 250t, Mexico City present | −0.56% | ±0.29% | resolved |
| seed 900022, 250t, Mexico City present | −0.55% | ±0.16% | resolved |

⚠ **A city-state's code is only reachable when the seed draws that city-state.**
A five-seed gate cannot see the expensive branch of any
`grants_city_state_unique_bonus` call whose city-state it never rolls. Attribute
by call tree *and* by reachability.

### The instrument was pointed at the wrong world

Both readings above were taken with `--shape flat`, and that flag is new. Until
today neither `speed_ab.py` nor `profile_civvis.py` passed a topology, so both
measured `civvis simulate`'s default `MapTopology::Planet` while `gene_screen`
plays `MapTopology::default()` = `Flat`. See the section on it further down; the
short version is that the globe runs `Sphere::distance` and `arc_is_clear`, which
the batch never executes, and the three absolute readings in
`docs/speed_ledger.json` had to be superseded rather than relabelled.

### The profile after the day's work — and the first one taken on the right map

Re-profiled on `main` at `38858432`, quiet host (load 1.35), `ci` profile through
`tools/profile_civvis.py`. **This is the first profile this tool has produced at
the topology the batch actually plays**; every earlier one sampled a globe (see
below). It supersedes the ranking that guided the changes above, which predates
the flood skip.

Named leaves, share of running samples:

| | |
| ---: | --- |
| 3.66% | `_xzm_free` |
| 3.23% | `_platform_memcmp` |
| **2.28%** | **`ai::BasicAi::safe_healing_step`** |
| 1.94% | `slice::binary_search` |
| 1.65% | `Game::suzerain_of_uncached` |
| 1.41% | `Game::build_reverse_flow_field` |
| 1.34% | `BTreeMap<String, _>::get` |
| 1.33% | `ai::BasicAi::attack_envelope_fingerprint` |
| 1.20% | `Game::class_can_traverse` |
| 0.87% | `Game::tile_has_visibility_line` |

Unnamed, attributed by caller (the third of the profile a flat table drops):

| | |
| ---: | --- |
| 2.14% | `Vec::clone ← Game::clone` |
| 1.79% | `Vec::from_iter ← Game::entry_at_neighbor` |
| 1.66% | `established_governor_at ← Game::amani_envoy_terms` |
| 1.33% + 1.21% | `Game::in_enemy_zoc_for ← approach_reach` and one more caller |
| 0.83% | `defensible_district_owner_at ← Game::in_enemy_zoc_for` |
| 0.50% | `Game::healing_location ← ai::BasicAi::safe_healing_step` |

Roll-ups: allocator and libc primitives **16.84%**; linker-folded and unnamed
**33.32%** — so treat every share above as a floor.

**Three things to note before acting on it.**

- `safe_healing_step` is now the largest named non-libc entry at 2.28% self, plus
  0.50% under `healing_location`. There is a stale draft, #3200 *"perf: reuse safe
  healing target scans"*, already aimed at exactly this.
- `Vec::from_iter ← entry_at_neighbor` is `air_patrols()`'s `collect()`, inlined.
  It is **not** per neighbour: all three `relax_movement` callers open a memo
  scope, so the whole-board unit scan runs once per flood. 1.79% is the sum over
  many floods, and shrinking it means caching that scan at a longer scope than a
  memo — a turn stamp, as `VisionCache` does — rather than reordering anything.
- `tile_has_visibility_line` at 0.87% is the globe-only visibility arc showing its
  **flat-map** cost for the first time. Earlier profiles put it at 6.8% inclusive,
  which was the globe. Do not size that work from the old number.

### Where this profile stops being actionable

After the day's changes the named leaves are libc and generic — `_xzm_free`
3.66%, `_platform_memcmp` 3.23%, `slice::binary_search` 1.94%,
`BTreeMap<String, _>::get` 1.34%. None of those names a place to change code, so
the next step is attribution, and **attribution is where this tool runs out.**

Re-run with `--parents 'xzm_free|memcmp|binary_search|BTreeMap|suzerain_of_uncached|class_can_traverse'`,
the whole set of those leaves, on a quiet host. Total attributed: **1.34%**, in
three entries.

| | |
| ---: | --- |
| 0.56% | `unit_purchase_cost_for_formation ← purchase_actions_for_city_with_price_memo` |
| 0.46% | `safe_healing_step ← healing_step ← military_step` |
| 0.32% | `safe_healing_step ← retreat_step ← healing_step` |

Everything else sits behind linker-folded frames — **33.32% of the profile is
folded and unnamed**, even with the tool's `-no_deduplicate` `RUSTFLAGS`. So those
leaves have callers the sampler cannot name, and any change aimed at them is a
guess dressed as a measurement.

⭐ **Two of the three attributed entries are the safe-healing scan**, which is
what #3200 removes (−1.02% paired, after the soundness fix). That is the profile
agreeing with a change already in flight rather than pointing at a new one.

**So the honest next move on this axis is not another micro-optimization.**
Today's record is the argument: of six paired changes, the two that paid were the
ones whose loop could be named exactly, and four aimed at leaf shares were neutral
or slower.

⚠⚠ **And do not try to reduce the folding — that experiment is already run and
recorded.** An earlier draft of this section suggested it; `profile_civvis.py`'s
own header disposes of it in five builds, and its whole point is to stop the next
reader re-trying it:

    baseline (the `ci` profile as it ships)                 32.54%
    -C link-arg=-Wl,-no_deduplicate                         31.10%
    -no_deduplicate  -C strip=none                          32.59%
    CARGO_PROFILE_CI_STRIP=none                             31.59%
    CARGO_PROFILE_CI_DEBUG=1  CARGO_PROFILE_CI_STRIP=none   30.35%

Keeping debug info quadruples the symbol table, 35,810 entries to 114,047, and
still leaves 30% folded. Whatever merges those bodies is upstream of the link, and
`-Z merge-functions=disabled` is nightly-only while this fleet is on stable.

**The tool's answer to folding is `folded_by_caller`, not a build flag** — a
folded leaf still sits in the call graph with its parents intact, and the parent is
named. That is the `--parents` run above, and it is already the best this sampler
can do. Improving on it means a different sampler that walks full stacks, not
another link flag.

So the realistic choice is to spend the effort elsewhere until there is a signal
worth acting on.

### ⭐ What five measurements say about where to look

Five changes were paired at the same shape on the same day, and the result tracks
one variable almost perfectly: **how often the code they touch runs.**

| change | frequency of the touched code | result |
| --- | --- | ---: |
| the flood arrival skip (#3287) | per neighbour, per tile, per flood | **−4.30%** |
| hoisting a city-state predicate out of a per-building loop (#3283) | per building, per city | −0.55%, and only on seeds that draw the city-state |
| keying the regional group map by `&str` instead of allocating a `String` (#3298) | per building, per city | noise, +0.05% |
| memoizing a per-player National Parks sweep asked once per city (#3299) | per city | noise, −0.11%, closed |
| `crate::name!()` for `Name == "literal"`, plus a lazy family resolve (#3289) | per district, per city | +0.70%, **slower**, closed |
| three science-lane predicate reorderings (#3293) | per city | +0.28%, **slower**, closed |

Only the change inside the innermost, highest-frequency loop paid materially.
Everything at per-city or per-building frequency landed at half a percent or
worse.

**The reason is that the city-yield tree is already memoized once per city**
inside the enclosing memo scope, so its enormous inclusive share
(`city_yields_inner` 44.3%, `city_amenities` 27.7%,
`city_local_amenities_uncached` 25.4%) is mostly work that genuinely happens once
— not repetition waiting to be removed. The National Parks case is the sharpest
illustration: the sweep it removes is real, and the empty case (a player with no
parks still walking every owned tile of every city) is both the expensive one and
the common one, yet at five to ten cities per scope there is simply not enough of
it to measure.

⚠ **A profile ranks where time is spent. It cannot distinguish time spent once
from time spent repeatedly, and only the second kind can be removed.** Before
optimizing a function, ask how many times it runs per turn and whether a memo
already covers it. Four of the six changes above would not have been attempted
under that test, and two of those four made the simulator slower.

Two candidates were dropped on exactly that test rather than measured:
`war_weariness_amenity_loss` turned out to be a one-line division, and memoizing
`policy_effect` — 141 call sites, seven of them inside the amenities derivation —
is per-city frequency, so the pattern predicts under half a percent.

### Two rejections, both measured slower and both closed

Neither of these shipped. Both were the profile's own suggestions, both are
bit-exact, both passed the full suite, and both are **resolved slowdowns** —
which is why the paired harness exists.

| change | median of 15 pairs | resolves | outcome |
| --- | ---: | ---: | --- |
| `crate::name!("city_center")` in place of `Name == "city_center"` at the three district-family early-outs, plus resolving the family lazily once per sweep | **+0.70%** | ±0.31% | closed |
| the three science-lane `\|\|` chains asking `raced_target()` before `space_race_lane` | **+0.28%** | ±0.17% | closed |

**Why the interned comparison lost.** `Name == "literal"` goes through `impl
PartialEq<str> for Name`, which the profile counted as a registry deref plus a
`memcmp` — but the registry entry carries a `head` byte and the strings are
short, so that comparison is already cheap. `crate::name!()` is a per-call-site
`static OnceLock<Name>`, so every evaluation pays an atomic acquire load and a
branch. Swapping one cheap thing for another cheap thing left the added
`Option<Name>` and `get_or_insert_with` closure of the lazy resolution as the
net effect.

This **corroborates the standing row in "Largest remaining opportunities"**,
which already records the full effect-map conversion as "exact but a 0.3% CPU
loss". The profile's suggestion to sweep the roughly 977 `Name == "literal"`
sites in the five hot files as a broad low-risk win is now measured, at three
of those sites, as a loss. Do not take that sweep without pairing it.

**Why the lane reorder lost.** `space_race_lane` short-circuits on the
`lane_space_race` field before it reaches `victory_focus`, so it is only
expensive when that gene is on; and `raced_target()` returns `None` in the
common case, so asking it first does not skip anything. The reorder saves the
empire sweep only for a seat already racing Science, and pays one extra field
read on every seat that is not. In this workload the second case dominates.

⚠ The lesson both share: **"expensive predicate first in an `&&`/`||`" is a
smell, not a finding.** Two of the three reorderings tried today lost, and the
one that won (#3283, −0.55%) won by a twentieth of its estimate. Only the change
that removed *work* rather than reordering it — the flood skip — paid.

### Method notes worth keeping

- **15 pairs at 120 turns resolves about ±0.35%** on a quiet `mbp-m5-max-128`.
  The same 15 pairs with a `cargo test` running alongside resolved only ±1.91%
  and wasted the run — the median survives contention, the spread does not.
- **Cost that scales with cities and buildings needs 250 turns.** At the gate's
  120 the empire is too small to show it, which is how a change that pays −0.55%
  at 250t read −0.23% and unresolvable at 120t.
- **An eager hoist can be a pessimization.** Resolving a district family once
  before a city sweep, rather than lazily on first need, measured **+0.96% —
  slower** — because a city with no districts, or one whose first district is the
  family asked about, previously walked no chain at all. `speed_ab.py`'s own
  docstring already records this shape ("a hoisted allocation measured as an
  improvement was a 10x pessimization once counted properly"); it is easy to
  repeat.

## 2026-08-23: the 9% BTreeSet row was never the attack envelopes

The section below ranks *"the next target is `AttackEnvelopes = Vec<(u32,
Arc<BTreeSet<Pos>>)>`"* on the strength of `BTreeSet<Pos>` holding **9.0% of
the main thread**. The row is real. The attribution was not.

`sample`'s collapsed self-time list gives a symbol, not a caller, and
`BTreeMap<(i64,i64), SetVal>` is every `BTreeSet<Pos>` in the binary at once.
Walking the call tree instead of reading the symbol name puts **92% of those
samples in one line**: the `seen` set of the naval-recon flood fill in
`BasicAi::naval_recon_can_chart_from`. Same command as that section, `ci`
profile, `--map continents`:

| symbol, main-thread share | |
| --- | ---: |
| `BTreeSet<Pos>::insert` | 9.02% |
| ├ `naval_recon_ship_can_chart` (via `AdvancedAi::naval_explorer`) | 8.3% |
| └ everything else, envelopes included | 0.7% |
| `naval_recon_ship_can_chart`, inclusive | **13.19%** |
| `evacuation_tile`, inclusive | 1.31% |
| `incoming_damage`, inclusive | 1.31% |

So the two changes that section ranked first and third were aimed at 0.7% and
2.6% of the run, and the 13% sitting beside them had no entry in this file at
all. #2033 gave that walk an early exit and its docstring still says *"building
it was 13% of the simulator"* — the early exit is exact and it works, but its
worst case is a fully-charted body with no frontier, which is what a settled
game mostly has, and that case still has to exhaust the ocean to answer "no".
What was left after the early exit was the price of the *set*.

**⚠ Read a `sample` self-time row as a symbol, never as a subsystem.** This
file has now mis-ranked a target that way once; the collapsed list is a lead,
and the call tree is the finding.

### What was done

Four changes, all exact, all verified by `tools/speed_ab.py` reporting the
same report digest on every paired seed.

1. **The naval-recon visited set is a dense table.** `TileGrid::index_of` is
   documented for exactly this — *"callers that keep their own per-tile table
   index it by this"* — and `seen` is only ever tested and set, never iterated,
   so the frontier order, the tile count and the early-exit point are the ones
   a `BTreeSet` gave. `naval_recon_early_exit_agrees_with_the_full_walk` still
   checks the walk against the reference `naval_recon_waterway`, which keeps
   its tree.

2. **`incoming_damage` tests its sources before pricing its defender.** It
   cloned the unit, ran `unit_strength` and read `tile_defense_bonus` first,
   then discovered on most tiles that no envelope covered them and no walled
   district could see them — and a garrisoned tile threw away three answers it
   had already paid for. The empty folds it replaces returned exactly
   `IncomingDamage::default()`, and `default().merge(default())` is
   `default()`.

3. **`retreat_step` stops pricing the escape from a tile nothing can reach.**
   It runs for every military unit of every seat every turn — 87% of that bill
   is on city-states and barbarians, per the 2026-08-22 section below — and on
   a quiet tile it priced a heal rate, a City Center's ownership and a suzerain
   only to read `0.0`, conclude "not lethal" and return `None`. The pre-test is
   `anything_can_reach`, the same source scan `incoming_damage` performs
   anyway. `a_tile_nothing_can_reach_prices_at_exactly_zero` asserts the
   implication the skip rests on over a real board rather than arguing it in a
   comment.

4. **`AttackEnvelopes` holds a sorted slice.** Decided on counted work; see
   the section below for the numbers and for why the clock could not decide
   it. `Game::attack_reach_from_flood` also built the answer twice — a
   `BTreeSet` that its caller re-collected into a second one — and now builds
   one `Vec` the envelope adopts.

`safe_healing_step`'s whole-map scan now takes its covered-tile union from a
cache keyed on the envelope table's own `Arc` — pointer identity is sound as
the key because the entry holds that `Arc`, so the allocation cannot be freed
and reused underneath the comparison, and `enemy_attack_envelopes` builds a
fresh one whenever the envelopes change. ⚠ That one is an argument, not a
measurement: the set is identical and the cache can only turn several builds
of it into one — `military_step` reaches `safe_healing_step` up to three times
for one unit on one board — so it cannot cost more than a mutex and a pointer
comparison. It is not separately priced and should not be quoted as a number.

### The paired reading

The tree's own harness gained a `--map` option the same day (#2328); this is
its method at the standard screen shape — 6p 74×46, 9 city-states, 250 turns,
online — 8 paired games:

| seeds | baseline | candidate | | |
| --- | ---: | ---: | ---: | --- |
| 7311001–08, continents | 513.09 s | 492.56 s | **−4.00%** | host load 17–50 |
| 7311001–08, `tennis_ball` | 411.13 s | 405.71 s | **−1.32%** | host load 30–44 |

**Same game on every paired seed**, which is the correctness proof this change
needed: three of the four edits skip work and the fourth changes a container,
and a matching digest on eight 250-turn games says none of them moved a
decision.

⚠⚠ **THE TWO ROWS ARE THE SAME BINARY PAIR AND THE SAME EIGHT SEEDS.** The
only difference is the map, and it is worth **three times the answer** — which
is the point of the subsection below on what the gate could not see. Quote the
continents row: it is the shape every `gene_screen` batch pays.

⚠ Taken while sibling agents held this host at load 17–95. `speed_ab.py`
interleaves the arms seed by seed and flips their order, so the *paired delta*
survives that and the absolute totals do not. The evidence each change was
actually decided on is load-independent: the `sample` share table above and
the allocation counts below.

### Rejected, with the number: the envelope union as a membership test

The first version of change 3 answered it from that cached union: one binary
search instead of one per envelope. `sample` priced the union build at **1.8%
of the main thread against the 1.2% the skip saves**. Building an 800-tile
union to answer a single membership question is a loss, and the union earns
its keep only across `safe_healing_step`'s 3,400-tile scan. Recorded here
because the reasoning for it was good and the measurement was not.

### The envelope representation: decided by counting, not by the clock

The change that section ranked first was built, measured, reverted and then
restored, and the round trip is the useful part.

Measured on the clock it reads **+1.17%** and **+0.20%** — paired,
`tools/speed_ab.py`, 4 seeds each, 6p 60×38 6CS 120t online, reports agreeing
on every seed, host load 6.5 and 5.6:

| seeds | baseline | candidate | |
| --- | ---: | ---: | ---: |
| 7311001–04 | 42.87 s | 43.37 s | +1.17% |
| 7311010–13 | 38.90 s | 38.98 s | +0.20% (inside the noise floor) |

Both are inside the band #2339 has since shown this fleet cannot resolve the
*sign* of, so neither is evidence of anything, and no quiet window would have
made them evidence. Counted instead, with a counting `GlobalAlloc` over one
250-turn 74×46/9CS continents game at seed 7311001 (deterministic: two runs of
the same arm differed by 3 allocations in 375 million):

| arm | allocations | bytes |
| --- | ---: | ---: |
| `Arc<BTreeSet<Pos>>` | 375,799,768 | 45.13 GB |
| sorted `Vec<Pos>` | 374,642,802 | 44.87 GB |
| **difference** | **−1,156,966 (−0.31%)** | −253 MB (−0.56%) |

And the shape of the workload, counted in the same run: **271,484 envelope
builds against 12,123,375 `contains` calls**, on sets averaging 17.3 tiles —
44 queries per build. The failure mode a sorted `Vec` has here is a set built
once and queried rarely, where the sort costs more than incremental inserts;
this is forty-four times the opposite. Per query, two separately allocated
nodes and ~7.5 linear comparisons (Rust's `BTreeMap` searches a node linearly)
become ~4.1 comparisons over 136 contiguous bytes.

At ~45 ns an allocation that is ~0.05 s, and the query side is worth perhaps
as much again, on a ~43 s game: **an estimated ~0.3%, which no clock on this
machine can confirm.** It is kept because the counted work is strictly lower
on both axes that can be counted exactly, not because a percentage said so —
and **~0.3% is an estimate from counts and must never be quoted as a
measurement.**

⚠ The counting build is not in the tree. It is a `GlobalAlloc` wrapper in
`src/main.rs` incrementing two `AtomicU64`s in `src/lib.rs`, printed at the
end of `ai::run_game`; roughly thirty throwaway lines, and worth rebuilding
the next time a sub-1% change needs deciding.

### What Part 2's target was actually worth

The same brief expected 5–10% from a zero-incoming pre-test in
retreat/healing. `evacuation_tile` and `incoming_damage` are **1.31% of the
main thread each**, so the whole target was ~2.6% before any of it was
skipped, and the changes above take it to 0.68% and 0.68%. The large
inclusive shares `healing_step` and `retreat_step` carry — 27.7% and 24.8% on
this profile, 41.0% and 35.9% on the 2026-08-21 one — are almost entirely
`enemy_attack_envelopes` (17.6%) and the `flow_past` beneath it, not the
evacuation pricing. **That is where the next real win in this subsystem is,
and it is the same problem #2155 left open: the envelope table is rebuilt
whenever one of the viewer's own units moves.**

### ⚠ The paired harness measured a map no screen ran — closed by #2328

While this work was in flight `tools/speed_ab.py` did not pass `--map`, so it
timed `civvis simulate`'s default `tennis_ball`, while `gene_screen`'s
`SCREEN_MAP` is `MapScript::Continents`. Same binary, same 74×46/9CS/250t
shape, one `sample` each:

| | `tennis_ball` (what the harness timed) | `continents` (what every batch runs) |
| --- | ---: | ---: |
| `BTreeSet<Pos>::insert` | 1.29% | **9.02%** |
| `naval_recon_ship_can_chart` | 1.42% | **13.19%** |
| **this change, paired, 8 seeds** | **−1.32%** | **−4.00%** |

The hotspot this section is about was **twelve points smaller on the map the
gate timed than on the map the fleet runs** — invisible to `paired-cost` on
every pull request. It is the same trap the 2026-08-22 section below records
for map *size* (*"every row above it was taken at 60×38 / 6 and measures a
shape no screen runs"*), one axis further in.

**#2328 closed it independently and while this was being written**: the gate's
shape is now `GATE_SHAPE`, pinned field-by-field against `gene_screen`'s own
`SCREEN_*` constants, with `map="continents"`. Recorded here anyway because
the two findings arrived from opposite directions — that one from auditing the
gate, this one from a hotspot that hid behind it — and because the pair is the
concrete size of what a default map costs a measurement.

### ⚠⚠⚠ Third time on this axis: the harness measured a TOPOLOGY no screen ran

The two sections above are map *size* and map *script*. The third leg of the
same trap is the map's **topology**, and it survived both audits because
nothing ever read it.

`gene_screen` builds its world through `GameOptions`, which carries a
`map_topology` field it never sets — so every batch plays
`MapTopology::default()`, which `crates/civvis-rules/src/setup.rs` marks `Flat`. `civvis simulate`
defaults the other way: `map_topology()` in `src/main.rs` falls back to
`MapTopology::Planet`, a closed geodesic globe. Neither `tools/speed_ab.py` nor
`tools/profile_civvis.py` passed `--shape`. So **both** performance instruments
spent every reading they ever took on a globe while the workload they exist to
represent played a flat map.

It is a different game, not a different rendering of one. Same binary, same
seed, same 74x46 / 9CS row, one flag apart:

```
$ civvis simulate --seed 7 --players 3 --turns 8 --width 40 --height 26 --city-states 2
94c6b617c557561f8b4bd47c56636f71
$ civvis simulate --seed 7 --players 3 --turns 8 --width 40 --height 26 --city-states 2 --shape flat
0fc97bf255d7ed0b5d0ecb2136fbe1db
```

And the topology decides which code exists at all, which is the sharpest form
of the "the shape decides WHICH code is hot" argument the sections above make.
`Sphere::distance` and `arc_is_clear` are globe-only: on a sampled globe run
the visibility arc (`tile_has_visibility_line`) was 6.8% inclusive and
`Sphere::distance` 2.85%, against 0.9% and **0.00%** on flat batch runs. A
profiler pointed at the globe cannot see the batch's hot code, and it spends
its readings ranking code the batch never executes.

**Closed by adding the sixth leg to the shape, derived rather than pinned.**
`profile_civvis.screen_topology()` reads `gene_screen`'s own `map_topology:` if
it ever names one and otherwise the `#[default]` variant of `pub enum
MapTopology`, so the screen changing its mind moves both instruments or turns
them red. `GATE_SHAPE` gains `shape="flat"`, `speed.yml` passes `--shape flat`,
and `test_speed_ab.py` pins the literal against that one derivation.

⚠ **The recorded absolutes did not survive it.** `docs/speed_ledger.json`'s
three readings were taken on the globe, so they are absolute costs for a
different game. They are kept under `superseded_readings` with the reason
rather than relabelled, and the first flat reading was taken to replace them:
**0.09025 s/turn** on `mbp-m5-max-128`, ci profile, 5 pairs at 120 turns, load
14.9 — recorded with a spread of 10.9pp, so it resolves only +/-7.2% and is a
starting point rather than a budget.

## 2026-08-22: the movement flood stopped rescanning the world (−10.0%)

Two whole-board facts were being recomputed inside the innermost movement
loop. `flow_past` calls `can_enter_past` once per neighbour of every tile it
expands, and each call:

1. **walked every unit in the world** looking for an enemy air patrol over the
   tile being stepped onto — the code said so in a comment and it was still
   there; and
2. reached `class_can_traverse`, which asked
   `improvements[name].effects["passage"]` — a `BTreeMap<String, f64>` descent,
   `memcmp` per level — for every tile.

Neither answer can change inside a `&self` query, so both moved into the
existing `QueryMemo` scope: `air_patrols` (almost always empty — a patrol needs
a fighter) and `passage_improvements` (a `Vec<bool>` indexed by `Name::id`, one
array read). No invalidation question arises, because the memo is created and
dropped around the query and the board is immutable inside it.

**Measured with `tools/speed_ab.py`, which refuses a speed claim unless both
arms played the same game:**

| seed window | baseline | candidate | |
|---|---:|---:|---|
| 7311001..7311008 | 269.78s | 245.01s | **−9.18%** (air patrols only) |
| 7311001..7311008 | 263.85s | 237.16s | −10.11% (both) |
| 7311020..7311027 | 332.28s | 298.98s | −10.02% (both, quiet host) |
| 7311040..7311047 | 255.64s | 224.53s | −12.17% (both, against merged `main`) |
| 7311060..7311067 | 326.39s | 285.51s | −12.52% (both arms rebuilt at `5f2699fd`, after #2308) |
| **7311080..7311083** | **171.49s** | **152.07s** | **−11.32%** — at the **standard screen shape**, 74×46 / 9 city-states |

⚠ **The last row is the one worth quoting.** #2308 made 74×46 / 9 city-states
`gene_screen`'s bare default, so that is the shape a batch actually pays; every
row above it was taken at 60×38 / 6 and measures a shape no screen runs.
⚠ Rebuild **both** arms at the base the change lands on — `main` moves hourly
here, and a stale baseline flatters or punishes the reading.

*same game on every seed* in all six. The air-patrol hoist is ~9 points of
the 10; the passage table is the last one.

⚠ This is an optimization, not a feature, so whole-game wall clock is the right
measure here — both arms play the identical game, which is exactly the
condition the 2026-08-21 retraction below says makes it valid.

### The profile that found it, and what is left

`/usr/bin/sample` at 1 ms over `civvis simulate --seed 7311001 --jobs 1
--players 6 --turns 250 --width 60 --height 38 --city-states 6 --speed online
--map continents`, self time:

| | before | after |
|---|---:|---:|
| `BTreeMap<(i64,i64), SetVal>` — ~~the `BTreeSet<Pos>` envelopes~~ **the naval-recon visited set, corrected 2026-08-23** | 7.6% | **9.0%** |
| `memcmp` | 5.0% | 6.0% |
| `free` / `malloc` | 7.3% | ~7% |
| `memmove` | 5.4% | 5.7% |
| `tile_has_visibility_line` | 5.1% | 5.5% |
| `BTreeMap<String, f64>::get` | 3.6% | 4.2% |
| `can_enter_past` | 3.9% | **gone from the top 16** |

~~**The next target is `AttackEnvelopes = Vec<(u32, Arc<BTreeSet<Pos>>)>`.** Its
`BTreeSet<Pos>` is queried with `contains` and iterated in sorted order; a
sorted `Vec<Pos>` with `binary_search` gives the identical iteration order and
identical answers with no node allocation and contiguous memory, which should
take a large share of the BTree, malloc and memmove rows at once. Not attempted
here — it touches ~40 sites and deserves its own change.~~

⚠⚠ **WRONG, AND CORRECTED BY THE 2026-08-23 SECTION AT THE TOP OF THIS FILE.**
`BTreeMap<(i64,i64), SetVal>` is *every* `BTreeSet<Pos>` in the binary
collapsed into one symbol, and 92% of that 9.0% is the visited set of the
naval-recon flood fill in `BasicAi::naval_recon_can_chart_from`, not these
envelopes. The paragraph above was written from the collapsed self-time list;
the call tree says otherwise. The envelope conversion was subsequently built and
kept, but on counted allocations rather than on the clock, and it is worth
about 0.3% rather than the large share this paragraph expected. The row itself
is real and is now 0.13%.

⚠ **Read the last section first.** Each profile here superseded the one above
it, and the most recent — 2026-08-22 — corrects the 2026-08-21 section directly
above it, whose whole-game cost figures conflated the feature's cost with the
game-length change it causes. The 2026-08-21 profile supersedes **two** of the
tables below:
the "the profile is now flat" conclusion from 2026-08-17, and the "Largest
remaining opportunities" table under it, whose top row is now 1.1% of the run.
(This line itself said "2026-08-18" while four 2026-08-19 sections sat under
it. A pointer to the newest section is only worth having if it moves.)
Percentages below are diagnostic signals, not an additive decomposition:
library routines such as `memcmp` and `memmove` are costs incurred by several
higher-level systems.

## The harness

⚠⚠ **`tools/speed_ab.py` is the method this file has been describing in prose
since July, and it was not in the tree until 2026-08-18.** Every session rebuilt
it from these paragraphs, and this document already records what that cost: a
real **−11%** change read as **+8%** because the arms ran sequentially instead
of interleaved; one seed reading **+26.7%** purely from another session's games
sharing the host; a hoisted allocation that measured as an improvement and was a
**10x pessimization**.

    tools/speed_ab.py --baseline target/ci/civvis --candidate /tmp/civvis-new
    tools/speed_ab.py --baseline X --candidate X    # the noise floor, here, today

It pairs the arms seed by seed and flips their order between seeds; strips the
timing line and hashes each game report, so a timing difference only counts as
overhead when both arms played the same game; counts other CIVVIS processes
before and after; and reports anything inside ±0.2% as noise rather than as a
result. If the reports disagree it refuses a speed claim entirely, whatever the
timing said — which is the one case where a large clean number is worth least.

Everything below is a reading taken with that method, by hand, before it was a
file. The traps are described in place because they were found in place.

## Representative workloads

Measurements used the `ci` Cargo profile and an otherwise idle serial CIVVIS
process as far as the shared development host allowed. The full-game comparison
used ten adjacent baseline/treatment pairs with four major civilizations, a
44-by-28 map, no city-states, a 200-turn limit, and seeds 7,310,000 through
7,310,009. CPU time is reported because unrelated jobs made wall time noisy.

The rollout comparison prepared the same four-player, 44-by-28 game through
turn 100 at seed 7,310,002, then took the median of four adjacent 5,000-sample
runs for each operation. Headless games disable fog memory, so the no-fog rows
most closely represent simulator and search use.

| Rollout operation | Baseline | Optimized | Latency change |
| --- | ---: | ---: | ---: |
| Clone only | 8.55 us | 8.50 us | -0.6% |
| Clone + move | 50.10 us | 32.15 us | -35.8% (1.56x throughput) |
| Clone + end turn | 301.90 us | 277.30 us | -8.1% |
| Clone + move, no fog memory | 38.60 us | 22.45 us | -41.8% (1.72x throughput) |
| Clone + end turn, no fog memory | 305.35 us | 286.35 us | -6.2% |

Across the ten paired full games, aggregate user CPU time fell from 16.96 to
15.76 seconds, a 7.1% reduction. Every seed was faster. After removing the
elapsed-time line, all ten baseline and optimized simulator reports were
identical. A separate optimized soak completed all 20 requested games.

## Changes retained

Four deliberately small changes produced that result:

1. Monopoly calculation now builds one connected-resource census per player
   and reuses it across every luxury and foreign player. Previously each query
   walked all owned city tiles again.
2. An ordinary adjacent `Move` no longer runs the first-monopoly transition
   scan after success. Moves onto tribal villages, meteor sites, or Barbarian
   Outposts still run it because their rewards can complete a technology and
   reveal a luxury resource. Other action kinds remain conservative.
3. `hex::disk` reserves its exact `1 + 3r(r + 1)` result size, avoiding growth
   copies in a primitive used by movement, combat, yields, and visibility.
4. A per-player/city production catalog retains the complete legal `Item` list
   across the separate read-only passes a city governor makes before acting.
   A successful `Game::apply` clears it, and game clones and saves start empty,
   so normal mutation and search branches cannot reuse a stale menu.

## Live policy-deck counterfactuals (2026-08-01)

The live policy deck was a newly isolated serial island inside an otherwise
parallel single simulation. On a review, it removes and restores every legal
or held card, reading the whole empire before and after each change. The
sampling evidence put this work under `BasicAi::research_with_government`, but
the expensive child was the counterfactual `empire_reading`, not technology
selection.

Two bounded changes keep its semantics intact:

1. Each read-only empire valuation holds one `QueryMemo` scope, so the city
   yield and ownership derivations shared by its cities are reused only while
   the policy slate is unchanged.
2. A fleet with its existing persistent `WorkPool` scores independent cards on
   worker-private game snapshots. Results return in the original candidate
   order, and the authoritative game's existing sort and serial deck commit
   remain the only mutation path. Interactive and baseline `BasicAi` runs
   retain their serial path.

Release `simulate` was measured on two fixed six-player, 74-by-46 maps with
nine city-states, 150 turns, online speed, and seeds 7,311,002 and 7,311,003.
Baseline and candidate order alternated across the two seeds. These are
shared-host elapsed times, so they establish a reproducible directional result
rather than a universal machine-level throughput promise.

| Internal workers | Baseline total | Candidate total | Change |
| --- | ---: | ---: | ---: |
| 1 | 15.150s | 14.067s | -7.1% |
| 4 | 13.968s | 11.404s | -18.4% |
| 18 | 14.183s | 12.057s | -15.0% |

After removing the simulator's elapsed-time line, every baseline/candidate
report had the same SHA-256 hash for each seed and worker count. A focused
regression also compares a full live-deck review with one versus four workers
and requires identical action logs and serialized game state. Four workers
were the best observed count for this limited workload; that is evidence for a
separate default-worker calibration experiment, not grounds to silently cap
all hosts or workload shapes.

### Bounded policy-score fan-out (2026-08-01)

The fleet pool is intentionally still sized by `--jobs`: unit, tactical,
purchase, and visibility frontiers can use every worker. A policy-deck review
has a much smaller independent batch, however, and each active scorer owns a
full `Game` snapshot. The scorer therefore caps only that batch at four active
workers and leaves the rest of the persistent pool available to later work.

This compared the uncapped #761 build with the cap on four fixed six-player,
74-by-46, nine-city-state, 150-turn online games (seeds 7,311,002 through
7,311,005), at `--jobs 18`. Baseline/candidate order alternated by seed. These
are shared-host elapsed times, so they show a directional single-machine win,
not a universal hardware default.

| Policy-score workers | Four-game total | Change |
| --- | ---: | ---: |
| Pool-wide (18) | 23.335s | baseline |
| Capped (4) | 22.764s | -2.4% |

Every normalized report had the same SHA-256 hash for its seed. A fixed
`--jobs 4` report was also identical before and after the cap, as expected
because the limit is already met. The evidence is specific to this clone-heavy
frontier; it does not change the global worker default.

### Single-simulation worker default (2026-08-01)

The remaining global choice is different from a batch default. `simulate`
uses one persistent pool for clone-heavy inner frontiers, whereas `soak`,
evaluation, and other batch commands assign whole independent games to their
workers. On this 18-core host, an omitted `simulate --jobs` therefore now uses
`min(available_parallelism, 4)`; an explicit `--jobs` remains authoritative
and all batch defaults remain one worker per available core.

Four fixed six-player, 74-by-46, nine-city-state, 150-turn online games
(seeds 7,311,030 through 7,311,033) compared four workers with the old
18-worker implicit setting. Run order alternated by seed. As with the other
single-host measurements, this supports the selected default here rather than
a universal hardware claim.

| `simulate` workers | Four-game total | Change |
| --- | ---: | ---: |
| 18 (former implicit setting) | 19.030s | baseline |
| 4 (new implicit maximum) | 18.649s | -2.0% |

Every normalized report had the same SHA-256 hash across worker counts. The
full observed curve also rose from 4 to 6, 8, 12, and 18 workers on the first
two seeds, while explicit user choices remain available for hosts or workloads
with a different knee.

### Bounded purchase-menu fan-out (2026-08-01)

`AdvancedAi::legal_purchase_actions` distributes independent city menus, but
every active worker owns a complete `Game` snapshot. A developed empire often
has only a few cities, so using every persistent-pool worker creates more
snapshots than the menu work can repay. The frontier now has its own cap of
three workers; results are still collected by city index and flattened in the
stock purchase-then-empire order before the authoritative AI chooses an
action.

The three-way calibration used four fixed six-player, 74-by-46,
nine-city-state, 150-turn online games at `--jobs 4` (seeds 7,311,055 through
7,311,058), rotating the run order. It selected three workers rather than a
generic low cap:

| Purchase-menu workers | Four-game total | Change |
| --- | ---: | ---: |
| Pool-wide (4) | 21.404s | baseline |
| Capped (2) | 21.232s | -0.8% |
| Capped (3) | 21.057s | -1.6% |

A separate four-seed default-path confirmation (seeds 7,311,063 through
7,311,066) improved from 19.997s to 19.477s. Together, the eight `--jobs 4`
games improved from 41.401s to 40.534s (**-2.1%**). Four additional explicit
`--jobs 18` games (seeds 7,311,067 through 7,311,070) improved from 23.643s
to 23.138s (**-2.1%**). Every normalized baseline/candidate report had the
same SHA-256 hash. The cap is local to this clone-heavy, bounded frontier; it
does not resize the fleet pool or alter the single-simulation worker default.

### Advanced-unit planner fan-out: rejected (2026-08-01)

`AdvancedAi::advanced_units` is also clone-heavy, but unlike the policy and
purchase frontiers it is a broad, expensive unit-intent planner. Its existing
dynamic batch gives every worker a private game and planner state, then plans
many general units from it. A local cap would preserve intent order and replay,
but did not repay the lost planning throughput.

Three alternating release comparisons used the same six-player, 74-by-46,
nine-city-state, 150-turn online workload. Each baseline/candidate pair had
an identical normalized report hash.

| Pool / cap experiment | Seeds | Baseline total | Capped total | Change |
| --- | --- | ---: | ---: | ---: |
| `--jobs 4`, pool-wide 4 vs cap 2 | 7,311,081–084 | 21.71s | 22.59s | +4.1% |
| `--jobs 4`, pool-wide 4 vs cap 3 | 7,311,085–088 | 22.62s | 23.47s | +3.8% |
| `--jobs 18`, pool-wide 18 vs cap 4 | 7,311,089–092 | 18.50s | 18.94s | +2.4% |

No unit-planner cap is retained. This is a useful boundary on the earlier
worker caps: a complete snapshot is not alone evidence that fewer workers
help. The next experiment in this hotspot should reduce work *inside* a unit
intent or reuse a measured immutable derivation, rather than suppress a
planner worker.

## Production-catalog follow-up

The production catalog was the narrow first experiment from the profile. Its
target is a real multi-city decision path: repairs, products, and wonder
fallbacks can each ask for the same city's legal production menu before a
single action is committed. Caching only the fully derived menu preserves the
existing item order and legality checks.

On a release paired measurement of 20 fixed-seed games (four major
civilizations, 44-by-28 map, no city-states, 200-turn limit, seeds 7,310,200
through 7,310,219), aggregate serial wall time fell from 44.57 to 41.34
seconds: **7.2%**, with a 6.8% median per-seed reduction. Baseline ran first
for ten seeds and the catalog build first for the other ten; the two subsets
improved 7.1% and 7.4% respectively. After removing the elapsed-time field,
all 20 paired terminal reports were identical. A separate 40-game,
eight-worker soak on the same map shape also had identical normalized reports
and reduced accumulated per-game time from 230.54 to 221.51 seconds (3.9%).

This is intentionally a targeted result, not a claim that every tiny
production query is faster. A short two-player throughput run was not
consistently improved; the retained cache earns its cost where a developed,
multi-city controller repeats the catalog scan.

Two broader prototypes were rejected rather than kept without evidence. A
borrowed replacement for `units_at` did not materially improve adjacent rollout
runs because most consumers still need a stable snapshot while mutating the
game. Filling `WorldMap::disk`'s final buffer directly was neutral to slightly
slower. An older sphere-cache experiment also remains rejected: admitted-row
lookup improved substantially but cold local lookup exceeded the project's
regression gate.

## Largest remaining opportunities

A post-change main-thread sample contained 8,282 active samples. The profile
was taken immediately before the small `hex::disk` reserve change, which does
not materially affect this ranking.

| Opportunity | Current signal | Promising next experiment | Main constraint |
| --- | --- | --- | --- |
| Intern effect and rules keys | `memcmp` 9.2%, `Name::new` 1.4%, and `SpecMap::position` 1.2% as exclusive leaves | The full effect-map conversion was exact but a 0.3% CPU loss; retry only after isolating a direct typed lookup in a measured hot path | Broad representation change; conversion alone leaves dynamic `&str` callers doing the same comparisons |
| Reuse movement and routing state | Traversal class, neighbors, passability, path checks, entry checks, and routing zones form roughly a 6-7% family | Identify one repeated rule derivation before changing it; generic search buffers and route-local traversal profiles were measured and rejected | Movement rules have many conditional abilities and diplomatic dependencies |
| Remove targeted allocation and copying | `memmove` 5.9% and allocator leaves are prominent; `units_at` alone is 1.4% | Add narrow `tile_occupied` and callback/iterator queries, then migrate read-only and `is_empty` callers individually | These costs overlap the systems above; a wholesale borrowed API showed no win |
| Reduce rollout clone cost | Clone alone is 8.5 us, 38% of the optimized no-fog clone-plus-move latency | Share more immutable state or prototype reversible branch deltas/undo for search | High correctness and determinism risk; cloning is currently the isolation boundary |
| Broaden visibility and yield memoization | Line-of-sight/world-stamp leaves are about 2-3%; yield and adjacency work is fragmented across roughly 3-5% | Extend epoch-keyed memoization and precompute stable adjacency facts | Smaller expected return and potentially high cache-invalidation complexity |

The string/key work is cross-cutting but invasive. With the production catalog
now retained, no generic routing-state reuse is a standing target: a future
movement experiment needs one measured repeated derivation first. These should
be measured independently because removing one source of comparison or
allocation cost will also shrink the apparent library leaves.

Operationally, independent games should continue to use the existing outer
`--jobs` parallelism. Production runs should use `--release`; its thin LTO and
single codegen unit are intentionally more optimized than the faster-building
`ci` profile used for the comparisons above.

## Where the allocations are (2026-07-31)

Every earlier profile here is a *time* profile — `sample`'s leaf ranking, or
inclusive timers around suspect functions. Allocation had only ever been
inferred from `memmove`/`malloc` leaves, which say how much it costs but not
who is doing it. This is the direct measurement.

**Method, and it is cheap to repeat.** A counting `GlobalAlloc` plus a global
slot index and an RAII `Tag` that swaps the slot and restores it on drop, so a
tagged function is charged exclusively and nested tags are charged to the
innermost. It needs no thread-local — the probe is run under `--jobs 1`, and a
lazily-initialised thread-local risks allocating inside the allocator. Roughly
sixty lines in a scratch module plus one tag line per suspect, applied and
stripped by a script; it must not reach a commit.

**One 6p 74×46 150-turn game allocates 13,728,753 times for 3.09 GB.** Game
setup is 142k of that, so essentially all of it is play. That is about 5,700
allocations per seat-turn, and at a plausible 30 ns per malloc/free pair it is
roughly a tenth of the game's runtime — consistent with the allocator and
`memmove` leaves in the time profile.

| site | allocations | share | bytes |
| --- | ---: | ---: | ---: |
| `advanced_units` | 5,842,083 | **42.6%** | 1.70 GB |
| the rest of `AdvancedAi::take_turn` | 3,038,944 | 22.1% | 597 MB |
| `city_yields` | 1,256,361 | 9.2% | 129 MB |
| `units_at` | 1,076,368 | 7.8% | 4.5 MB |
| `wdisk` | 817,304 | 6.0% | 128 MB |
| `begin_turn` | 606,103 | 4.4% | 69 MB |
| `legal_actions_within` | 325,139 | 2.4% | 51 MB |
| `player_unit_ids` | 213,378 | 1.6% | 9 MB |
| `player_city_ids` | 182,495 | 1.3% | 7 MB |
| `route_step` | 89,702 | 0.7% | 292 MB |

**Two thirds of all allocation is the AI's own decision code**, and
`advanced_units` alone is 42.6% of it. That agrees with the long-standing
finding that roughly two thirds of runtime is `AdvancedAi`'s deliberation
rather than the engine's rules, and it says the largest remaining allocation
work is in `src/ai/advanced.rs`, not in `src/game.rs`.

**Read the count column, not the byte column.** `route_step` is the warning:
292 MB — the largest byte figure outside the AI — from only 89,702
allocations, because each search allocates two dense per-tile vectors. Its
leaf time is about 1%. Large, short-lived, lazily-faulted buffers are cheap;
volume of small allocations is what shows up in the allocator leaves.
`units_at` is the mirror image: 1.08M allocations for 4.5 MB, an average of
four bytes, because it clones a one- or two-element `Vec<u32>` out of the
occupancy map.

### Route-search scratch reuse: rejected

The `route_step` byte total also suggested a generation-stamped, worker-local
scratch buffer for A* and breadth-first routing. The prototype preserved the
same search ordering and route rules, then compared release serial games with
six major civilizations, a 74-by-46 map, nine city-states, 150 turns, and
fixed seeds 7,310,500 through 7,310,514. Removing the per-game elapsed field,
all fifteen baseline/prototype reports were byte-identical.

| Five-game block | Run order | baseline | scratch prototype |
| --- | --- | ---: | ---: |
| 7,310,500–504 | baseline then prototype | 10.15s | 10.91s |
| 7,310,505–509 | baseline then prototype | 11.42s | 14.93s |
| 7,310,510–514 | prototype then baseline | 11.03s | 14.75s |

The prototype was slower in every block (40.59s versus 32.60s in aggregate),
so it was removed. It replaces cheap dense initialization with an extra
per-tile generation array and a thread-local borrow on every search; for this
map size, that additional cache traffic loses to the allocator. Future routing
work should isolate traversal or entry-rule derivation instead of retrying
generic scratch-buffer reuse.

### Route-local traversal profile: rejected

A follow-up passed the already memoized `TraversalClass` directly into A* and
breadth-first entry checks, avoiding the memo-map lookup at each neighbor. It
used the same release workload and three fresh five-game blocks (seeds
7,310,520 through 7,310,534). Again, every normalized report was
byte-identical.

| Five-game block | Run order | baseline | direct profile |
| --- | --- | ---: | ---: |
| 7,310,520–524 | prototype then baseline | 12.48s | 13.44s |
| 7,310,525–529 | baseline then prototype | 13.65s | 13.58s |
| 7,310,530–534 | prototype then baseline | 11.33s | 12.23s |

Two losses and one near-tie (39.25s versus 37.46s aggregate) do not clear the
regression gate, so this plumbing was also removed. The profile lookup is too
small relative to the rule checks that remain; future movement work needs a
measured expensive derivation, not a generic memo lookup.

**What this does and does not license.** It ranks allocation, which is one of
the two things this codebase has repeatedly found to be worth removing (the
other being an expensive derivation that is recomputed). It does not by itself
predict a win: the record already contains a neutral result for removing ~30
`String` allocations per citizen plan, and a neutral result for a wholesale
borrowed `units_at`. Take the count column as a ranking of *candidates* and
still A/B each one interleaved.

### The first thing this profile suggested, measured and rejected

The obvious read of the table is that `units_at` is worth attacking: 1.08M
allocations, and 82 of its 183 call sites are an immediate `.is_empty()`, so a
borrow-free `tile_occupied(pos)` removes the allocation entirely at every one
of them. That is also the experiment the opportunity table above proposes.

It was implemented — `tile_occupied` plus 50 converted sites, leaving
`src/ai/advanced.rs` alone to avoid a conflicting branch — verified
byte-identical on nine seed/player combinations, and measured against
`origin/main` over ten interleaved pairs:

| | main | `tile_occupied` |
| --- | ---: | ---: |
| best of 10 | 2.70s | 2.71s |
| median | 3.69s | 3.71s |

**0.996x best, 0.993x median, 52 of 100 pairs, p = 0.88 — a clean null.**
Reverted.

**This is the calibration the count column needed, and it should be read
alongside the table above.** `units_at` allocations average *four bytes*: they
are one-element `Vec<u32>` clones served straight from the tiny-allocation free
list, and a million of them cost no measurable time. So allocation *count* is
not by itself a predictor either — what the record's two paying allocation
fixes had in common was that the allocation also did work (a `format!` builds
and copies a string; a deep clone copies a structure). A malloc/free pair on
its own is nearly free here.

That makes this the eighth consecutive null for "remove cheap per-call work",
and it narrows the standing rule usefully: **the payer is an expensive
derivation that is recomputed, not a cheap operation that is frequent — and
allocation only counts as expensive when something is built.** Applied to the
table above, the interesting rows are the ones with a high byte-per-allocation
ratio inside the AI, not `units_at`.

### Interned effect-map keys: rejected

The remaining string-key opportunity was tested directly. The candidate
changed each numeric rules `effects` table from `BTreeMap<String, f64>` to
`BTreeMap<Name, f64>`, keeping the same lexical `Ord` and JSON string shape.
`Name` also exposed a borrowed `str` lookup so every dynamic caller continued
to compile unchanged. The source was then replayed against the unchanged
baseline over fifteen release headless games: six major civilizations, a
74-by-46 map, nine city-states, 150 turns, and seeds 7,310,700 through
7,310,714.

After removing the per-game elapsed field, all fifteen baseline/candidate
reports had identical SHA-256 hashes. The CPU result did not earn the added
representation:

| run order | seeds | baseline user CPU | interned effect maps |
| --- | --- | ---: | ---: |
| baseline then candidate | 7,310,700–705; 7,310,711–714 | 46.77s | 46.99s |
| candidate then baseline | 7,310,706–710 | 27.60s | 27.57s |
| aggregate | 15 pairs | 74.37s | 74.56s |

The median was a noisy 4.92s versus 4.90s, but the aggregate is a **0.3%
loss**, not an optimization. The mechanical conversion removes duplicate keys
at rules-load time, yet nearly all runtime effect queries still begin with a
borrowed string and therefore retain the original string comparison. It was
removed. A future retry needs one profiled high-frequency caller that can carry
a `Name` all the way to the map lookup; broad key conversion on its own is not
a standing target.

## 2026-08-17 profile — one settler owns a fifth of the game

The ranking table above is from July and its top row (intern effect and rules
keys) is no longer where the time is. This is a fresh `sample` profile of the
current head, taken the same way: `ci`-built `release` binary, one 6-player
74×46 nine-city-state online game at `--jobs 1`, `sample` at 1 ms.

⚠ **Read the `--jobs 1` caveat first.** `sample` counts blocked threads, so the
persistent pool's idle workers show up as `semaphore_wait_trap` — 5,505 of
10,542 samples in the first run. Every percentage below is against the working
main thread, not that total.

### Where the time is

| subsystem | % of main thread |
| --- | ---: |
| `AdvancedAi::take_turn` (all deliberation) | **95.2%** |
| ├ `advanced_units` | 24.4% |
| ├ `advance_unit_serial` | 20.4% |
| ├ `settle_sites_with_limit_cached` | 13.4% |
| ├ `production_value` | 7.8% |
| ├ `research_with_government` | 6.1% |
| ├ `policy_card_score` | 5.3% |
| └ `legal_purchase_actions` | 3.1% |
| `Game::do_end_turn` (the engine's own turn) | 4.6% |
| `refresh_all_visibility` | 4.2% |

**The rules are not the cost.** Everything the engine does to advance a turn is
under ten percent; the rest is the controller deciding what to do. That agrees
with the 2026-07-31 allocation census (two thirds of allocations inside
`AdvancedAi`) and sharpens it.

### One settler owns a fifth of the game

`advance_unit_serial` is 20.4% of the run, and it decomposes almost entirely
into a single unit's target search:

| step | % of the `advance_unit_serial` block |
| --- | ---: |
| `advanced_settler_step` | **98.6%** |
| └ `best_settler_target` | 85.5% |
| &nbsp;&nbsp;└ `best_reachable_settle_site_except_cached` | 79.7% |
| &nbsp;&nbsp;&nbsp;&nbsp;├ `settlement_atlas_values` | 65.4% |
| &nbsp;&nbsp;&nbsp;&nbsp;├ `settlement_static_value_uncached` | 38.3% |
| &nbsp;&nbsp;&nbsp;&nbsp;├ `settlement_adjacency_summary_from_positions` | 23.7% |
| &nbsp;&nbsp;&nbsp;&nbsp;└ `district_adjacency_assuming_…_cached` | 21.9% + 12.4% |

Every other unit in the empire together costs less than the settler's choice of
destination. The shape is `sites × disk × districts`: a scan considers ~154
candidate sites, each valued over its radius-2 disk of 19 plots, and each plot
is tested against every plannable district for adjacency yield. That is roughly
35,000 adjacency evaluations per scan, and a 150-turn game runs 965 scans.

### What was measured and rejected

Two plausible causes were tested and are **not** the problem. Recording them so
the next reader does not re-derive them:

- **Atlas thrashing.** `SettlementAtlas` invalidates on `(turn, map_epoch, pid)`
  and `WorldMap::get_mut` bumps the epoch on *any* mutable tile access, so the
  cache looked certain to be destroyed by ordinary unit movement. Instrumented:
  **428 rebuilds across 906 player-turns**, a 68% hit rate, and forcing the
  atlas to persist across turns and epochs changed misses by only 3% (96,052 →
  92,884) and did not reduce runtime. The turn/player key, not the epoch, is
  what bounds it, and it is behaving.
- **Measured-null flags.** `battlefront_observation`, `deny_leaders` and
  `plan_city_target` are recorded null or near-inert in
  `docs/AI_GAPS.md`, so they looked like free savings. They do not appear in the
  profile at all — under 0.1% each. They are null in value *and* in cost;
  removing them is hygiene, not speed. `plannable_districts`, recomputed once
  per candidate site, is likewise 0.12%.

### Largest remaining opportunities, superseding the July table

⚠⚠ **SUPERSEDED 2026-08-21 — see the re-profile at the end of this file.** The
first two rows below are the ones this table exists for, and they are now
**1.1%** and **0.6%** of the run. Read them as history: what they record about
*why* a scan is expensive is still true, and what they say about *where the
time is* has not been true since the envelope work landed.

| opportunity | current signal | main constraint |
| --- | --- | --- |
| Narrow the settlement candidate set | the settler search is 20% of the run and scores ~154 sites to move one unit | breadth is the score's quality; a prefilter that changes the chosen site changes play |
| Memoize district adjacency per plot | `district_adjacency_assuming_…` is ~7% of the run, re-derived per candidate site over overlapping disks | the "assuming" argument is a counterfactual city center, so the memo key must carry it |
| Allocation volume in the controller | allocator and `memmove`/`memcmp` leaves are ~18% of working samples | unchanged from 2026-07-31; two thirds of it is `AdvancedAi` |
| Existence vs ranking queries | **done** — `settle_site_exists` (#1911) took −4.0% wall with byte-identical play | none; the pattern generalises to any `.is_some()` on a ranked scan |

### The cost-versus-value question

`docs/AI_GAPS.md` records that of the twenty-three production behaviours priced
by withholding, **two were worth keeping and one was actively harmful**; and
that expansion specifically is "the second replicated oracle ceiling" where
**seven decision treatments failed**. Set beside this profile, that is the
uncomfortable pair worth stating plainly: the single most expensive subsystem in
the simulator is the one whose decision treatments have most consistently failed
to demonstrate strength.

That is an argument for measuring the settlement search's *value* at its current
breadth — not for cutting it blind. A narrower scan is a play change and has to
clear the same gate as any other.
## The expansion scan: four skipped questions (2026-08-17)

The July profile above ranked *leaves*. The 2026-08-17 settler profile ranked
*subsystems* and found the settlement scan holding a fifth of the run, so this
round asked a different question — not "which operation is expensive" but
"which expensive derivation is computed and then discarded". Four were, and
removing them is the largest single-round CPU result recorded in this file.

Every change below is answer-identical by construction: it changes *whether* a
value is computed, never how. That claim is checked, not asserted — the four
150-turn, six-player, 74-by-46, nine-city-state, online-speed reports at seeds
7,320,000–7,320,003 are byte-identical to the baseline after the elapsed-time
line is removed, and `advanced_v1_plays_the_same_game_it_always_did` — the
anchor fingerprint over every action the frozen controller applies across five
profiles — is unchanged.

### 1. The Settler arm valued a site it had already decided not to build

`production_value`'s Settler arm opened with `best_settle_site(g, pid,
city.pos, 11)`, plus a whole-map scan once Shipbuilding is in, and then read
that site only inside a gate made of three integer comparisons and a window
test. Every city that was not in the market for a Settler — most cities, most
reviews, and `production_value` runs the arm for each of them — paid a valued
sweep of a 331-plot disk and threw the answer away. The gate now runs first.

### 2. The global prefilter pre-valued the candidates it had just excluded

`settle_sites_with_limit_cached` splits candidates at
`SETTLEMENT_GLOBAL_PREFILTER_LIMIT` so the expensive site value is paid for the
top 512 alone — and then handed `candidates.chain(overflow)` to the atlas,
which valued the overflow anyway. The prefilter saved nothing it did not
immediately give back. The overflow is read only by the `sites.is_empty()`
fallback, which reaches `settlement_atlas_value` per plot on demand and
computes the identical number there.

### 3. The founding-exclusion union was built for the radius that never runs

The union of `wdisk(city.pos, 3)` was materialized only for `radius > 12`,
leaving the two radii the expansion path actually walks — the radius-8 local
pass and the radius-11 scan in the Settler arm — running an O(cities) `wdist`
scan for every plot of the disk. `wdisk(pos, 3)` is exactly the set of plots at
`wdist <= 3`, so the union answers the same question at every radius.

### 4. `adjacent_land` was computed for six placement rules that never read it

`plot_fits_placement_with_neighbors` runs once per (plot, district) — six times
per plot for a stock civilization, across nineteen plots per site. It computed
`adjacent_land` (six map lookups and six water tests) eagerly, and only the
`coast`/`water_park` arm reads it. Moved into that arm. In the same table,
three `Name`-versus-literal comparisons in the district adjacency count
(`terrain == "mountain"`, `feature == Some("forest")`, `Some("jungle")`) became
interned `name!` comparisons: a `Name`/`&str` compare loads the entry out of
the 32,768-slot registry and then compares text, while `Name`/`Name` is one
integer compare, and interning is injective so the answer cannot differ. The
key's family name in the district-name arm is now interned once per key instead
of once per neighbour.

### Result

Paired A/B, alternating baseline and candidate seed by seed so host load falls
on both equally; `ci` profile, `--jobs 1`, eight games per arm.

| comparison | baseline user CPU | candidate user CPU | change |
| --- | ---: | ---: | ---: |
| changes 1–3 vs the branch point | 101.49s | 90.03s | −11.3% |
| change 4 vs changes 1–3 | 83.01s | 78.81s | −5.1% |
| all four vs `origin/main` after #1911 | 91.61s | 75.19s | **−17.9%** |

The last row is the one that matters and it is larger than the first two
compounded, because #1911's `stop_at_first` landed in between: an existence
query now stops at the first qualifying site *and* no longer pre-values the
overflow behind it. The two changes multiply rather than overlap.

### What this round says about the standing rule

The file's standing rule after eight consecutive nulls was: *the payer is an
expensive derivation that is recomputed, not a cheap operation that is
frequent.* All four wins above are the same shape and sharpen it by one word —
**recomputed or discarded**. Nothing here made an operation faster. Three of
the four removed a derivation whose result was never read, and the fourth moved
one behind the branch that reads it. The rejected experiments recorded earlier
in this file — interned effect maps, route scratch reuse, traversal profiles —
all tried to make frequent cheap work cheaper, and all measured null or worse.
That asymmetry is now eight nulls against four wins, and it has never gone the
other way.

## 2026-08-17 the profile after the settlement work, and three rejections

#1911 and #1917 both cut the settlement scan. This is what the profile looks
like afterwards, and three further changes that were built, measured and
**rejected**. All four measurements used the same harness: byte-identical
game reports between arms (so the agent made every same decision and any time
difference is pure overhead), then interleaved runs taking the best of two per
arm per seed. Baseline against itself reads ±0.2%, which is the noise floor
every claim below is judged against.

⚠ **A second session was running CIVVIS games on the same host for part of this
work.** One seed read +26.7% purely from CPU contention. Where a result mattered
it was re-measured with the host quiet, or established with a deterministic
counter instead of a clock.

### The profile is now flat

| leaf | % of working samples |
| --- | ---: |
| `memmove` / `memcmp` / `free` / `malloc` together | **~18%** |
| `vision_input_stamp_with_suzerains` | 2.3% |
| `Sphere::disk` + `Sphere::distance` | 3.8% |
| `settlement_growth_forecast_from_positions` | 2.1% |
| `district_adjacency_assuming_with_family…` | 1.9% |
| `Name::new` | 1.9% |
| `build_reverse_flow_field` | 1.8% |

Nothing named is over 2.5%. The settlement scan no longer dominates, and the
largest remaining block is not a function but the allocator.

### Rejected: hoisting the interned family name out of the neighbour filter

The `district_family` adjacency arm called `Name::new(district_family)` inside
its per-neighbour filter, in both branches — an obvious hoist.

**It is a 10× pessimization, and only a counter shows it.** The intern sat
behind `t.district.is_some_and(…)`, which short-circuits on the common case of
a neighbour with no district. Instrumented over one 150-turn game: the arm is
entered **11,053,403** times while the intern inside the filter ran **1,025,006**
times. Hoisting moves 1.03M interns to 11.05M. Wall-clock could not resolve it;
the counter is unambiguous.

(#1917 later restructured this arm so the family is resolved once and compared
as a family rather than re-derived per neighbour, which is the shape that
actually pays.)

### Rejected: a plot-scoped memo of neighbouring district families

Which families sit beside a plot does not depend on which district is being
priced, and the scan prices about 4.4 districts per plot, so a plot-scoped memo
should remove repeated six-neighbour scans. It does: instrumented at
**11,053,403 arm entries → 7,381,112 scans**, 3.67M scans removed per game.

Measured **−4.1% wall on six seeds** against the pre-#1917 baseline, with
identical play. Then #1917 landed, and re-measured on top of it the same change
is **−1.2% on four seeds and −0.1% on four more** — inside the noise floor.
#1917 removed the same work more directly by not valuing candidates the scan
discards, so the repeats were largely already gone. Closed unmerged: an extra
parameter, a scratch buffer and a branch in the hottest adjacency arm are not
worth 0.1%.

**The lesson is about overlap, not about the idea.** Two sessions optimizing one
subsystem in parallel will each measure a real win against a baseline that the
other is about to remove. Re-measure against current `main` immediately before
shipping a performance change, not against the tree you started from.

### Rejected: reserving the sphere disk and ring result size

`hex::disk` reserves its exact `1 + 3r(r + 1)` size, and the July pass records
that as one of four changes worth keeping. `Sphere::disk` and `Sphere::ring`
were never given the same treatment: both `collect` a filtered iterator, which
has no size hint, so a nineteen-tile radius-2 disk grows 1→2→4→8→16→32. The
globe is what `--shape` defaults to, so this is the path the shipped
configuration takes.

Reserved both. **−0.2% over six seeds — exactly the noise floor.** The
allocations are small and short-lived and this platform's allocator handles them
cheaply; the growth copies are a `memmove` of at most 152 bytes. Reverted rather
than shipped, because a correct-looking change that buys nothing is still a
change to read.

### What this says about the ~18% in the allocator

Three separate attempts to remove allocation and copying from named hot spots
bought nothing measurable, which agrees with the July finding that a wholesale
borrowed API also showed no win. The allocator cost is real but it is **spread
thin** — no single call site owns enough of it to repay a targeted fix. Anything
that moves this number will have to be structural (arena or reuse across a whole
turn), and that is a correctness and determinism risk rather than a local edit.

## 2026-08-18 the flat profile lasted one day, and a promoted feature owns 13%

⚠⚠ **THE SECTION ABOVE IS WHAT A PROFILE LOOKS LIKE BEFORE THE NEXT FEATURE
LANDS.** It concluded that the profile was flat, that nothing named was over
2.5%, and that the only remaining lever was structural. Twenty-four hours and
about forty merges later, a fresh `sample` of head — same method, same shape,
`ci` binary, one 6-player 74×46 nine-city-state Online game at `--jobs 1` —
reads:

| subsystem | % of working samples |
| --- | ---: |
| **`naval_recon`** | **13.3%** |
| `forcing_reply_*` | 6.1% |
| `Game::do_end_turn` | 5.1% |
| `refresh_all_visibility` | 4.2% |
| `Game::speculative_clone` | 1.6% |
| `advanced_settler_step` | 1.1% |

The settlement scan, which owned a fifth of the game on 2026-08-17 and has two
sections of this document to itself, is now **1.1%** — #1911 and #1917 did what
they claimed. And the largest cost in the simulator is a subsystem that did not
appear in any earlier profile in this file, because it was promoted the same
week (#1989, #1997: the open-water navy).

`BTreeSet<(i64, i64)>::insert` was the single hottest leaf in the whole
program: 710 of ~8,140 working samples, all of them under
`BasicAi::naval_recon_ship_can_chart`.

### The component was never the question

`naval_recon_waterway` flood-filled the entire connected navigable-water
component into a `BTreeSet<Pos>`. Both of its callers passed that set straight
to `naval_recon_waterway_can_chart` and kept one boolean. On a 74×46 map the
open sea is thousands of tiles, and the arm ran the fill once per naval unit
and twice per city, inside a check that production calls per city.

The irony is recorded three functions higher in the same file, in
`city_has_open_water`: *"Deliberately the six neighbours and not a flood fill:
the exact question is the size of the connected body, and `production_value`
cannot afford a flood fill per candidate per city per turn."* The naval-recon
arm was doing exactly that.

The predicate is `size >= 4` — monotone — and two existential quantifiers over
the same set. All three are settled by a **prefix** of the walk, so
`naval_recon_can_chart_from` evaluates them as it walks and stops when the
answer is fixed.

**The early exit is exact, not a heuristic.** Every tile it counts is a tile the
reference set contains, so a `true` from a prefix is a `true` from the whole;
and a walk that exhausts its queue has dequeued exactly the reference set, so a
`false` is the reference's `false`. `naval_recon_early_exit_agrees_with_the_full_walk`
asserts that against the retained full-walk implementation over four maps at
three exploration stages — including the fully-charted stage, where every walk
must run to exhaustion and every answer is `false`, which is the case the early
exit cannot short-circuit.

### What it bought

Counted first, because the clock is the thing this document keeps catching out.
One 150-turn six-player game at seed 7,310,002:

| | walks | tiles dequeued |
| --- | ---: | ---: |
| before | 23,943 | **8,681,806** |
| after | 23,943 | **1,870,273** |

**78.5% of the flood-fill work removed**, 6.8M fewer dequeues per game, with
the same answer every time.

Then the clock, `tools/speed_ab.py`, three independent seed blocks, byte-identical
game reports in every pair:

| seeds | games | result |
| --- | ---: | ---: |
| 7311000–7311007 | 8 | **−3.57%** |
| 4200000–4200007 | 8 | **−4.50%** |
| 5550000–5550009 | 10 | **−5.61%** |

Noise floor on the same host the same hour, baseline against itself: **+0.04%**.

### Rejected: bounding the *number* of walks as well as their length

`naval_recon_is_the_missing_arm` counts naval eyes across the whole empire and
then compares the total against an `arm_target` of **one or two**; and it runs
`city_has_naval_recon_launch` over the city list twice, where the second pass
only asks whether *any* city passed — which the first pass already knows. So:
hoist `major_naval_war` (it reads no waterway) to fix `arm_target` first,
`take(arm_target)` on the eye count, and fold the two city passes into one.

Exact, and it works: walks **23,943 → 18,062** (−24.6%), tiles **1,870,273 →
1,679,322** (−10.2%). Wall clock, same eight seeds: **−3.57% → −3.60%**.

It removes 191k dequeues out of the 8.68M the early exit was up against — about
0.3% of the run, under half the noise floor. Two declarative iterator chains
become an imperative loop with two more early returns, in a function that
already has several. Recorded and reverted, on the same rule the sphere-reserve
change was reverted under: a correct-looking change that buys nothing is still a
change to read.

**What that says about the rest of this subsystem.** After the early exit the
average walk is 78 tiles, and what remains is dominated by the walks that must
exhaust to answer `false`. The `BTreeSet<Pos>` those walks probe is now ~1.7M
operations a game — under a percent of the run at any plausible cost per
operation. This subsystem is finished at the local level; the next reader should
profile before assuming otherwise.

### The standing rule this round adds

**A promoted feature is a performance event, and the profile is stale the day
after it lands.** `naval_recon` went from absent to the largest cost in the
simulator in one week, in code that passed a strength gate — which measures
Elo, not tiles. Nothing in CI would ever have reported it. Re-profile after a
batch of merges, not only after a performance change.

## 2026-08-19 one promoted feature made every simulation six times slower

⚠⚠ **THE STANDING RULE ABOVE FIRED WITHIN A DAY, AND NOTHING IN CI SAW IT.**
`speed_ab.py`'s own shape — one 6-player 74×46 nine-city-state 150-turn Online
game at `--jobs 1`, `ci` profile, seed 7311001 — measured on this host:

| build | seconds per game |
| --- | ---: |
| `d3f624da` (2026-08-18 18:21Z, the commit before #2059) | **16.7** |
| `b70c689b` (#2059 "Evacuate threatened units to safe healing ground") | **102.7** |
| head `be44fa63` (2026-08-19 01:00Z) | 119.1 |
| head with `precise_evacuation` forced off | 24.8 |

So the flag #2059 turned on for `BasicAi::new()` — every city-state,
barbarian and current `advanced` seat — owns ~95 of head's 119 seconds, and
the forty other merges of the same evening own the remaining ~8. A `sample` of
head, main thread, working samples: `retreat_step → enemy_attack_envelopes →
Game::attack_reach` **33%**, `healing_step → safe_healing_step →
evacuation_tile → evacuation_incoming_damage` **52%** (summed over every
call site; the two overlap under `healing_step`).

### What it was doing

- `retreat_step` runs for **every military unit** of the seat on every turn,
  before any withdrawal threshold, and starts by recomputing
  `enemy_attack_envelopes` — one `attack_reach` flow field per visible enemy
  military unit — for that unit alone. `unit_visible_to` answers `true` for
  every non-stealth unit, so a barbarian seat priced the reach of every army
  on the map, once per barbarian, every turn.
- `safe_healing_step`, for every recovering unit, walked **all 3,404 tiles of
  the map** and priced each with `evacuation_tile`: a defender strength on
  that tile, the attack strength of every enemy whose envelope covers it, and
  a scan of every hostile city with `is_at_war` per city per tile.
  `suzerain_of` — a full envoy count per minor — was asked twice per tile
  outside any memo scope. That is why `is_at_war`, `suzerain_of`,
  `envoys_at` and `established_governor_at` were the top self-time leaves.

### The repairs, both exact

1. **Envelopes once per board.** `enemy_attack_envelopes` is memoized behind
   `(turn, viewer, board fingerprint)`, where the fingerprint is FNV-1a over
   every unit's identity, owner, place, health, movement and fighting state,
   every city's identity, owner and place, the map epoch and the war ledger —
   everything `attack_reach` reads, own units included because an own unit's
   zone of control ends an enemy's move. A hit therefore returns what a
   recompute would have, byte for byte. The cache is shared across controller
   clones (`Arc<Mutex<…>>`), which is the whole win: `plan_general_unit_turn`
   plans a batch of units on clones of one board, and the first per-clone
   version of this cache — the obvious `RefCell` — was computed once per unit
   and dropped with the clone, i.e. it did nothing (profiled, then replaced).
2. **`safe_healing_step` decides safety by membership.** A tile's incoming
   damage is zero exactly when it is a garrison district, or lies outside
   every envelope and out of strike range of every hostile walled city and
   encampment (each covering source contributes at least the clamp's floor of
   one) — so the scan tests set membership computed once per call instead of
   pricing 3,404 tiles, and reads its heal rates under a `query_memo` scope so
   `suzerain_of` is answered once per minor.

| seed | `main` (913b85d5) | with both repairs | reports |
| --- | ---: | ---: | --- |
| 7311000 | 136.2 s | 67.3 s | identical |
| 7311001 | 147.0 s | 86.9 s | identical |

And on the paired harness itself, `tools/speed_ab.py --seeds 7311000 --games 4`
against the same `main` binary: **461.75 s → 306.26 s user CPU, −33.7%, reports
agree on every seed** (the harness interleaves the arms and runs the pair
concurrently, which is why its per-game figure sits under the serial ones
above). Between 1.5× and 2×, byte-identical. Measured but **not shipped**: keying the envelope
cache on enemy state only (own units left out) makes the same games 34 s and
39 s — the serial paths (city-state and barbarian `military_step`,
`advance_unit_serial`) then hit as well — but every report differs, because
an own unit that steps out of an enemy's path widens that enemy's reach and
the stale envelope does not see it. That is a behaviour change to #2059's
policy and needs #2059's own gate, which the PR did not run; it is recorded
here as the next 2× if the owner wants it.

**Gated the same night, and the answer is no — as a shortcut.** The enemy-only
key is now an evaluator arm, `advanced_envelope_own_moves`
(`BasicAi::enable_envelope_cache_across_own_moves`, off in production), so
the trade can be priced instead of argued: `ai_eval
advanced_envelope_own_moves advanced --matrix --pairs 40 --stop-when-decisive`
returned **RETAIN advanced**. Compact-standard 50.6 % (INCONCLUSIVE, no
regression); deployment-online 50.0 %, 9 sweeps each way; deployment-contested
— the profile with `live_target_*` seats in the field, the one that looks most
like the ladder — **43.8 %, 11 of 80 games won against 21, twelve maps to two
by direction, exact sign p = 0.013**. A stale envelope is not free: in a
contested game the own unit that just moved changes the enemy's reach that
the next unit's retreat, healing and settling decisions read, and reading the
old reach loses ground. The 2× stays on the table only through the exact
algorithmic route above (envelopes for enemies within reach of own units,
recomputed when *those* enemies or *those* own units move), never through
staleness. The arm remains so that route can be measured against it.

### What is left, and whose it is

Even exact, the simulator is **four to five times slower than the day before
#2059**: one full envelope computation per seat-turn is inherent to a design
that prices the reach of *every* enemy on the map for *every* seat, and
`retreat_step` runs its evacuation pricing for every unit before any
threshold. The bounded fix is algorithmic — envelopes only for enemies within
their maximum reach of any own unit or candidate tile, or the retreat check
behind a cheap "is any envelope near this unit" test — and it changes which
tiles a unit reads as threatened only where the answer was already zero, so
it can be made exact too. It belongs to #2059's lane.

The standing rule stands, sharpened: **a promoted feature is a performance
event, and this one was a six-fold event that no strength gate could see.**
`speed_ab.py` costs four minutes; a strength gate on a feature that
multiplies game cost by six costs a day. Run the paired speed harness before
promoting anything that adds a per-unit or per-tile pass.

## 2026-08-19 — the envelope key hashed three fields no reach rule reads

`sample` on head, `civvis simulate --seed 7311001 --jobs 1 --players 6 --turns
150 --width 74 --height 46 --city-states 9 --speed online`, `ci` profile,
9,053 main-thread samples:

| symbol | samples | share of main thread |
| --- | ---: | ---: |
| `healing_step` | 7,034 | 77.7% |
| `retreat_step` | 6,917 | 76.4% |
| `enemy_attack_envelopes` | 6,778 | **74.9%** |
| `attack_reach` (the leaf) | 6,629 | 73.2% |
| `safe_healing_step` | 130 | 1.4% |

The envelope cache from #2059's repair is exact and does work — `safe_healing_step`,
which that repair rewrote, is down to noise. What remained was the *key*.
`attack_envelope_fingerprint` hashed every unit's `hp`, `moves_left`,
`attacks_left` and `fortified`, and no reach rule reads any of them:
`attack_reach` flows from `unit_max_moves`, never `moves_left`, and `flow_past`
relaxes the stacking layer so other units reach it only through
`in_enemy_zoc_for` — owner, kind, religion, promotions. So every attack, every
fortify and every spent movement point was a cache miss that recomputed one
flow field per visible enemy.

The key now hashes id, owner, place, **kind**, formation and `zoc_stopped`.
`kind` is new and closes a hole rather than opening one: an upgraded unit
changes the spec `exerts_zoc` reads, at the same tile, and the old key saw that
only because an upgrade also happens to spend movement.

Paired, `tools/speed_ab.py`, `ci` profile, 6p 74×46 150t online, `--jobs 1`:

| seeds | baseline | candidate | |
| --- | ---: | ---: | ---: |
| 7311000–03 | 173.09 s ← noise floor, one binary against itself | 172.95 s | −0.08% |
| 7311000–03 | 169.77 s | 160.60 s | **−5.40%** |
| 7311010–13 | 161.71 s | 154.89 s | **−4.21%** |

Reports agree on every paired seed — the harness refuses a speed claim
otherwise — and `advanced_v1_plays_the_same_game_it_always_did` passes
unchanged at 17,482 decisions and `0x8162_c919_b83c_40df`, so not one decision
moved across the five anchor profiles. `the_envelope_key_ignores_state_no_reach_rule_reads`
pins both halves of the claim.

### What is left, and it is most of it

**This takes 5% of a 75% hotspot.** The key still hashes every unit's *place*,
correctly — an own unit's zone of control really does end an enemy's move — so
a serial path that moves a unit between two asks still recomputes every enemy's
`attack_reach`. Movement is the common case, which is why the remaining cost is
what it is.

The bounded fix is per-enemy locality, and it has to be built more carefully
than the note above this section suggested. That note proposed computing
"envelopes only for enemies within maximum reach of any own unit"; that is
**not exact**, because `safe_healing_step` unions *every* envelope and scans
the whole map, so a distant enemy's envelope legitimately excludes a distant
healing tile. The exact route is to keep computing every enemy's envelope but
cache each one on a key covering only what can change it — that enemy's own
state plus the units and cities within its maximum reach — so a move forty
tiles away is a hit rather than a recompute. Bounding "maximum reach" needs the
minimum step cost the route rules allow, not one tile per movement point.

⚠ Promotions are still absent from the key and `exerts_zoc` reads
`promotion_effect(u, "zone_of_control")`. A promotion granting ZOC to a unit
standing still is invisible to it. Pre-existing, named here rather than
silently carried.

## 2026-08-19 (later) — an envelope is recomputed only when its own neighbourhood moved

#2148 tightened the board-wide envelope key to what reach reads and took 5%.
The remaining 70% was the key's *granularity*: it moves whenever any unit
moves, so a serial path that steps one own unit recomputed an `attack_reach`
flow field for every visible enemy on the map.

Each envelope now carries its own key, over the units and cities within
`envelope_reach_bound` of that enemy. The board key stays as the fast path; on
a board-key miss, each enemy is asked separately and only those whose
neighbourhood changed are recomputed.

| seeds | baseline | candidate | |
| --- | ---: | ---: | ---: |
| 7311000–03 | 166.23 s | 98.02 s | **−41.04%** |
| 7311010–13 | 156.47 s | 92.07 s | **−41.16%** |
| 7311020–23 | 148.39 s | 87.95 s | **−40.73%** |

Reports agree on every paired seed, and
`advanced_v1_plays_the_same_game_it_always_did` passes unchanged at 17,482
decisions and `0x8162_c919_b83c_40df`.

### The radius, and why it is what it is

`envelope_reach_bound` is `4 × max_moves + 1 + max(1, attack_range)`. The 4 is
`1 / 0.25`: terrain defaults to 1 MP and every feature that declares a cost
adds 1, so an off-route step never costs less than 1, and the only discounts
are the route ladder's — 0.75 Industrial, 0.5 Modern, 0.25 Railroad, the floor.
`envelope_reach_bound_matches_the_shipped_route_ladder` pins that floor against
the shipped data, and `the_reach_bound_covers_every_tile_attack_reach_returns`
runs the real `attack_reach` over every military kind and checks no tile it
returns lies outside the radius.

⚠ Air units are excluded and always recompute: `attack_reach` centres their
disk on `air_operation_origin`, not the unit's tile, so a key built around the
tile would watch the wrong neighbourhood. They are a disk, not a flow field.

### ⚠ What the attempt to test this the obvious way found

A fixture that searches for a tile where moving an own unit changes an enemy's
envelope **finds none, at any distance, for any shipped unit kind**. A
two-movement unit's flood is spent by the time zone of control could bite, and
cavalry ignore incoming zone of control outright. That is a large part of why
this cache wins as much as it does — and it means no fixture can tell a
one-tile radius from a ten-tile one, so the radius is defended by the bound
test above rather than by a placement search. A first draft of the warm-versus-cold
test passed against a planted radius of 1; it is recorded in the test's own
comment so the next reader does not repeat it.

### What is left

`enemy_attack_envelopes` should now be well under the 74.9% of main thread it
held before #2148. **It has not been re-profiled** — the standing rule in this
file is to re-profile after every landed win, and that is the next step here,
not a claim this one makes.

## 2026-08-19 (re-profile) — the key that saved the recomputes became the cost

#2151 landed and, per the standing rule at the top of this file, was
re-profiled. Same workload, `ci` profile, 6,423 main-thread samples:

| symbol | before #2148 | after #2151 |
| --- | ---: | ---: |
| `enemy_attack_envelopes` | 74.9% | 55.6% |
| `attack_reach` | 73.2% | 42.0% |
| `enemy_envelope_key` | — | **7.1%** |
| `safe_healing_step` | 1.4% | 2.6% |

The win landed. But hashing each enemy's neighbourhood costs a sweep of every
unit and city *per enemy, per ask*, and that sweep had become 7.1% of the main
thread on its own.

Two changes, measured separately against the same merge-base:

1. **Stop sorting a table that is already in order.** `Units` wraps a
   `BTreeMap` keyed by id and `Game::cities` is one, so `values()` already
   arrives in id order; the first cut collected each into a `Vec` and sorted it
   anyway. Hashing in place: **−2.53%**.
2. **Replace the hash with a board delta.** An enemy's envelope depends on the
   map, the wars, the cities and the units within its radius. If none of those
   changed since the previous ask, an envelope that was right then is right
   now — so the reuse test becomes "did any changed tile land inside my
   radius", over a change list that is usually one unit long because the caller
   has stepped one unit and asked again. This removes `enemy_envelope_key`
   entirely: **−11.03%, −12.01%, −10.39%** on three paired batches.

Reports agree on every paired seed and the anchor passes unchanged at 17,482
decisions and `0x8162_c919_b83c_40df`.

⚠ The induction only holds while the delta is refreshed on **every** ask, and
`None` — "assume everything changed" — is what a first ask, a map edit, a war
or any city change returns.

### Where the tests had to move, and why

`a_warm_envelope_cache_answers_what_a_cold_one_computes` catches a reuse gate
that always reuses, and **nothing else**. Planted defects that dropped the tile
a moved unit *left*, that skipped the wholesale fallback, and that ignored a
removed unit all survived it — because with shipped units an own unit's move
never changes an enemy's envelope at all, so a whole-board fixture cannot
reach those paths. `the_board_delta_reports_every_tile_a_change_touched` tests
`envelope_board_delta` directly and refuses all three.

That is the general lesson from this pair of changes: when the observable
behaviour is provably unchanged, the test has to move down to the invariant
that makes it unchanged, not stay at the behaviour.

## 2026-08-19 (third re-profile) — a tighter invalidation set, refused twice

Re-profiled after #2155, as the rule at the top requires. 5,614 main-thread
samples:

| symbol | after #2151 | after #2155 |
| --- | ---: | ---: |
| `enemy_attack_envelopes` | 55.6% | 51.7% |
| `attack_reach` | 42.0% | 47.9% |
| `envelope_board_delta` | — | under 1% |

The delta is cheap, so what remains is genuine recomputation. The obvious next
step is a tighter invalidation set, and the obvious tighter set is exact on
paper: other units enter `attack_reach` only through `in_enemy_zoc_for`, and
zone of control only bites on a tile the unit can step onto, so an envelope
should be sensitive to its own **movement flood dilated by one** — forty-odd
tiles for a two-movement unit rather than the three hundred in a
`4 × max_moves` disk.

Implemented, it measured **−26.0% and −21.0%**. It is not shipped, because
`tools/speed_ab.py` refused it: **ARMS DISAGREE on two of four seeds, in both
batches.** The flood set is not a complete account of what an envelope reads.

⚠ **The anchor passed throughout.** `advanced_v1_plays_the_same_game_it_always_did`
reported 17,482 decisions and the same fingerprint at every stage of this
work, including both refused versions. Its five profiles do not reach the
divergent path; a 6-player 150-turn game does. The paired report hash is the
stronger check of the two and neither substitutes for the other.

Two leaks were found and fixed on the way, and both are holes in the **shipped**
delta rather than in the experiment:

- `can_enter_past` refuses a step onto a tile a hostile fighter is patrolling,
  and finds that fighter by scanning **every unit in the world** — so the
  blocker can sit arbitrarily far from the tile it blocks. The delta tracked
  place, kind and owner, so starting or moving a patrol produced an *empty*
  delta and every envelope was reused across it.
- `is_at_war` consults `at_war` and, for a city-state, `suzerain_of`, which is
  derived from every major's envoys. The stamp carried `wars.len()`, which an
  envoy changing hands does not move.

Neither fixed the disagreement, so a third leak remains unidentified. What the
sequence establishes is the shape of the problem: **the delta's field set has
been incomplete all along, and the generous radius was masking it** — almost
any nearby unit moving invalidated anyway. That is now bounded rather than
guessed: the delta tracks exactly the unit fields `attack_envelope_fingerprint`
hashes, plus the patrol, and
`the_delta_tracks_every_field_the_board_key_hashes` mutates each field and
fails if the delta stops noticing one.

### If you pick this up

Do not re-derive the flood argument; it is correct as far as it goes and still
insufficient. Find the third leak first, and the way to find it is a diverging
seed: run seed 7311000 under both arms and diff the reports, rather than
reasoning about what `attack_reach` reads. Two rounds of inspection found two
real leaks and still missed one.

## 2026-08-19 (fourth) — the leak, found by audit rather than by inspection

The section above records a tighter invalidation set that measured −26%/−21%
and was refused twice by `tools/speed_ab.py`, with the leak unfound after two
rounds of reading the code. It said to find it by evidence. That worked, in one
run.

⚠ **Correction to the record:** commit `d474fa16`'s subject line reads "An
envelope is invalidated by its own flood, not by a disk around it". That
describes the approach that PR *refused to ship*; its title was set when the
worktree opened and never revised when the experiment failed. The body and the
section above are accurate. The flood approach ships **here**, in #2163.

### The instrument

`CIVVIS_ENVELOPE_AUDIT=1` makes every cache reuse also compute the envelope
fresh and describe the first six disagreements: the enemy, its state, the tiles
gained and lost, and every unit within three hexes of them. Reading it took
seconds. Every report had the same shape — **tiles gained, none lost, around a
unit whose cached envelope was empty.**

### The leak

`flow_past` returns nothing at all when `formation_movement_locked_by_zoc`
holds. A sensitivity set built from the flood was therefore **empty**, and an
empty set is touched by no board change ever — so that envelope froze at empty
for the rest of the game, long after the lock lifted. The unit kept reading as
harmless while it stood there able to attack.

Two fixes, and the second came out of reading what the lock depends on:

1. The sensitive set is always seeded with the unit's own tile and its
   neighbours, and its linked peer's, flood or no flood. The lock is read off
   that ground.
2. `started_turn_in_zoc`, `acted` and `moved` are now tracked by the delta.
   All three move without the unit moving — a unit that acts where it stands
   loses its whole flood — and none is hashed by the board key, so nothing else
   would have noticed.

| seeds | baseline | candidate | |
| --- | ---: | ---: | ---: |
| 7311000–03 | 93.03 s | 69.05 s | **−25.77%** |
| 7311010–13 | 80.53 s | 62.80 s | **−22.02%** |
| 7311020–23 | 79.15 s | 63.04 s | **−20.35%** |

Reports agree on every paired seed — the same harness that refused this twice —
and the anchor is unchanged at 17,482 decisions.

Cumulative over #2148, #2151, #2155 and this: the same four-game workload has
gone from **173 s to about 65 s**.

### What this cost, and what it is worth

Three iterations of inspection found two real leaks and missed the one that
mattered; one audit run found it. The lesson is not that inspection is useless —
the two leaks it found were genuine holes in shipped code — but that **a cache
whose invariant spans a large surface should ship with a way to check itself.**
`CIVVIS_ENVELOPE_AUDIT` stays for that reason, read once through a `OnceLock`
so it costs nothing when unset.

## 2026-08-21 (fifth) — the sight frame: who asks, and what the asking costs

Re-profiled at HEAD `0f1b04e0`, as the rule at the top requires — the fourth
profile predates ten landed PRs. The reading was taken by sampling a **live p7
`gene_screen`** for 40 s rather than a purpose-built run: that is the workload
that actually burns the core-hours, and sampling a process already running
costs the host nothing.

The top named CIVVIS symbol is no longer anything in the envelope family:

| symbol | self-samples |
| --- | ---: |
| `vision_input_stamp_with_suzerains` | **8,784** |
| `tile_has_visibility_line` | 3,425 |
| `hex::disk` | 1,662 |
| `can_enter_past` | 1,609 |
| `BasicAi::enemy_attack_envelopes` | 504 |

`enemy_attack_envelopes` — 74.9% of the main thread two profiles ago — is now
504 samples. That work is finished. Sight replaced it.

### What one headless game spends on sight

A one-off instrumented build counted the asks and what each one walks. The
measurement code was removed before submission so it adds no branch to this
hot path. Seed 7311001, 6p 60x38 pangaea online, all six victories, decided
turn 232:

| | per game |
| --- | ---: |
| `vision_frame` asks | 128,826 |
| …answered from cache | 76,641 (**59.5%**) |
| world units scanned by the stamp | **25,221,623** |
| units the scan kept (owner match) | 2,881,751 — **89% discarded** |
| city owned-tile positions hashed | **8,592,020** |

⚠ **The stamp is computed on every one of the 128,826 asks, hit or miss.** It is
a content hash by design, and that design is right: hashing only the fields
`base_player_visibility` reads is what stops a hit-point change from evicting a
map-sized bitset. The defect is not that it hashes; it is that hashing costs a
walk of the whole world. `self.units.values().filter(|u| u.owner == viewer)`
visits every unit on the board to keep roughly one in nine.

### Who asks 128,826 times

Attributed from the sample call tree, by samples in stack:

| caller | share |
| --- | ---: |
| `combat_target_visible` | **22,575 (92%)** |
| `player_can_see` | 1,337 |
| `refresh_player_visibility_via` | 373 |
| `player_vision_now` | 190 |

⚠ **This is a trap this document already named and only half-fixed.** The
2026-08-18 entry records that `combat_target_visible(pid, pos)` recomputes both
frames per call, and that the fix is `combat_target_visible_at(pid, pos,
&visible, &viewers)` with the frames hoisted. The tactical picker was converted.
**The engine's own five call sites never were** — `game.rs` 35375, 37362, 37492,
39170, 39264, inside `do_ranged`, `do_attack` and `do_city_strike`. Every shot
the engine applies still asks the unhoisted wrapper.

### Why that is so expensive: the branch started cold

`impl Clone for VisionFrameCache` returned `Self::default()`. Every `Game` clone
therefore began with **no sight frames at all**. The tactical picker scores a
candidate by cloning the world and applying the order, and applying a shot calls
`combat_target_visible` — so each candidate paid a full ray-cast derivation on a
world discarded microseconds later.

The comment defending it said a branch "is allowed to move its sources before
its first read, and copying a parent's bitsets would retain work that belongs to
the parent position." The stamp already refutes that: a frame is reused only
when `vision_input_stamp_with_suzerains` still matches, and that stamp folds
every input the derivation reads. A branch that moves a sight source restamps
and recomputes; a branch that does not would have derived the bitset it
inherited. The four fields `speculative_clone` changes — `track_fog_memory`,
`track_war_ledger`, `visibility_suppressed`, `visibility_batch` — are read by
neither the stamp nor the derivation.

A clone now inherits the frames (an `Arc` bump per seat).

| workload | baseline | candidate | |
| --- | ---: | ---: | ---: |
| 6p 74x46 150t online, 6 seeds | 165.32 s | 163.55 s | **−1.07%** |
| 6p 60x38 250t online, 4 seeds | 183.57 s | 180.17 s | **−1.85%** |

Reports agree on every paired seed. Cache hit rate 59.5% → 63.9%.

⚠ **Read that number as small on purpose.** It converts misses into hits, and a
hit still pays the stamp. The 25.2 M-visit scan is untouched, which is why a
change that removed a full ray-cast from most speculative clones is worth under
two percent. Wall-clock on the shared host said −21% for the same change; the
paired harness said −1.85%. That gap is the whole reason the harness exists.

### Next, and it is most of the win

Two independent targets remain, in order of expected value:

1. **The 25.2 M-visit unit scan.** `unit_vision_input_stamps()` already walks
   the units once and stamps *every* player, and `base_vision_input_stamp`
   already accepts the result as `unit_stamps`. `vision_frame` passes `None`.
   Memoize the vector on the game behind a units-mutation epoch: `Units::get_mut`
   and `values_mut` already insert into a branch write-set, so the choke point
   for the bump exists. ⚠ Over-invalidation is **safe here** in a way it was not
   for the envelopes — a stale epoch only recomputes the *stamp*, while frame
   validity still rests on the content hash. Worst case is one pass where there
   is one pass today; it cannot regress correctness.
2. **The 8.6 M owned-tile hashes.** Every ask hashes every owned tile of every
   city of every viewer. Borders move rarely; a per-city tiles counter bumped on
   mutation would replace the inner loop with one number.

And separately, convert the five engine call sites to `combat_target_visible_at`
with the frames hoisted once per order, which is what the 2026-08-18 entry
already told the next reader to do.


## 2026-08-21 (re-profile) — the settlement scan is 1.1%, and half the run is threat

The rule at the top of this file says re-profile after every landed win. Four
landed (#2148, #2151, #2155, #2163) and the last section said the re-profile
"is the next step here, not a claim this one makes". This is that step, taken
after 133 further merges, and it moves the target.

`/usr/bin/sample` at 1 ms, `ci` profile, head `cefe73b8`, this file's own
reference workload — `civvis simulate --seed 7311001 --jobs 1 --players 6
--turns 150 --width 74 --height 46 --city-states 9 --speed online` — 14,141
main-thread samples. Inclusive shares, summed over every call site, with a
symbol never counted inside itself.

| subsystem | % of main thread |
| --- | ---: |
| `AdvancedAi::take_turn` — all deliberation | 100% |
| `BasicAi::military_step` | **50.6%** |
| ├ `healing_step` | 41.0% |
| ├ `retreat_step` | 35.9% |
| ├ `enemy_attack_envelopes` | 29.0% |
| ├ `attack_reach` | 23.4% |
| ├ `flow_past` | 21.0% |
| └ `can_enter_past` | 15.3% |
| `advanced_units` → `plan_general_unit_turn` | 38.3% → 36.4% |
| `advance_unit_serial` | 16.9% |
| `forcing_reply_*` | 11.0% |
| `explorer_turn` / `explore_step` | 6.1% / 5.7% |
| `city_yields` | 4.9% |
| `legal_purchase_actions` | 4.3% |
| `research_with_government` | 3.3% |
| **`Game::do_end_turn` — the engine's own turn** | **3.2%** |
| `policy_card_score` | 2.9% |
| `refresh_all_visibility` | 2.5% |
| `production_value` | 1.7% |
| **`advanced_settler_step`** | **1.1%** |
| └ `settlement_atlas_values` | 0.5% |

### The table this supersedes

"Largest remaining opportunities, superseding the July table" (2026-08-17)
ranks *narrow the settlement candidate set* first, on the strength of the
settler search being **20% of the run**, and *memoize district adjacency per
plot* second at ~7%. Those two rows are now **1.1%** and **0.6%**. The work
that moved them is in this file — the four skipped questions (2026-08-17) and
`settle_site_exists` (#1911) — plus the fact that everything around them got
more expensive. Neither is worth doing for speed any more, and the
cost-versus-value paragraph under that table, which asked whether the
settlement search is worth its breadth, is now a question about **1%**.

⚠ That paragraph is still worth reading for its argument, which was never
about the percentage: *the single most expensive subsystem in the simulator is
the one whose decision treatments have most consistently failed to demonstrate
strength.* It was written about expansion. It is now true of the threat
machinery, which is why the next section exists.

### The regression is paid off, and the shape changed underneath it

The same command that measured **16.7 s** on `d3f624da` (the commit before
#2059) and **119.1 s** at the 2026-08-19 head now measures **21.4 s**
(`real 21.40 / user 20.82`, host load 3.4 before and 2.8 after). Four exact
caches took a 6x event down to about 1.3x. ⚠ The 16.7 s reading carries no
recorded host load, so the residual 1.3x is a comparison across days and is
worth re-taking paired before anyone spends a week on it.

But the profile is not the shape it was before #2059 either. `military_step`
now holds **half the main thread**, and the engine's own rules — everything
`do_end_turn` does to advance a turn — hold **3.2%**. The rules are not the
cost and have not been since July; what changed is which part of the
controller is.

## 2026-08-21 — the most expensive default in the simulator had never been priced

`precise_evacuation` (#2059) is `true` in `BasicAi::new()` and
`BasicAi::with_weights()` — every major, every city-state, every barbarian.
Only `AdvancedAi::legacy()` withholds it, behind the frozen `advanced_v1`
anchor. `retreat_step` returns `None` immediately when it is false, so one
flag gates the whole block that owns half the profile above.

`tools/speed_ab.py`, four paired games per row:

| shape | on (head) | off | |
| --- | ---: | ---: | ---: |
| 6p 74x46 150t online | 78.22 s | 46.19 s | -41.0% |
| 6p 60x38 6CS 250t online (the `gene_screen` native shape) | 156.13 s | 80.03 s | -48.7% |

⚠⚠ **THOSE TWO NUMBERS ARE WHOLE-GAME WALL CLOCK AND THEY ARE NOT THE
FEATURE'S COST. Corrected below, in the section this one is superseded by** —
they are retained because the retraction is the useful part. The harness
prints ARMS DISAGREE on every seed, correctly: this is a behaviour flag. What
was missed is the consequence of that — a different game is a different
*length*, and this feature changes length. The same change measured **-14.2%**
on `20bce807` a day later at the identical shape and seeds. A number that
moves by a factor of three across one day of merges was never measuring what
the sentence around it claimed.

The profile is unaffected and stands: `healing_step` 41.0% and `retreat_step`
35.9% of main thread are shares of running time, which no change in game
length can move.

**What it was worth: nobody knew.** As shipped it had no `LIVE_TREATMENTS` row,
no `elo.rs` arm, no row in `docs/gene_ledger.json`, and no mention in
`docs/EVAL.md` or `docs/AI_GAPS.md` — `grep -n 'evacuation|retreat_step|safe_healing'`
over `src/elo.rs`, `src/bin/ai_eval.rs`, `src/bin/gene_screen.rs`,
`src/bin/civvis_orders.rs` and `src/ai/advanced/treatment_flags.rs` returned
nothing. #2059's Validation section lists `cargo test` and a twelve-game crash
soak. So the single largest consumer of every evaluation batch in the fleet was
also the one behaviour neither gate could address: not unpriced by oversight,
**unpriceable**, because a flag that is not an arm is invisible to both
instruments.

### What was done about it

- A `PRODUCTION_TREATMENTS` row and an `enable_/disable_` pair make it a
  screenable gene, so `gene_screen` and `ai_eval --without` can both reach it.
- ⚠ Adding that row also makes `gene_ledger::ledger_default_on` answer
  `Some(false)` for it — "unmeasured means off at deployment" — so the row and
  its measurement have to land together or the wiring change silently
  withholds a shipped behaviour. That is why it is one change and not two.
- `.github/workflows/speed.yml` runs `tools/speed_ab.py --budget` on every
  pull request. The standing rule above has now fired twice with nothing in CI
  watching; four minutes of paired timing per PR is what it costs to stop
  writing it down again.

### The standing rule, third statement

**A promoted feature is a performance event.** It was written after #2059 and
the sentence was already there before that. What was missing every time is not
the sentence: it is that no gate ran it. Prose in this file has now failed to
prevent the same class of event twice, so the next reader should treat a
change to this section as a change to `speed.yml` first and a paragraph
second.


## 2026-08-22 — the evacuation cost, per completed turn, and whose seats it is on

Two independent measurements of the same feature disagreed, and the
disagreement is what located the cost. `docs/EVAL.md`'s own rule — compute the
headline fact twice and read both — earned itself again here.

`gene_screen --genes precise-evacuation`, 9,000 seat pairs (3,000 games, seeds
61000000.., the native regime's own shape) reports the compute column as
**+2.90 ± 0.42% per completed turn, per enabled major seat**. That cannot sit
beside the section above's "-48.7% when withheld". Measured directly instead,
four seeds interleaved on one revision, dividing by turns so game length cannot
confound it:

| arm | CPU s | turns | s/turn | vs on |
| --- | ---: | ---: | ---: | ---: |
| on (`main`, `20bce807`) | 160.07 | 745 | 0.2149 | — |
| off for minors and barbarians only | 110.98 | 729 | 0.1522 | **-29.1%** |
| off everywhere | 136.28 | 951 | 0.1433 | **-33.3%** |

### 87% of it is on seats no evaluation is measuring

Minors and barbarians are 29.1 of the 33.3 points. The six major seats — the
only ones any evaluation reads — are the remaining four. `BasicAi::new()` is
city-states, barbarians and the `basic` entrant, and every one of them runs the
same per-unit envelope pricing as a major.

⚠ A gene screen structurally cannot see this. It varies major genomes; every
city-state and barbarian carries the flag ON in both arms of every pair. The
screen's +2.90% is per *major seat* and is correct; it is simply not the whole
bill, and nothing in the instrument says so.

### Why the whole-game numbers moved

The turn column is the other half. Withholding the feature makes games run
**longer** — 745 turns to 951 over the same four seeds, fewer early religious
victories — so whole-game wall clock measures the length change and the cost
change together, with opposite signs. That is how the identical change read
-48.7% on `cefe73b8` and -14.2% on `20bce807`.

**Per completed turn is the metric.** `tools/speed_ab.py` reports whole-game
user CPU and is right to: for an *optimization*, where the arms play the same
game by construction, length is held constant and wall clock is exactly the
answer. The moment the reports disagree — which is every promoted feature —
whole-game time stops being a cost and starts being a mixture. `gene_screen`
already separates the two columns for this reason; the paired harness does not,
and a reader who quotes its number for a behaviour change is quoting a mixture.

## 2026-08-23 — the city half of the sight stamp, and the 11.6 M allocations nobody was counting

The 2026-08-21 (fifth) entry left two vision targets. The first — "the 25.2 M-visit
unit scan" — shipped as #2295. This is the second:

> 2. **The 8.6 M owned-tile hashes.** Every ask hashes every owned tile of every
>    city of every viewer. Borders move rarely; a per-city tiles counter bumped
>    on mutation would replace the inner loop with one number.

It is the right target and the wrong count, because **three** loops walked the
roster on every ask, not one:

- `base_vision_input_stamp` hashed every owned tile of every city the viewer
  holds — the 8.6 M, measured here at 7.5 M;
- `vision_geometry_stamp` hashed every city and every district in the **world**,
  viewer or not;
- `world_stamp` hashed the same world roster a third time, on the hotter path of
  the two: `height_field()` asks for it, and `player_can_see` and
  `player_vision_frame` build a height field per question.

⚠ **And the expensive part of those two was not the hashing.**
`impl IntoIterator for &Districts` is `self.iter().collect::<Vec<_>>().into_iter()`,
so `for (district, position) in &city.districts` **allocates a `Vec` per city per
ask**. Measured below: **11,616,354 allocations in one game**, from a loop whose
own arithmetic is a rounding error. The 2026-08-17 profile's largest single block
was not a function but the allocator at ~18%; this is some of it.

All three now read one number off the roster.

### The measurement that does not need a quiet host

Taken with a deterministic counter, because the host was at load 63–96 with a
dozen sibling agents building, and this file's own history is full of clocks that
read a change backwards under exactly that condition. One game, seed 7311001,
6p 74×46, 9 city-states, 250 turns, online — the shape the newest sections use.

| | per game |
| --- | ---: |
| `vision_stamps()` asks | 452,140 |
| …answered from the fold | 441,886 (**97.7%**) |
| rebuilds | 10,254 |
| owned-tile hashes | 7,532,856 → **5,884,334** (−21.9%) |
| district hashes | 26,083,412 → **790,477** (−97.0%) |
| city visits, each of which allocated a `Vec` | 11,616,354 → **0** |

Total hash work falls from **45.2 M to about 6.7 M** plus one city-header pass
per rebuild. The `Vec` allocations go to zero: the fold iterates with
`Districts::iter()`, which does not collect.

### Read the 21.9% row before copying this shape

The owned-tile row is the weakest of the three and it is worth understanding why:
a **rebuild folds every owner's tiles**, where the old loop folded only the
viewer's. At six majors plus nine city-states that is roughly a sixfold larger
unit of work, and a 97.7% hit rate buys back only 21.9% of it.

The obvious next move is a per-city fold with a dirty set, so that `get_mut(id)`
refolds one city instead of all of them. **Do not spend a day on it.** The
residual is 5.88 M hash operations at a few nanoseconds each — about 15 ms on a
game that costs 54 CPU-seconds, or **0.03%**. The allocations are the whole
number: 11.6 M at roughly 45 ns is about 0.5 s, or **1.0%**, and that is what the
paired harness measured.

### The paired harness, and what it proves

`tools/speed_ab.py --seeds 7311001 --games 8 --players 6 --width 74 --height 46
--city-states 9 --turns 250 --speed online`:

| | user CPU |
| --- | ---: |
| baseline (`5205a424`) | 433.82 s |
| candidate | 429.07 s |
| | **−1.09%** |

⚠ **Provisional on the timing.** Host load averages were 63–96 on 18 cores
throughout, with the harness itself reporting three other CIVVIS processes; a
number taken at that load is not a result, and the agreement with the 1.0%
allocation estimate above should be read as corroboration, not as confirmation.

**What is not provisional is that the reports agree on every paired seed.** That
is the correctness proof this change needs and it does not care about load: all
three stamps changed *value* — they fold the same inputs in a different order —
and a stamp that reached play rather than staying a cache key would surface here
as a divergent report. `docs/FLOAT_DETERMINISM.md`'s same-seed-same-world rule is
the contract, and eight identical paired digests are the evidence.

### Where the invalidation lives, and why it is not an epoch counter

`Units` carries a `u64` epoch bumped inside `get_mut`, and
`with_unit_vision_input_stamps` keys the unit fan-out on it. Copying that shape
for cities has a hole the unit version does not: an epoch and the memo it guards
are two values in two places, and `game.cities = other.cities` moves one without
the other. Nothing in the tree does that today. Nothing had to.

So the memo is a field of the roster instead:

```rust
pub struct Cities {
    map: BTreeMap<u32, City>,
    vision: RefCell<Option<Arc<CityVisionStamps>>>,
}
```

`Deref` — and **deliberately no `DerefMut`** — exposes the whole read API, so
every read, every `values()`, every `cities[&id]` compiled unchanged. Without
`DerefMut` nothing in the crate can obtain `&mut BTreeMap<u32, City>`, so the
only routes to a `&mut City` are six inherent methods, and each drops the memo
before it returns. Three properties follow, and they are the whole argument:

1. **The compiler enumerates the mutation surface, on every build.** A mutating
   map method not reimplemented here does not compile. `iter_mut`, `entry`,
   `retain`, `append`, `drain`, `split_off`, `pop_first` and `pop_last` are
   absent on purpose — nothing calls them, and an untested accessor is a worse
   guard than a build error. This is `AGENTS.md`'s "discover, never list"
   enforced by `rustc` rather than by a grep that was complete the day it was
   written.
2. **The memo cannot come apart from the roster.** Assignment, `mem::take` and
   `mem::swap` move the fold with the cities. `Cities` is declared inside a
   private `mod city_roster` rather than as a bare type, because a private field
   is readable by every *descendant* module and `game` has three dozen of them.
3. **Borrowck forbids reading the memo while a write is outstanding.**
   `vision_stamps()` needs `&Cities`; every mutable handle borrows `&mut Cities`.
   Invalidation is eager — it happens when the handle is *issued*, before the
   caller has written anything — so no ask can fall between the two. The new
   test needed a `let` hoisted out of `push(along(&branch, …))` for exactly this
   reason, which is the guarantee showing up as a compile error.

### What the enumeration found

The claim above is worth what the search behind it is worth. Every `.rs` file in
the repository, single-line **and** line-broken forms — an `rg -U` multiline pass
found 369 chained-across-lines sites a single-line grep misses. **~972
mutable-access sites to `Game::cities`**, 852 of them outside `src/game.rs`: 21
production (14 `mirror.rs`, 3 `ai/advanced.rs`, 2 `bin/civvis_orders.rs`, 2 the
feature-gated `oracle.rs`) and 831 in tests. **None needed an edit.** Confirmed
absent, each of which would have been a hole: any `&mut BTreeMap<u32, City>` in a
signature, any whole-roster assignment in production, any `Game { … }` literal
outside `game.rs`, any `for … in &mut …cities`, any path that moves a `City` out
and puts it back, and any `unsafe` or `UnsafeCell` route into the roster.

`owned_tiles` is written from twelve production sites — `found_city_for`,
`do_buy_plot`, `expand_borders` (twice), `fogged_clone`, six in `mirror.rs` where
the authoritative host reassigns a worked tile, and `oracle.rs`. Ownership moves
in `mirror_set_city_owner`, `fogged_clone`, `transfer_city` (capture, cession, and
the loyalty flip that routes through it) and `do_liberate_city`. Cities appear and
disappear in `found_city_for`, `do_raze_city`, `mirror_remove_city` and
`clear_mirror_cities`. Save and load go through `GameSer`, whose `Vec<City>`
becomes a `Cities` by `FromIterator` with an empty memo. **None of them is named
in the code.** They are covered because they all go through `get_mut`,
`values_mut`, `insert`, `remove` or `clear`, and there is no seventh way.

### What was left alone

`memory_world_stamp` walks the roster too, and folds `pop`, `hp`, `wall_hp`,
`buildings.len()` and every religious pressure. Those change on most turns, so a
memo behind them would miss more often than it hit, and it would need a second
invalidation rule for the fields the sight fold does not read. It keeps its loop.

## 2026-08-23 (follow-up) — the city sight-fold's two clocks disagreed in sign

The section above shipped as #2325 with a paired reading of **−1.09%** and a
warning that host load was 63–96. CI's own `paired-cost` job then read
**+1.01% overhead** on the same change. Opposite signs, and neither run is
allowed to be dismissed just because the other is nicer.

| harness | shape | reading |
| --- | --- | ---: |
| local, load 63–96 on 18 cores | 6p 74×46, 9CS, 250t, 8 seeds | −1.09% |
| `speed.yml`, shared 4-core runner | 6p 60×38, 6CS, 100t, 3 seeds | +1.01% |

Both said **"same game on every seed"**, so the correctness proof is doubled and
only the cost is in question.

### The plausible mechanism, and why it is wrong

The obvious explanation is shape. A 100-turn game is mostly the early game,
where cities are founded and borders grow every few turns, so the memo should
hit far less often than over 250 turns — and a rebuild folds *every* owner's
owned tiles where the old loop folded only the viewer's. A low hit rate at a
small shape would turn the win into a loss, and that would be a real finding.

It is not what happens. The same deterministic counter, run at both shapes:

| | 60×38 / 6CS / 100t | 74×46 / 9CS / 250t |
| --- | ---: | ---: |
| `vision_stamps()` asks | 117,299 | 452,140 |
| rebuilds | 3,035 | 10,254 |
| **hit rate** | **97.41%** | **97.73%** |
| hash operations | 5,113,713 → 973,235 (−81.0%) | 45,232,622 → 7,042,723 (−84.4%) |
| `Vec` allocations | 2,080,373 → **0** | 11,616,354 → **0** |

**The hit rate is shape-insensitive to within a third of a percentage point.**
The small shape removes proportionally almost as much work as the large one, and
2.08 M allocations at roughly 45 ns is about 0.09 s against that job's ~19
CPU-seconds per game — a predicted saving of about **0.5%**, not a 1% cost.

So the CI reading is host noise, which is exactly what `speed.yml`'s own comment
says to expect of it: *"A shared 4-core runner cannot resolve five percent and
this does not try to… It is a smoke alarm."* Three seeds at 100 turns on a
shared runner is a budget check, and quoting its percentage as a cost is reading
an instrument past its resolution.

### The rule this is an instance of

`docs/EVAL.md` says to compute the headline fact twice and read both. Both
clocks here were inside their own noise and they still disagreed in sign,
because ±1% is *below the resolution of every clock available on this fleet
under load*. The counter is not a second opinion about the same quantity — it
measures a different one (work removed, exactly, with no host in the answer),
and it is the only one of the three instruments that could settle the question.

⚠ For the next reader: at ±1% on a busy fleet, **stop planning to resolve it
with a clock.** Neither a quiet window on this Mac nor a rerun of `paired-cost`
would have separated −1.09% from +1.01% with any confidence. Instrument the
work instead, and quote the clock only for its report-digest verdict.

## 2026-08-23 — the gate measured the wrong game, on the wrong clock, and could not block anything

`speed.yml` shipped on 2026-08-22 (#2289) and closed the hole #2059 fell
through: nothing in CI could see a promoted feature multiply the fleet's
compute. It closed it with four measured gaps, all of them named in this file
already, and this section closes those.

| | #2289 | now |
| --- | --- | --- |
| shape | 6p **60x38, 6 city-states**, 100t, the CLI's default **`tennis_ball`** | 6p **74x46, 9 city-states**, 120t, **Continents** — `gene_screen`'s `SCREEN_*` map row |
| metric | whole-game user CPU | **user CPU per completed turn**, whole game reported beside it |
| statistic | pooled ratio of two totals | **median of five paired blocks**, with the spread and the run's own resolution printed |
| budget | +50% | **+8%**, and a second disjoint block before anything fails |
| absolute | none | `docs/speed_ledger.json`, recorded deliberately, per machine, with its load average |
| binding | advisory | **required** (`REQUIRED_CHECKS`), with `paired-cost: allow <reason>` as the escape hatch |

### 1. Nine city-states, because the minor seats are the bill

The section above this one measured **87% of `precise_evacuation`'s cost on
city-states and barbarians** — 29.1 of 33.3 points. Minor-seat cost scales with
the minor-seat count, and #2289's gate ran six of them against the screen's
nine on a map two thirds the area. It systematically under-weighted exactly the
cost that dominates every evaluation batch in the fleet. The map row is now the
screen's, leg for leg: 6 majors, 74x46, 9 city-states, Continents, Online.

⚠⚠ **The map script was the worst leg of the four, and it was invisible.**
`speed_ab.py` never passed `--map` at all, so every reading it has ever
produced was taken on `civvis simulate`'s default `tennis_ball` while the
screen plays Continents. Found by the envelope-representation work (#2324),
which measured **the same hotspot at 1.42% on tennis_ball and 13.19% on
continents**. The other three legs change how much of the code runs; the map
changes *which code is hot*, so the harness could have waved through a
regression in a dense-table path and refused to credit the fix for it, with
the number looking clean either way. `--map` is now a first-class leg of the
shape and defaults to the screen's, and
`test_speed_ab.TheWorkflowMeasuresTheScreensShape` reads `SCREEN_PLAYERS`,
`SCREEN_WIDTH`, `SCREEN_HEIGHT`, `SCREEN_CITY_STATES` and `SCREEN_MAP` out of
`src/bin/gene_screen.rs` and pins the workflow's arguments, the harness's own
defaults and the ledger's shape block to them. That test is the durable part;
`--map` is only today's instance of the divergence it prevents.

⚠ **The turn clock is the one leg still traded**, and the trade is
one-directional. Measured on `mbp-m5-max-128` (ci profile, quiet, four seeds):

| clock | s/turn | what it is |
| ---: | ---: | --- |
| 120 | 0.0878 | the gate |
| 150 | 0.1150 | |
| 250 (full games) | 0.1833 | the screen |

Cost per turn rises steeply with the turn number, so the gate reads about half
the screen's per-turn density and under-weights the late game, where a
per-unit pass hurts most. That is a runner budget, not a claim: the whole
paired step has to sit under `cargo-test`'s ~10.5 minutes or it becomes the
merge path for the entire fleet. Five games at 120 turns costs ~270 s on a
hosted runner; four at 150 costs ~345 s and would.

⚠ Changing `--turns` changes the **game**, not just how much of it is played:
seed 900002 wins a religious victory on turn 134 at a 150-turn clock and runs
to 250 at a 250-turn one. A short-clock run is a different game, not a prefix
of a long one.

⚠⚠ **So say it plainly, because "the gate measures the screen's shape" will
otherwise be read as stronger than it is — which is the exact failure this
whole section is about. THE GATE IS BLIND TO A REGRESSION THAT ONLY APPEARS
AFTER TURN 120.** Six of the seven legs match; the clock does not, and it is
the one leg whose difference is not proportional — turn 200 has bigger
empires, more units per seat, more cities, aircraft and a congress, so its
profile is not turn 100's scaled up. When a change plausibly touches late-game
code, `tools/speed_ab.py --turns 250 --games 4` by hand is the reading to
trust, and a green gate is not a substitute for it.

### 2. Per completed turn, which is what the section above asked for

The 2026-08-22 section ends: *"`gene_screen` already separates the two columns
for this reason; the paired harness does not, and a reader who quotes its
number for a behaviour change is quoting a mixture."* It does now. The turn
count comes from the game's own report — `standings()` prints exactly one of
`Winner: … on turn N`, `Draw: turn limit reached on turn N`, `No winner: turn N
of M` — and a report the harness cannot read is a hard error, never a default,
because a silently-guessed divisor would restore the mixture invisibly.

Whole-game CPU is still printed. When the turn totals match, the two are the
same number algebraically and the output says so; when they do not, the gap is
game length and the output says that instead, with both turn totals. For a
byte-identical optimisation — the four landing beside this section today — the
two agree exactly, and that agreement is itself the evidence the arms played
the same game.

### 3. The conditions are half the reading

Measured while twelve sibling agents built concurrently, one binary against
itself in both arms, so the honest answer is zero:

| shape | 1-min load | absolute s/turn | paired delta | pair IQR |
| --- | ---: | ---: | ---: | ---: |
| 5x120t (the gate) | ~6 (4 of 5 seeds) | 0.0878 | — | — |
| 5x120t (the gate) | 61 → 86 | 0.1436 (**+63%**) | +0.33% | 1.48pp |
| 3x150t | ~6 | 0.1134 | — | — |
| 3x150t | 49 | 0.1737 (**+53%**) | -0.56% | — |
| 3x150t | 94 | 0.1761 (**+55%**) | +0.11% | — |

And the same experiment on the gate's real host, from this change's own CI run
(`32623627991` — the pull request touches no Rust, so both arms built
byte-identical binaries and the run is nothing but runner noise):

| host | 1-min load | absolute s/turn | paired median | pair IQR | resolution |
| --- | ---: | ---: | ---: | ---: | ---: |
| `github-ubuntu-latest` | 3.77 | 0.2389 | +0.84% | **2.37pp** | ±1.57% |
| `mbp-m5-max-128` | 61 → 86 | 0.1436 | +0.33% | 1.48pp | ±0.52% |

⚠ **The hosted runner's pair-to-pair scatter is WIDER than this Mac's under a
twelve-agent load** — 2.37pp against 1.48pp — even though its load average is
3.77 and its absolute is the steadier of the two. Interleaving cancels a
desktop's slowly-varying contention very well; it does nothing about a cloud
VM's frequency and co-tenancy jitter, which lands as a burst inside a single
pair. So **the CI budget is calibrated on the runner row and not on the
desktop row**, and the two hosts keep separate rows in the ledger precisely so
nobody averages them.

+8% is **9.5x the noise median that run measured and 5.1x the resolution it
reported**, and a failure needs two *disjoint* seed blocks to agree. +50% was
not defended by a measurement in either direction; this is.

**The absolute inflates by more than half on a busy fleet host. The
interleaved paired delta does not move at all.** That single pair of facts is
what the rest of the design rests on:

- tightening the budget from +50% to +8% is defensible, because the quantity
  being judged survived a load average of 94 on eighteen cores inside ±0.6%;
- an absolute with no load average beside it is not comparable to anything, so
  every ledger row carries load at start, peak and end, and rows are per
  machine.

What interleaving cannot cancel is a **burst landing on one arm of one pair**.
So the gate statistic is the median of the per-pair per-turn deltas, not a
pooled ratio: four clean pairs and one at +150% leave the median at 0.00% and
move the pooled number past +25%. Beside it the run prints the interquartile
spread and the smallest change that spread could have resolved (two robust
standard errors of the median, taking the larger of the MAD- and IQR-based
sigma so the estimate errs toward *noisier*). When that resolution is wider
than the budget the line says so outright: a green verdict there is **"not
seen", not "not there"**.

### 4. The absolute ledger, because a relative gate cannot see drift

Every pull request is measured against the commit before it, so the fleet can
lose five percent a month and every single run reads green. `docs/census.json`
already solved this shape — record the reading, let the number move, make the
*diff* the signal — and `docs/speed_ledger.json` is that device for cost:

```
tools/speed_ab.py --baseline B --candidate B --record-ledger \
    --ledger-machine mbp-m5-max-128 --note "why this reading was taken"
```

Deliberate, never automatic, and never written by CI — a runner cannot commit.
A reading taken on a runner is transcribed with
`--ledger-cpu/--ledger-turns/--ledger-load`, which require the same `--note`.
The gate prints the trunk's absolute cost per turn on every run either way, so
the number is in the log even before it is in the file.

`tools/test_speed_ab.py` checks the ledger's shape block against the arguments
`speed.yml` actually passes, and both against `gene_screen.rs`'s `SCREEN_*`
constants read out of the source. That is deliberate: an artefact and its
source drifting apart is the defect that put `main` red the same morning this
landed — `17a27004` was pushed with no pull request and left the generated
`GENE_HEURISTIC_RANKING.md` out of step with its generator, failing six tests
every PR inherits (fixed by #2336). An absolute cost recorded at one shape
while the gate runs another is that defect with the drift line calling the
difference a regression.

**Host scaling**, kept in the ledger because it is exactly the constant that
gets re-derived badly later: hosted 4-core `ubuntu-latest` is **2.57x** this
Mac per single-thread core — 56.23 s user CPU for 3 games at the old shape on
run 32601426938, against 21.89 s for the identical command on
`mbp-m5-max-128` at load 5.8 the next day.

### 5. Required, and how to clear one

Advisory, the gate could not do the job it exists for. There is no branch
protection on this repository — `REQUIRED_CHECKS` in `tools/civvis_collab.py`
is the only thing that makes a check binding — and `ship` merges on that tuple
without reading anything else. #2059 would have merged again with a red
advisory X beside it.

Three properties make requiring it safe, and each is pinned by a test:

1. **It always reports.** No `paths:` filter and no job-level `if:`:
   `required_check_state` reads an absent required check as *pending* and a
   skipped one as a *failure*, so either would hang every docs-only PR in the
   fleet. The scope decision is the job's first step, which always succeeds and
   costs ~40 s when there is nothing to measure.
2. **One bad pair cannot fail a merge.** Median statistic, and over budget the
   harness re-measures on a *disjoint* block of seeds and fails only if both
   agree. An ordinary run never reaches that code.
3. **An intended cost can be accepted.** A promoted feature is a performance
   event by definition, so the gate will fire on honest changes:
   `paired-cost: allow <reason>` in the pull request body passes the run, the
   same escape hatch `overwrite-guard: allow` is. The reason is mandatory —
   that sentence, the number and why it is worth paying, is the one #2059 never
   wrote.

A false failure is cleared by re-running the job (`gh run rerun --failed
<run-id>`); `ship` already re-dispatches required checks that end without a
verdict.

**It costs the merge path nothing.** On this change's own pull request
`paired-cost` and `cargo-test` both started at 06:42:35 and finished at
06:53:11 and 06:52:55 — **sixteen seconds apart**. The paired step grew from
~112 s to 288 s and the job from ~7m32s to 10m36s, which is still inside
`cargo-test`'s 10-11 minutes, so the two finish together and nothing waits
longer than it did. That is the whole reason the turn clock is 120 and not
150: four games at 150 turns would have made this gate the trunk's critical
path for every merge in the fleet.

### A note on the other instrument the load moves

Measured the same evening: `python3 -m unittest discover -s tools` on plain
`origin/main` fails **25 tests and errors 6** at load 70 on this host —
`test_ladder_watchdog`, `test_spectator_supervisor`, `test_ops_portability`,
`test_conflict_hotspots`, every one of them timing-sensitive. The identical
suite is green on a hosted runner. That is the same fact this section is
about, applied to a different instrument: a result taken on a fleet host and
not labelled with its load is not a result. It is worth fixing on its own
terms, because a suite that is red on the machine agents actually work on
trains a fleet to stop reading it — the credibility problem `rust-quality`
already cost this repository once.

### What is still owed

The `mbp-m5-max-128` row in `docs/speed_ledger.json` was taken at load 61-86
and is marked PROVISIONAL in its own note. A quiet-host row for that machine,
and the first `github-ubuntu-latest` row, are both still to be recorded — the
file is designed so that adding them is one command and the old rows stay as
history rather than being overwritten.

## 2026-08-23 — the flood stopped re-asking the ruleset what the unit is (−9.9%/turn), and a dense frontier that did not pay

The direct sequel to 2026-08-22 above. That change hoisted the two *whole-board*
facts out of the movement flood — the air-patrol scan and the passage table.
The *per-unit* ones were still being asked once per neighbour of every tile
`flow_past` expands.

### The profile that found it, at the shape a screen actually runs

`/usr/bin/sample` at 1 ms over `civvis simulate --seed 7311001 --jobs 1
--players 6 --turns 250 --width 74 --height 46 --city-states 9 --speed online
--map continents` — the #2308 standard screen shape, not the 60×38/6 the
2026-08-22 profile was taken at. Load average 16 during the sample, so read the
shares, not any wall clock. Self time, over 32,860 non-idle samples:

| leaf | self |
| --- | ---: |
| `BTreeMap<(i64,i64), SetVal>::insert` — the `BTreeSet<Pos>` envelopes | 13.4% |
| `memcmp` | 3.4% |
| `memmove` | 3.2% |
| `BTreeMap<String, f64>::get` | 2.7% |
| `free` | 2.6% |

and, inclusive, where the flood's own work sits:

| | inclusive |
| --- | ---: |
| `BasicAi::enemy_attack_envelopes` | 16.9% |
| `attack_reach_from_flood` | 12.8% |
| `flow_past` | 11.0% |
| `BTreeMap<String, f64>::get` | 4.5% |
| **`units_at`** | **4.1%** |
| `can_enter_past` | 3.3% |
| `formation_enters_enemy_zoc` | 2.3% |
| `unit_step_cost` | 2.1% |

Attributing the two rows that matter to their callers:

| the work | caller | share |
| --- | --- | ---: |
| `units_at` | `unit_max_moves_at` → `adjacent_support_effect` | 1.71% |
| `units_at` | `in_enemy_zoc_for` ← `flow_past` | 1.00% |
| `units_at` | `can_enter_past` ← `flow_past` | 0.40% |
| `BTreeMap<String,f64>::get` | `class_can_traverse` ← **`routing_zones`** | 1.69% |
| `BTreeMap<String,f64>::get` | `unit_effect` ← `unit_step_cost` | 0.10%+ |

### What changed

**A per-unit movement profile in the existing `QueryMemo` scope.** `flow_past`
reaches `unit_step_cost`, `unit_max_moves_at` and `formation_enters_enemy_zoc`
once per neighbour of every tile it expands. Between them they asked, *per
neighbour*: `unit_effect("woods_move_cost")`, `unit_effect("hills_move_cost")`,
`promotion_effect("amphibious")`, `promotion_effect("movement")` — each a
`BTreeMap<String, f64>` descent with a `memcmp` per level — two
`dedication_active` string tests, and `adjacent_support_effect`, which sweeps
the occupancy of seven tiles to find a support aura. None of it depends on the
tile. It is now derived once per unit per memo scope, with the same
no-invalidation argument `traversal_class`, `air_patrols` and
`passage_improvements` already make: the guard borrows the world immutably.

**`units_at` reads the occupancy list in place** at the flood's two sites. This
file already named it — *"`units_at` … 1.08M allocations for 4.5 MB, an average
of four bytes, because it clones a one- or two-element `Vec<u32>` out of the
occupancy map"* — and `unit_ids_at` was already there, returning the slice.

### ⚠ The fix from 2026-08-22 was a pessimization on the path with no memo

The 1.69% row above is not the movement flood. It is `build_routing_zones`,
which maps `class_can_traverse` over **every tile on the map** to label
connected regions — and it runs with no `QueryMemo` scope open.

`Game::passage_improvements`, added by #2309, builds a `Vec<bool>` over the
whole improvement list and keeps it for the scope. Its own comment says that
outside a scope it is rebuilt per call, *"exactly the work the open-coded scan
did, never more"*. That sentence is true of `air_patrols` and false of this
one: the code it replaced was a single `improvements[name].effects["passage"]`
lookup, and rebuilding the table costs one such lookup **per improvement in the
ruleset**. On the one path with no scope, #2309 turned one string lookup per
improved tile into one per improvement.

Opening a memo scope over the sweep is the whole fix — one line, with the same
`&self` argument as everywhere else. **−0.98% measured on its own on a host at
load 73**, which the table below explains is a floor rather than a figure.

The general lesson outlives the line: **a lazily built table is only "never
more work" if its miss path is as cheap as what it replaced.** A memo whose
miss path builds a whole table must not be reachable without a scope.
`air_patrols` is safe because its miss path is the identical scan;
`passage_improvements` was not, and nothing said so.

### The measurement

`tools/speed_ab.py`, which pairs the arms seed by seed, flips their order
between seeds, and **hashes each game report — so a timing difference only
counts as overhead when both arms played the same game.** Every row below
reports *same game on every seed*, which is the correctness claim: the play is
bit-for-bit what it was, the engine simply stopped repeating itself.

Both arms at 6p **74×46, 9 city-states, 250 turns online, Continents** — the
#2308 standard screen shape, on the screen's own map — over eight paired games
on seeds 7311001..7311008, **both arms rebuilt at the merged base**:

    seeds 7311001..7311008 (8 games x 1 interleave(s) = 8 pairs),
    6p 74x46 9CS 250t online continents, --jobs 1
      load average 17.30 at start, 18.33 peak, 10.70 at end
      baseline    450.87s user CPU /  1787 turns = 0.252308 s/turn
      candidate   395.30s user CPU /  1787 turns = 0.221210 s/turn
      -9.94% per completed turn (median of 8 pairs)
          — same game on every seed, done faster
      spread: IQR 11.57pp over [-20.56%, -5.00%]; this run resolves ±6.07%
      pooled -12.33% per turn; whole game -12.33% over the same 1787 turns

**That is the row to quote: −9.94% median, −12.33% pooled**, both arms built
from the base this lands on, at the shape *and the map* a screen actually runs.
The two metrics agreeing exactly is not a coincidence — they must agree when
both arms play the same game, and the harness prints it as a self-check.

⚠ The median's own resolution on this run is ±6.07%, so **−9.94% is a sign and
an order of magnitude, not three significant figures.** The pooled figure is
the tighter of the two here because the arms played identical games.

The earlier readings from this session are kept below because they say
something the headline cannot. All were taken with the pre-#2328 harness, which
never passed `--map` and so measured `tennis_ball`, and they report whole-game
user CPU rather than per turn:

| arm (old harness, `tennis_ball`, whole game) | host load | baseline | candidate | |
| --- | ---: | ---: | ---: | ---: |
| both changes | ~25 | 407.20s | 369.94s | −9.15% |
| per-unit movement profile + in-place occupancy | ~25 | 418.25s | 395.01s | −5.56% |
| per-unit movement profile + in-place occupancy | ~78 | 432.11s | 412.39s | −4.56% |
| memo scope over the connectivity sweep, on top of it | ~73 | 401.80s | 397.87s | −0.98% |
| dense frontier scratch for `flow_past` | ~72 | 399.95s | 403.19s | **+0.81% — rejected** |

⚠⚠ **Those rows do not sum, and that is the reading to take from them, not an
error in them.** The same change — the movement profile, an unchanged binary,
the same seeds and shape — reads −4.56% at load 78 and −5.56% at load 25. A
machine that is already memory- and scheduler-bound returns less of a CPU-work
saving, so **a loaded host understates an optimization**, and a per-part row
taken at load 73 is a floor rather than that part's figure at rest. The split
between the two shipped changes is therefore not known to better than "both are
real and the profile is the larger"; only the total is quoted as a result.

⚠ A dozen agents share this machine. The pairing and the alternating run order
are what make any of these worth quoting at all; a single-arm reading at load 78
would mean nothing. **The digests are not provisional** — 40 paired games across
five windows, two harnesses and two maps, every one of them *same game on every
seed*. That is the claim this change actually rests on.

### Rejected: a dense frontier for `flow_past` (+0.81%)

`flow_past`'s `best` was a `BTreeMap<Pos, f64>` keyed on a hex coordinate,
relaxed once per neighbour of every tile — the classic case for the dense
per-slot scratch `first_route_step` already uses, indexed by
`TileGrid::index_of`. `TileGrid` keeps its tiles sorted by `Pos`, so the
reached set read back in index order reproduces the tree's iteration order
exactly, and the four callers that turn it straight into a result see no
change: *same game on every seed*, all eight.

**It measured +0.81%, and was reverted — but the clock is not what decided
it.** At ±1% on this fleet no available clock resolves a sign, so the verdict
is a counter. Instrumented over one whole standard-shape game (seed 7311001, 6p
74×46, 9 city-states, 250 turns), counting every `flow_past` call, every
relaxation probe, and the size of every reached set:

| | |
| --- | ---: |
| `flow_past` calls in one game | **250,000** |
| relaxation probes | 9,848,274 — **39.4 per flood** |
| tiles reached | 3,364,457 — **13.5 per flood** |

| reached set | share of floods |
| --- | ---: |
| 1 tile | 0.2% |
| 2–5 | 6.3% |
| **6–11** | **52.2%** |
| 12–23 | 30.2% |
| 24–50 | 9.7% |
| 51–132 | 1.3% |
| 133+ | 0.03% |

**Rust's B-tree holds 11 keys in a node, so 58.7% of these floods are a
`BTreeMap` of exactly one node** — a flat, cache-resident array — and 98.7% are
at most two levels. There is no tree descent to remove. What the dense version
adds is real: a `Vec<f64>` sized to all 3,404 tiles (27 KB, written at ~13
scattered slots) in place of one hot node, plus a sort to rebuild the ordering
the tree supplied for free. Even if all 9.8M probes were made free, at a
plausible 20 ns each that is 0.2 s of a ~50 s game — an **0.4% ceiling** against
a cache cost that is certain.

That is this file's ninth null of the same shape, and the second in this exact
spot: *"Route-search scratch reuse: rejected"* above measured the same idea 25%
slower in 2026-07 and diagnosed it identically — *"it replaces cheap dense
initialization with an extra per-tile generation array … for this map size,
that additional cache traffic loses to the allocator."* The standing rule it
produced — *the payer is an expensive derivation that is recomputed, not a
cheap operation that is frequent* — predicted this one before it was written.

The three changes that *did* pay in this area — #2309's two and the profile
above — all removed a derivation that was being recomputed. Nothing that merely
made frequent cheap work cheaper has ever paid here. The count is now nine
nulls against five wins and it has still never gone the other way.

⚠ The next target is unchanged from 2026-08-22 and is now **13.4% of self
time**, up from 9.0%: `AttackEnvelopes = Vec<(u32, Arc<BTreeSet<Pos>>)>`, whose
`BTreeMap<(i64,i64), SetVal>::insert` is the largest single leaf in the
profile. That set is queried with `contains` and iterated in sorted order, so a
sorted `Vec<Pos>` with `binary_search` gives identical answers and identical
order with no node allocation. It touches ~40 sites and deserves its own
change. Note that this is the *opposite* shape to the rejection above and is
not evidence against it: those sets hold hundreds of positions and are built
once and read many times, where the flood's frontier holds tens and is thrown
away.

## 2026-08-26 — a third of every profile in this file had no symbol

Every ranked hotspot list above was drawn from about two thirds of the running
samples. The other third is reported by `/usr/bin/sample` as
`<deduplicated_symbol>` — identical machine code folded to one address, one
name kept — and it is the **largest single entry in the profile**, larger than
any named leaf and larger than the last four shipped optimizations put
together. Nothing in this file has ever mentioned it.

This entry does two things: it closes the instrument gap, and it re-profiles
`4b26eafb` (#2563) with the gap closed. `tools/profile_civvis.py` is the
harness; `tools/test_profile_civvis.py` pins the parsing on every pull request.

### The flag does not work, and that is the finding

The obvious fix is to stop the linker folding. It was tried five ways, one game
each, seed 7311001 at the screen's shape, `ci` profile, folded share of running
samples:

| build | folded |
| --- | ---: |
| the `ci` profile as it ships | **32.54%** |
| `-C link-arg=-Wl,-no_deduplicate` | 31.10% |
| `-Wl,-no_deduplicate` + `-C strip=none` | 32.59% |
| `CARGO_PROFILE_CI_STRIP=none` | 31.59% |
| `CARGO_PROFILE_CI_DEBUG=1` + `CARGO_PROFILE_CI_STRIP=none` | 30.35% |

`-no_deduplicate` is a real option and reaches the link — a deliberately
invented `-Wl,-no_such_option_at_all` fails with `ld: unknown options:` and
this one does not — and it moves the number by noise. Keeping debug info
quadruples the symbol table, 35,810 entries to 114,047, and still leaves 30%.
Whatever merges these bodies is upstream of the linker, and
`-Z merge-functions=disabled` is nightly-only while the fleet is on stable.

⚠ **Do not spend another afternoon on the flag.** The table above is why it is
in this file.

### The answer is a caller, not a name

A folded leaf has lost its own symbol and kept every one of its parents, and
the parent is named. That is the whole fix, and it is what a reader wanted
anyway — *which subsystem is this?*, not *which monomorphization?*.
`profile_civvis.py` credits every placeholder to its nearest **named** ancestor
and prints the section on every run. Seed 7311001, share of the busiest thread:

| the unnamed third | share |
| --- | ---: |
| `tile_has_visibility_line` ← `visible_tiles_from` | 2.67% |
| `in_enemy_zoc_for` ← `formation_enters_enemy_zoc` | 2.17% |
| **`Vec::clone` ← `Game::clone`** | **1.43%** |
| `can_enter_past` ← `flow_past` | 1.21% |
| `spec_from_iter` ← `can_enter_past` | 1.15% |
| `healing_location` ← `safe_healing_step` | 0.98% |
| `build_reverse_flow_field` ← `route_step_to_any` | 0.76% |
| **`Vec::clone` ← `speculative_clone`** | **0.76%** |
| `defensible_district_owner_at` ← `in_enemy_zoc_for` | 0.75% |
| `units_at` ← `unit_max_moves_at`'s `f64::max` fold | 0.69% |
| … 37.15% attributed in total | |

Sight, the movement flood, and **whole-`Game` cloning**. The first two are
already ranked in this file. The third is new: 2.19% of the thread is `Vec`
copies made by `Game::clone` and `speculative_clone`, and no profile in this
document has ever shown it, because it was always inside the placeholder.

### The re-profile, with the third put back

`tools/profile_civvis.py --seed 7311001 --turns 250`, `4b26eafb`, load ~3-7 on
18 cores, 15,770 samples on the busiest thread. Inclusive, entry frames above
99% dropped:

| | inclusive |
| --- | ---: |
| `AdvancedAi::take_turn_inner` | 96.6% |
| `advanced_units` | 53.1% |
| `advanced_military_step_with_decline` | 46.1% |
| `BasicAi::healing_step` | 37.7% |
| `plan_general_unit_turn` | 33.7% |
| `BasicAi::retreat_step` | 31.0% |
| **`BasicAi::take_turn_inner` — the minor seats** | **28.3%** |
| `BasicAi::military_step` | 24.8% |
| `enemy_attack_envelopes` | 21.9% |
| `attack_reach_from_flood` | 14.9% |
| **`forcing_reply_penalty_owned`** | **14.3%** |
| `Game::apply` | 13.2% |
| `flow_past` | 10.4% |
| vision (`vision_frame` 8.7, `player_vision` 7.9) | ~9% |

and the roll-ups, as a share of running samples: **allocator and libc memory
primitives 12.9%**, unnamed-but-now-attributed 32.5%.

### What this re-ranks

1. **`BasicAi::take_turn_inner` at 28.3% is the city-states and barbarians.**
   `advanced.rs` hands a minor or barbarian seat straight to `self.base` and
   returns, so that row is entirely minor-seat deliberation, and 19 points of
   it are `military_step → healing_step`. The 2026-08-22 entry above measured
   87% of `precise_evacuation`'s cost on those seats and −29.1% per turn from
   withholding it there; this is the same finding from the other direction,
   four days and 206 merges later, and **it is still `true` in both
   `BasicAi::new()` and `BasicAi::with_weights()`**. It remains unreachable by
   the gene screen, which varies major genomes only.
2. **`forcing_reply_penalty_owned` at 14.3% has no gene row, no evaluator arm
   and no depth constant.** It clones a whole `Game` per candidate through
   `speculative_clone`, and `Game::apply` at 13.2% and the 2.19% of `Vec`
   copies above are largely it. That is precisely the shape of `#2059`: a
   default nobody can price because it is not an arm. The remedy is the same
   one that was applied to `precise_evacuation` — register it, then measure —
   and it should happen before anything tries to optimize it.
3. **The envelope reach does not depend on who is asking.**
   `compute_enemy_attack_envelopes(g, pid)` uses `pid` only to *filter* which
   units are hostile and visible; the expensive part,
   `g.attack_reach_from_flood(unit.id)`, takes the enemy's id and the board and
   nothing else. `enemy_envelope_cache` is a field of `BasicAi`, so with six
   majors, nine city-states and a barbarian seat, **the same enemy's flow field
   is computed up to sixteen times per board**. Hoisting that memo to `Game`
   beside `vision_frames` — which already carries a content-stamped cache
   across `speculative_clone` and is documented exact — would be
   answer-identical by construction. Unmeasured; the counter that would size it
   is one probe on the call site.
4. `Sphere::distance` is 3.31% of running self time and `slice::binary_search`
   1.61%, both of which are the ring lookup inside `wdist`. `can_enter_past`
   still re-asks `wdist(from, pos) != 1` for a neighbour its caller just
   enumerated (rank 5 of the 2026-08-21 list, never taken).

## 2026-08-26 (later) — the tactical picker cloned the board twice and applied the same action to both

The entry above this one attributes the profile's unnamed third by caller, and
two of the lines it produced had never appeared in a profile in this file:

    1.43%  Vec::clone  <-  Game::clone
    0.76%  Vec::clone  <-  speculative_clone

That is the tactical evaluator, and reading it led straight to the cause.
`plan_tactical_orders` scored every candidate action like this:

```rust
let inputs = candidates.iter()
    .map(|(_, action)| (g.speculative_clone(), g.speculative_clone(), action.clone()))
    .collect();
pool.map_owned(inputs, move |(attack, reply, action)| {
    let attack = Self::tactical_attack_result_owned(attack, pid, uid, &action, &plan);
    (attack.value, attack.eliminates_enemy_unit,
     Self::forcing_reply_penalty_owned(pool, reply, pid, uid, &action))
})
```

**Two whole-`Game` clones per candidate, and both of them apply the same
action.** `tactical_attack_result_owned` calls `after.apply(pid, action)` to
price the attack; `forcing_reply_penalty_owned`'s first statement is
`after.apply(pid, action)` to price the enemy's answer to it. The engine is
deterministic, so the second board was bit-for-bit the first. The serial arm
did the same thing one line further down.

### The fix, and why it is exact

`Game::apply` is the **only** mutation `tactical_attack_result_owned` makes —
everything else it touches is a read (`units_at`, `city_at`, `encampment_at`,
field reads for the before-snapshot) — so the board it finishes with *is* the
board the reply search was rebuilding. It now takes `&mut Game` and reports
what happened to it:

```rust
enum AppliedAttack { Applied, Refused(String), NotScored }
fn tactical_attack_result_in(after: &mut Game, ..) -> (ExactAttackResult, AppliedAttack)
fn forcing_reply_penalty_applied(pool, after: &mut Game, applied, pid, uid, action) -> f64
```

The three arms reproduce the old function case for case: `Refused` carries the
reason `note_illegal_attack` records and returns 1,000.0; `NotScored` — the
action was not this unit's attack, so nothing was applied and nothing was
scored — applies it here, which is the one arm that still pays an apply and is
exactly the arm that used to pay a clone as well; `Applied` goes straight to
`forcing_reply_penalty_from_position`. The 135.0 charged to an attacker that
did not survive its own attack is unchanged and is now charged in one place.

⚠ `forcing_reply_penalty` — the `&Game` entry point eight tests use — stays,
and now routes through `AppliedAttack::NotScored`, so those tests exercise the
new path rather than a retired one.

### The measurement

**The clock could not read it, and the counter could.**

Six paired games, seeds 7311001..7311006, 6p 74x46 9 city-states 250 turns
online Continents, both arms built in one worktree from one base:

    load average 62.64 at start, 62.64 peak, 24.77 at end
    baseline    295.03s user CPU /  1335 turns = 0.220999 s/turn
    candidate   317.53s user CPU /  1335 turns = 0.237847 s/turn
    +7.12% per completed turn (median of 6 pairs)
        — same game on every seed
    spread: IQR 20.82pp over [-12.22%, +24.95%]; this run resolves +/-12.60%

⚠⚠ **THAT +7.12% IS NOT A READING, AND THE RUN SAYS SO ITSELF.** Its own
resolution is +/-12.60% — the verdict is *not seen*, not *not there* — and the
load average was 62 because a `cargo test` of this very branch was running
beside it. The 2026-08-23 entry above already wrote the rule this breaks: at
this scale on a busy fleet, **stop planning to resolve it with a clock;
instrument the work instead, and quote the clock only for its report-digest
verdict.** That verdict is the half worth keeping and it does not care about
load: *same game on every seed*, six paired 250-turn games. The change is exact.

So the result is a counter, taken with `AtomicU64`s on `speculative_clone` and
`Game::apply` over one whole standard-shape game (seed 7311001):

| per game | baseline | candidate | |
| --- | ---: | ---: | ---: |
| `speculative_clone` calls | 36,533 | 33,142 | **-3,391 (-9.28%)** |
| `Game::apply` calls | 144,027 | 140,636 | **-3,391 (-2.35%)** |

**Exactly 3,391 of each**, which is the change's own arithmetic reported back:
one clone and one apply per tactical candidate, and the tactical picker scores
3,391 candidates in a 250-turn game. Nine percent of every speculative clone in
the simulator was a second copy of a board that already existed.

⚠ **Do not read that as a nine-percent speed-up.** The profile above puts
`Vec::clone` under `Game::clone` and `speculative_clone` together at 2.19% of
the thread and `Game::apply` at 13.2% inclusive, so removing 9.28% of the
clones and 2.35% of the applies predicts a few tenths of a percent — real,
permanent, and **below what any clock on this fleet resolves**. The honest
claim is the counter and the digest, not a percentage.

### What this does not do

It halves the clones in the tactical picker; it does not touch the reply
search's own cost. `forcing_reply_penalty_owned` was 14.3% of the main thread
inclusive in the profile above, and `forcing_reply_line` recurses and clones a
`Game` per line inside that. **That machinery still has no gene row, no
evaluator arm and no depth constant** — the shape of #2059, named in the entry
above and unchanged by this. Registering it is blocked today rather than
undone: a `Kind::Production` row would make `ledger_default_on` answer
`Some(false)` and switch a shipped behaviour off at deployment (the trap
`genes.rs` documents for the other six), so the row and either a measurement or
an operator pin have to land together — and `tools/genes.py`,
`docs/gene_ledger.json` and the ranking are being regenerated by two open pull
requests as this is written.

## 2026-08-26 — the minor-seat evacuation saving does not reproduce, and per-completed-turn is confounded when a treatment changes game length

The 2026-08-22 entry above is the origin of a number that has steered this
file's priorities ever since: withholding `precise_evacuation` from city-states
and barbarians measured **−29.1% per completed turn**, and 87% of the feature's
cost was therefore on seats no evaluation varies. The entry two sections up
re-ranks the minor seats first on the strength of it.

**It does not reproduce.** Re-measured on `def819677`, `tools/speed_ab.py`,
four paired 250-turn games at the screen's own shape, the treatment applied at
the one line that decides it — `self.base.precise_evacuation = false` inside
`AdvancedAi::take_turn_inner`'s `minor || barb` branch — with both binaries
built in one worktree from one base and verified to differ:

```
load average 11.05 at start, 13.81 peak, 5.75 at end
baseline    167.39s user CPU /  835 turns = 0.200468 s/turn
candidate   191.42s user CPU /  900 turns = 0.212691 s/turn
-6.41% per completed turn (median of 4 pairs)
   — the reports differ on all 4 seeds, so this is what the changed behaviour
     costs, not an overhead measurement
spread: IQR 82.55pp over [-35.58%, +73.47%]; this run resolves +/-61.19%
pooled +6.10% per turn; whole game +14.36%
```

**The median and the pooled figure have opposite signs**, and the run's own
resolution is ±61.19%. At four pairs of a treatment that changes the game, this
measures nothing. It certainly does not measure −29.1%.

### ⚠⚠ The correction that outlives the number: dividing by turns does not remove a length confound

The 2026-08-22 entry's method paragraph says it measured "four seeds interleaved
on one revision, **dividing by turns so game length cannot confound it**". That
sentence is false in exactly the case it was written for, and this file already
contains the evidence:

| clock | s/turn |
| ---: | ---: |
| 120 | 0.0878 |
| 150 | 0.1150 |
| 250 | 0.1833 |

**Cost per turn rises steeply with the turn NUMBER.** A treatment that makes
games longer therefore shifts the *mix* of turns toward later, more expensive
ones — the withheld arm above played 900 turns against 835, +7.78% — and the
per-turn average moves with the mix even if the per-turn cost of every
individual turn is unchanged. Dividing by turns removes the *count*, not the
*composition*.

So the rule needs its fourth statement:

> **Per completed turn is confound-free only when both arms complete the same
> number of turns.** For a byte-identical optimisation they do, by construction,
> and the metric is exact. For a behaviour change they do not, and per-turn is
> biased in the direction of whichever arm plays longer. That is a *third*
> way this file has now been wrong about the same feature: whole-game time was
> a mixture (2026-08-22 retracting 2026-08-21), and per-turn is a mixture too.

The instrument that answers it is a counter, not a clock — the same conclusion
the 2026-08-23 entry reached at ±1%, arrived at here from the other end.

### What survives, and it is the part worth acting on

The *attribution* is unaffected, because it comes from the call graph rather
than from a clock:

- `BasicAi::take_turn_inner` is **28.3% of the main thread inclusive**, and
  under `AdvancedAi::take_turn_inner`'s `minor || barb` branch that row is
  entirely city-state and barbarian deliberation.
- **19 of those points are `military_step → healing_step`**, the branch
  `precise_evacuation` gates through `retreat_step`.

And a second, independent instrument agrees with it to within a third of a
percentage point. An `AtomicU64` on `BasicAi::compute_enemy_attack_envelopes`,
split on `self.minor || self.barb`, over one whole standard-shape game (seed
7311001, 6p 74×46, 9 city-states, 250 turns, Continents):

| per game | |
| --- | ---: |
| envelope computations for **city-states and barbarians** | **11,310** |
| envelope computations for the six majors | 28,244 |
| **minor-seat share** | **28.6%** |
| `attack_reach_from_flood` calls, all seats | 254,415 |

**28.6% from the counter against 28.3% from the call graph**, measured
different ways on different runs, and neither depends on the host or on how
long the game ran. *That* is what the minor seats cost.

So roughly a fifth of the simulator is minor-seat evacuation machinery, and
that number is solid. What is *not* established — and was believed on the
strength of the retracted figure — is that switching it off recovers any of it.
It changes what city-states and barbarians do, which changes the game the majors
play, which changes how long the game runs and how expensive its turns are.

**For the next reader:** price it with a counter that attributes work to seat
class (`compute_enemy_attack_envelopes` calls split on `BasicAi::minor`/`barb`
is the obvious one), and treat any clock reading of a length-changing treatment
as a mixture until both arms are shown to complete the same number of turns.

### Addendum 2026-08-27: a sound geometric prefilter was still the wrong saving

One exact candidate was built and deliberately **not shipped**. Before
`retreat_step` constructed its hostile-envelope table, it checked whether a
visible hostile could geometrically reach the current tile next turn. The
bound used the ruleset's 0.25-MP route floor only when every terrain cost was
positive and every feature cost non-negative; a custom ruleset that could make
a step free fell straight through to the existing full calculation. City and
Encampment strikes stayed exact, air units fell through because their attack
disk is centred on an operation origin, and every in-range unit still used the
old terrain-accurate envelope. The helper's negative answer was therefore a
proof, not a heuristic.

The proof did not pay for its source-roster scan. Applied to every seat it
read **+3.56% per completed turn** over two 150-turn paired games (reports
identical; resolution ±2.82%). Scoped to the city-state/barbarian seats this
section attributes the work to, it read **+0.64%**, inside that run's ±1.0%
noise floor; again every paired report was identical. The deciding instrument
was a temporary exact trace on seed 7,320,620 at 6p, 74×46, 9 city-states,
Online Continents, 150 turns: the gate avoided only **27** calls to
`enemy_attack_envelopes`. Each would have been one saved table fetch, but the
gate scanned potential sources on every minor-seat retreat and could not repay
that fixed cost.

Do not retry this as a radius tweak. A future version needs a maintained,
cheap local-threat index; without one, the conservative source scan is the
work. The behavioral `precise_evacuation` switch remains a different question
and is still subject to the length-confound warning above.

### ⚠ Addendum, same day: the +7.12% two sections up was load, and the counter was right

The entry on the tactical picker's double clone reports **+7.12% per completed
turn at load 62** with its own resolution at ±12.60%, calls it *not seen rather
than not there*, and rests its claim on a counter instead — 3,391 clones and
3,391 applies removed per game, predicting "a few tenths of a percent".

Re-measured once the fleet went quiet, on **eight fresh seeds** so nothing is
reused from the first run:

```
seeds 7311011..7311018 (8 pairs), 6p 74x46 9CS 250t online continents
load average 2.84 at start, 10.07 peak, 3.77 at end
baseline    306.97s user CPU /  1757 turns = 0.174711 s/turn
candidate   308.24s user CPU /  1757 turns = 0.175436 s/turn
-0.50% per completed turn (median of 8 pairs) — same game on every seed
pooled +0.42% per turn; this run resolves +/-5.71%
```

**Median −0.50%, pooled +0.42%, both inside half a percent of zero and inside
the run's own resolution.** That is the counter's prediction, met. The +7.12%
was the host, and the honest reading of both runs together is: the change is
exact, it removes 9.28% of the simulator's speculative clones, and its effect on
the clock is smaller than this fleet can measure.

Two things worth keeping from the pair of readings:

- **The absolute moved by more than the effect being hunted.** The same
  baseline binary at the same shape read 0.220999 s/turn at load 62 and
  **0.174711 s/turn at load 2.84** — a 21% swing from the host alone, on a
  quantity a third of a percent was being sought in. `docs/speed_ledger.json`'s
  conditions block says exactly this; here it is again, from a change whose
  true size sits under the noise.
- **The exactness claim never wavered.** *Same game on every seed* on both
  runs, fourteen paired 250-turn games in total, at load 62 and at load 2.84.
  A report digest does not care what else the machine is doing, which is why it
  is the half of a paired run worth quoting when the timing is not.


## 2026-08-27 — purchase-price memo (scoped to one `QueryMemo` guard) and a non-allocating production block key

`legal_purchase_actions_for_city` asks `unit_purchase_cost_for_formation`
once per unit kind, formation (0/1/2) and currency (gold/faith) — six full
price derivations per unit kind per city per ask, each one walking policies,
buildings, districts, era, game speed and Great People/religion discounts.
`legal_actions_within`'s purchase family repeats the identical sweep, and
several AI call sites (`ai.rs`, `ai/advanced.rs`, `gold_and_cards.rs`,
`religion.rs`) ask the same price again elsewhere in the same turn's
decision-making.

### ⚠ The first design was wrong, and a pre-existing test caught it before it shipped

The first cut mirrored `producible_items`: a cache keyed on
`(pid, cid, unit, formation, currency)` that outlives `QueryMemo`, cleared
only at explicit sites (a successful `Game::apply`, the mirror-input
`replace_*` calls). `district_building_wonder_runtime_tests::
land_combat_purchase_requires_an_unreserved_city_center_combat_layer` failed
against it: `unit_purchase_cost_for_formation` reads live unit occupancy
through `land_combat_purchase_slot_open` (`self.units_at(city.pos)`) and the
production queue head (`city.queue.first()`), and that test edits the queue
and calls `relocate` directly — both `pub(crate)`, neither going through
`Game::apply` — between two otherwise-identical asks, expecting the second to
differ. The persistent design served the first answer back stale.

**The fix scopes the cache like `Game::tile_appeal`'s `appeal` field instead**
(`QueryCache::purchase_price`, now `RefCell<Option<BTreeMap<...>>>`): armed
only while a `QueryMemo` guard is open, cleared on that guard's outermost
`Drop`, exactly like `appeal`, `movement`, `unit_ids` and the rest of that
family. Outside any guard — a bare call, which is what the caught test and
any direct-mutation caller do — the field stays `None` and every ask derives
fresh, byte-for-byte the function's behaviour before this cache existed. That
also makes the fix airtight against the exact bug that broke the first
design: a `QueryMemo` guard holds `&Game`, so `Game::apply` (`&mut self`)
cannot be called while one is alive, and `relocate`/a queue edit made outside
any guard never had a stale answer to leave behind in the first place.

The benefit this design keeps is real but narrower than the persistent one:
it removes duplication only between calls that share one already-open guard
(nested `query_memo()` calls inside one decision), not across separate
top-level calls. `legal_purchase_actions_for_city` itself has no internal
duplication to remove — each `(unit, formation, currency)` combination is
asked exactly once per city by construction — so the saving is entirely
cross-call-site, and how much of it survives the narrower scope depends on
how much of the AI's purchase-pricing work already runs under one shared
guard. The scratch `AtomicU64` measurement taken against the first (buggy)
design read 4,375,259 asks / 2,993,698 derivations over one 150-turn game;
that number is **retracted** along with the design it measured; a fresh
measurement against the guard-scoped version is the next reader's first
follow-up here, not yet re-taken under fleet time pressure.

### The second half, unaffected by the above: a non-allocating production block key

`production_block_key` built a fresh `String` (`format!("formation:{unit}:{formation}")`
and five siblings) for every candidate item at several call sites, including
unconditionally at the top of `can_produce` and once per queued item in its
duplicate-scan. `ProductionKey` is a `Copy` enum over `Name` (already an
interned `u32`) standing in wherever a key is only compared or hashed;
`production_block_key` becomes a thin `.to_block_string()` wrapper kept at the
three external boundaries that still need a `String` — `blocked_production`,
`blocked_purchases`, `host_buildable`/`host_purchasable` — because those maps
cross the live mirror's serde boundary (`mirror.rs` calls
`Game::production_block_key` directly and was left untouched). `can_produce`
now only builds that `String` when `blocked_production`/`host_buildable`
actually holds an entry for the city — empty on an ordinary, non-mirrored
board — and its queue duplicate-scan compares `ProductionKey` values directly
instead of formatting one `String` per queued item. This half introduces no
caching and carries none of the risk above: it changes only how a key is
represented, never when or whether one is computed fresh.

### Exactness

`purchase_price_memo_tests.rs` covers: a warm ask matching a cold ask under
one shared guard, across a three-city fixture, with every memoized answer
also checked against an uncached re-derivation for every unit/formation/
currency/city; the memo field never arming outside a guard (the shape of the
bug above, pinned directly); and a host-priced answer reflecting a later
purchase refusal immediately. `tools/speed_ab.py` and
`advanced_v1_plays_the_same_game_it_always_did` both agree on report digests
before and after — see the PR body for the exact command and hashes. No
action list changed order or content.
## 2026-08-27: per-ask vision allocations paid for answers that had not moved

Vision sat at roughly 9% of the main thread, and a chunk of that share was
small, high-frequency allocations that answered no differently from a cached
borrow. Two exact changes, both in the single-seat sight-frame path
(`Game::player_vision_frame` / `Game::vision_frame`):

1. **16 non-test call sites cloned a whole `TileBits` for a read-only
   membership check.** `player_vision_now` returns an owned `TileBits`,
   cloned out of the engine's own `Arc<TileBits>` cache
   (`player_vision_frame`). Every production call site only ever read the
   bits afterwards — `Game::sees`, `ranged_order_is_legal`,
   `combat_target_visible_at`, and the rest — so all 16 switch to
   `player_vision_frame`'s `Arc`. `AdvancedAi::BattlefrontFrame` followed the
   same change: it stored a fresh clone of the turn-start frame every turn,
   and now stores the `Arc` instead. `player_vision_now` itself stays,
   `#[cfg_attr(not(test), allow(dead_code))]`, for the handful of test call
   sites that want an owned snapshot on purpose.

2. **`vision_input_stamp_with_suzerains` rebuilt its own inputs on every
   ask, cache hit or not.** Deciding whether the *cached* sight frame was
   still valid required building a fresh `BTreeMap<minor, suzerain>`
   (`suzerain_input_map`) and a fresh `BTreeSet<viewer>`
   (`visibility_viewers`) on every single call — including a repeat ask on a
   board that had not moved at all. Both are now memoized behind a new
   `Game::diplomacy_epoch`, following the same discipline `map_geometry` and
   `unit_stamps` already use above it in `VisionFrameCache`: `Players` gets
   a `Units`-style mutation epoch (bumped in the three routes that reach
   `&mut Player` — `get_mut`, `IndexMut::index_mut`, `iter_mut` — plus
   `push`; the wrapped `Vec` is private, so that is the whole surface).
   `Cities` gets an analogous `generation` counter bumped inside its
   existing `invalidate()`, riding the same eager, exhaustive-by-construction
   guarantee `city_roster`'s sight fold already documents. `active_emergencies`
   is different: it is a plain `pub Vec<Emergency>` a couple of engine paths
   and several tests write in place, not a closed type like the two above, so
   a bumped counter at its two real mutation sites (declare, resolve) could
   silently miss a direct write — an early version of this change did exactly
   that and a test that warmed the cache before pushing straight onto
   `active_emergencies` would have gone stale. `diplomacy_epoch` folds its
   live content instead (`ends`, `members` — the two fields
   `visibility_viewers` reads), which cannot be bypassed and costs nothing
   next to the allocation it is guarding, since the vector holds at most a
   handful of live emergencies.

### Measured

Temporary `AtomicU64` counters on `suzerain_input_map`, `visibility_viewers`,
and the `TileBits` clone inside `player_vision_now` (not committed — added to
a scratch clone of the pre-change commit for "before", and to this branch for
"after"), one 150-turn game, `--jobs 1` (seed 7320000, 6p 74×46, 9 city-states,
online, continents):

| per game | before | after | Δ |
| --- | ---: | ---: | ---: |
| `suzerain_input_map` calls | 69,022 | 26,944 | **-61.0%** |
| `visibility_viewers` calls | 101,585 | 83,435 | **-17.9%** |
| `TileBits` clones (`player_vision_now`) | 19,443 | 0 | **-100%** |

The remaining `visibility_viewers` calls are the roughly-dozen direct
(uncached) call sites elsewhere in `game.rs` this change deliberately left
alone — see "What was left out" below; `suzerain_input_map` has no such
direct callers left, so its whole remaining count is genuine diplomacy-epoch
misses (a suzerainty, envoy, city, or turn change) rather than redundant
re-asks.

### Exactness

`tools/speed_ab.py` (seeds 7320000-7320001, 2 paired 150-turn games, same
shape as the counters above) reports the same game on every seed — identical
report digests, baseline against candidate — and
`advanced_v1_plays_the_same_game_it_always_did` passes. A new test,
`diplomacy_caches_agree_with_an_uncached_derivation_across_every_input` in
`src/game/visibility_tests.rs`, asserts the memoized suzerain map and viewer
set equal a from-scratch derivation across a suzerainty change, an envoy
change that does not flip it, a unit move, and a spy move — and separately
that the last two correctly leave `diplomacy_epoch` untouched, since neither
`suzerain_input_map` nor `visibility_viewers` reads a unit or a spy (the spy
still moves the *overall* stamp, folded fresh on every ask by
`base_vision_input_stamp`, entirely outside this cache).

### What was left out

- The larger per-tile viewer-count redesign this task named was explicitly
  out of scope.
- `battlefront_visibility`'s roughly two dozen other call sites in
  `ai/advanced.rs` needed no edits beyond the `Arc<TileBits>` return-type
  change: the type flows through `let visible = self.battlefront_visibility(...)`
  by inference, since every one of them only ever reads `&visible`. The one
  site that did need a fix was a direct `BattlefrontFrame { visible, .. }`
  construction in `src/ai/advanced/tests.rs`, where a `TileBits` local no
  longer matched the field's new type.
- A handful of direct (uncached) `self.visibility_viewers(pid)` call sites
  remain scattered through `game.rs` outside `vision_input_stamp_with_suzerains`
  (legal-action-enumeration-shaped functions, mostly). Routing them through
  `with_visibility_viewers` would mean restructuring each function's control
  flow into the closure-based API for a caller that, unlike the per-ask sight
  path, is not obviously asked the same question twice — left alone rather
  than widen this pass.

## 2026-08-27 — the envelope table opened one memo scope per flood, and swept a cache that had nothing to sweep

`docs/AI_GAPS.md`'s late-game crawl (#2611) and today's profile both put
`enemy_attack_envelopes → compute_enemy_attack_envelopes →
attack_reach_from_flood → flow_past` at about a fifth of the main thread. The
floods themselves are the answer to a real question and this entry does not
touch one. It is about the four things the machinery *around* them charged on
every ask, none of which can change a decision.

Counted, not clocked — `AtomicU64`s in a scratch build that is not committed,
over one whole 150-turn game at the shape `tools/speed_ab.py` uses (`civvis
simulate --seed 7320000 --jobs 1 --players 6 --turns 150 --width 74 --height 46
--city-states 9 --speed online --map continents`, `ci` profile):

| per game | before | after |
| --- | ---: | ---: |
| envelope asks (`enemy_attack_envelopes`) | 51,500 | 51,500 |
| of those, board-key hits | 16,319 | 16,318 |
| table computations | 35,181 | 35,182 |
| `attack_reach_from_flood` calls | 218,269 | 218,260 |
| **outermost `query_memo` scopes those floods opened** | **218,269** | **35,182** |
| per-enemy store sweeps (`store.retain`) | 35,181 | **2,775** |
| store entries those sweeps walked | 3,076,566 | **227,564** |
| unit records the board diff built per game | 8,977,330 | 8,977,650 |
| …of those, hashed twice into and out of a `HashMap` | 8,977,330 | **0** |
| fingerprint mixing rounds, unit fields only | 734,608,784 | **91,826,098** |

⚠ The *after* column is one run of a build that also carried two candidate
changes to the speculative-attack path which were then **discarded** — see
"What the counter refused" below. They are why `floods` moves by 9 in 218,269
and `hits` by one; no other row is theirs.

### 1. Every flood was the outermost memo scope of its own

`Game::flow_past` opens `self.query_memo()`, and nothing above it did — so each
of a table's floods was an outermost scope, and everything a scope holds was
derived again for the next enemy in the same loop. `air_patrols` is a scan of
every unit in the world, and it exists as a memo entry precisely because
`can_enter_past` asks it once per neighbour of every tile a flood expands;
`passage_improvements` is a table over every improvement in the ruleset;
`traversal` and `movement` are the per-unit terms of the step cost. **218,269
floods over 35,181 tables: 83.9% of those scopes were one flood paying again
for what the previous flood in the same table had just derived.**

One scope now wraps the whole per-enemy loop. It is exact because a memo scope
can only lie if the board moves under it, and this one is taken over `&Game` —
nothing inside can mutate it — and it is dropped before the ask returns, so no
caller inherits it.

It is opened at the call site in `enemy_attack_envelopes` rather than inside
`compute_enemy_attack_envelopes`, which has the same effect and leaves that
function's interior to #2632.

### 2. The board diff rebuilt a `HashMap` of the whole army on every ask

`envelope_board_delta` built a fresh `HashMap<u32, EnvelopeUnit>` of every unit
in the game, hashed each id again to look its predecessor up, and threw the
previous table away — **8,977,330 records a game, each hashed twice**, to
report a list of touched tiles that is usually one unit long.

Both rosters are ordered by id: `Game.units` is a `BTreeMap`, and the stored
board is now a `Vec<(u32, EnvelopeUnit)>` kept in the same order. The diff is a
merge — one pass, one allocation, no hashing at all. The comparison it makes is
the same `EnvelopeUnit` equality over the same fields, and
`the_delta_tracks_every_field_the_board_key_hashes` still holds the field set
to the board key's. `the_merge_diff_reports_what_a_whole_board_diff_would`
writes the table version out and compares the two as sets with a moved unit, a
born unit, a dead unit and a changed patrol all in flight at once, which is
where a merge cursor goes wrong and a one-change-at-a-time test does not look.
Only the order within the returned `Vec` differs, and its single reader asks
whether a sensitive set contains any of them.

### 3. The sweep ran on every ask to find the removals of a board that has none

`store.retain(|id, _| g.units.contains_key(id))` walked the whole per-enemy
cache on every ask, hit or miss, and a board loses a unit on very few of them:
**2,775 asks out of 35,181, and 92.6% of the 3.08 M entries it walked were
walked for nothing.**

The delta already knows. `envelope_board_change` reports whether any id the
previous board held is missing from this one — and reports `true`
unconditionally when it gives up and returns no delta at all, which is the case
where nothing is known.

⚠ The induction, and it is the whole of why the skip is exact: every id
inserted into the store belongs to the board being asked about, and the store
and the stored board move together under the store's own lock, so after a sweep
the store holds only ids of that board. If the next ask removes nothing, every
id the store holds is still on the board and a sweep would find nothing to
drop. That argument deliberately does not care *which* board the previous ask
was about — which matters, because a speculative clone draws new unit ids from
the same `next_id` as the board it was cloned from, so two branches can mint
the same id for different units. The branch that goes away takes its ids with
it, that is a removal, and a removal is a sweep.
`a_removal_still_clears_the_per_enemy_store` pins it.

### 4. FNV-1a is defined a byte at a time, and this is not a hash of bytes

The three envelope fingerprints mixed each `u64` field eight rounds at a time.
`attack_envelope_fingerprint` runs once per ask over every unit on the board —
**13,118,014 units a game, seven fields each, 734.6 M rounds of
xor-and-multiply to answer "is this the same board"**. The mix is now the one
`vision_key` uses in `src/game.rs`, a round per field: **91.8 M**. The
belligerence and city fingerprints, which the board diff pays once per ask,
take the same 8→1.

Nothing reads the number. It is compared for equality with the previous ask's
and discarded, so the only property that matters is that different boards keep
giving different values; the field set and its order are untouched, which is
what the argument for what the key *covers* rests on.

### What the counter refused

Two changes to `can_survive_by_attacking` were written, measured and dropped.

- **The speculative boards do evict the real one's table, and it costs
  nothing.** Each candidate attack clones the game and asks the clone for its
  envelopes, and `enemy_attack_envelopes` keeps exactly one entry — so the last
  speculative board's table is what the caller's next ask finds in the slot.
  Saving and restoring the entry around the loop (exact: the slot is keyed on a
  fingerprint over everything reach reads, and an entry answers for its own key
  or not at all) moved the game's flood count by **9 in 218,269** and its hit
  count by **one**. 1,714 calls and 1,343 speculative asks a game, and the
  pollution is worth four thousandths of a percent of the floods, because the
  caller is still holding the table it asked for and the next ask is about a
  board that has moved anyway.
- **A guard that never fires is not a saving.** `legal_actions_within` is
  enumerated for the whole seat to keep the handful of actions belonging to one
  unit — 205,768 actions thrown away per game — and all three action kinds it
  filters for are gated on `attacks_left > 0`, so reading that field first is
  an exact early-out. The counter says it fired **zero** times: `retreat_step`
  runs before the unit has attacked. A per-unit action generator would be the
  real fix and it belongs to `Game`, not here.

### What is still on the table here

- **The diff still walks every unit.** `Units` has the machinery to skip it
  outright — `snapshot()` holds the roster `Arc` and `Arc::ptr_eq` against it
  is a sound "nothing changed at all", stronger than any field comparison. It
  is not used here because holding that `Arc` forces the game's next unit write
  to copy the whole roster map, and the ask that would benefit is rare: the
  board key is a *miss* on 68% of asks, and a miss usually means the board did
  change. Worth revisiting for the seat-turn's first ask, where the key misses
  because `turn` or `pid` moved rather than because the board did.
- **⚠ There is no reach bound to pre-check with, and the comment that says
  there is describes a function deleted in #2163.** The doc block above
  `envelope_sensitive_tiles` still opens *"the largest number of tiles an
  enemy's next-turn reach can span … `MIN_STEP_COST` 0.25, which is the
  floor"*; that is the key `envelope_sensitive_tiles` replaced, `MIN_STEP_COST`
  does not exist anywhere in the tree, and `Game::unit_step_cost` ends
  `cost.max(0.0)` — **the floor the engine enforces is zero, and 0.25 is a
  claim about the shipped ruleset's data**. 79.1% of `retreat_step`'s 46,731
  calls a game end at `anything_can_reach` saying no, so a pre-check that could
  skip building the table for those is worth real money — but it would rest on
  a movement floor the engine does not guarantee, and on a radius around the
  unit's own tile, which is the wrong centre for an air unit (`attack_reach`
  centres those on `air_operation_origin`). Both are why #2163 replaced the
  radius with the unit's own flood in the first place.

### Exactness

`tools/speed_ab.py`, two paired 150-turn games at the shape above: **"same game
on every seed"** — the two binaries produce byte-identical reports.
`advanced_v1_plays_the_same_game_it_always_did` passes. The timing half of that
run is not quoted: the host was at load 61 with a sibling simulation on it, and
`docs/speed_ledger.json`'s conditions block is right that a number measured
there is a measurement of the machine.

## 2026-08-27 — the forcing-reply tie-break stopped formatting a `Debug` string it usually never needs

`forcing_reply_penalty_applied` / `forcing_reply_line` (7-14% of the main
thread; see the profiles above) hard-coded its search shape and built a
sort-tie-break `String` eagerly for every candidate reply, whether or not the
sort ever looked at it. Three decision-neutral changes, none touching what
the search decides:

- The extension depth (`2`, at the `forcing_reply_line` call inside
  `forcing_reply_penalty_from_position`) and the move-ordering width
  (`.take(4)`) are now `AdvancedAi::FORCING_REPLY_DEPTH` and
  `FORCING_REPLY_WIDTH`, same values, with the reasoning attached at the
  declaration instead of left implicit at the call site.
- `reply_branches`/`ordered` used to store `format!("{reply:?}")` (or
  `format!("{movement:?} -> {followup:?}")`) as the sort key the moment a
  candidate was built. They now store the raw `Action`(s); the `sort_by`'s
  `then_with` only calls the new `forcing_reply_label` helper — the same two
  `format!` bodies, unmoved — when two candidates already tie on the primary
  `f64` score. `total_cmp`/`String::cmp` semantics are unchanged, so the
  final order cannot move; a unit test
  (`ai::advanced::tests::forcing_reply_lazy_key_tests::lazy_tie_break_matches_eager_key_ordering`)
  sorts one synthetic candidate list (including a three-way tie) both the old
  eager way and the new lazy way and asserts the two orders — and a
  hand-checked expected order — are identical.
- **Measured with a temporary, uncommitted counter** (one `AtomicU64` behind
  `forcing_reply_label`, one at the point a candidate is queued — deleted
  before this shipped): one 150-turn, 6-player, 9-city-state game (seed
  7,320,000, online speed, `AdvancedAi::new()` in every seat) queued **5,913**
  reply candidates — what the old code would have formatted unconditionally
  — and the lazy tie-break actually called `forcing_reply_label` **2,752**
  times, a 53.5% cut in that allocation. (The remaining 2,752 is not noise:
  a large share of candidates score exactly `0.0` — a reply that never
  connects with the victim — so ties are common at that one value, and
  `sort_by`, unlike `sort_by_cached_key`, can re-invoke the comparator on the
  same pair more than once during the sort.)

**Not done, and why:** `forcing_reply_penalty_from_position` clones the
position once per enemy seat (`after.speculative_clone()`) before resetting
that seat's move/attack/strike state for the search. Skipping that clone for
a seat that provably has no reachable reply would be exact, but "provably
no reachable reply" has to reproduce two different distance thresholds
exactly — the direct-attack test inside `forcing_attacks_to` (adjacency for
melee, `attack_range` for ranged, plus the city/encampment strike range) and
the wider `attack_range + 2` mobile-attacker test inside `forcing_reply_line`
itself — kept in lockstep with whichever of those two changes next. That
duplication risk, in a file several other agents are editing concurrently
this session, is not a decision-neutral change I could sign off on in this
pass, so the clone stayed. Clone/`speculative_clone` counts are therefore
unchanged by this entry. Separately, `forcing_reply_penalty` (the tests-only
sibling of `forcing_reply_penalty_applied`) is now compiled under
`#[cfg(test)]`: its callers live in `src/ai/advanced/tests.rs`, so this keeps
their direct regression contract without retaining a release-only
`#[allow(dead_code)]` exception.

Exactness: `tools/speed_ab.py` on 2 games/seed 7,320,000 (6p, 74x46, 9CS,
150t, online) reported *"the two metrics agree, as they must when both arms
play the same game"* — no digest mismatch across either pair. `cargo test
--profile ci --locked advanced_v1_plays_the_same_game_it_always_did` passed.
Per the note above the 2026-08-23 entries, the timing number from that
`speed_ab` run is not quoted here: the host was carrying another CIVVIS
process at the time (load average 43-49), so only the identity result is
load-bearing.

## 2026-08-27 — three copies of the movement flood became one, and the tie-break inside it was the whole risk

`Game::flow_past`, `Game::path_to` and `Game::approach_reach` were three
hand-copied relaxation loops over a `BTreeMap<Pos, f64>` and a re-pushing `Vec`
stack. `flow_past` is 11.0% of the main thread in the 2026-08-23 profile above
and `path_to` sits behind every AI march, so the same loop had been optimized
once and then not twice: the 2026-08-22 and 2026-08-23 hoists landed on
`flow_past`, and `path_to`/`approach_reach` kept asking the ruleset the same
questions per neighbour that `flow_past` had already stopped asking.

`Game::relax_movement` is that loop once. The two differences between the three
callers are parameters:

- **the step test** — a closure: `entry_at(..) != Entry::Blocked` for
  `flow_past` (which optionally reads through units), `can_pass` for the other
  two;
- **what a zone of control does to the arrival** — the `FloodArrival` value
  type. `f64` writes 0, which is the right answer to *can it move on*.
  `(f64, bool)` keeps the movement and marks the tile as one nothing expands
  from, which is the right answer to *can it still strike* — a unit stopped by a
  zone of control keeps its unused movement for the blow.

Parents are reported through a callback, so `path_to` and `approach_reach` get
the flood's own parents and `flow_past` allocates no parent map at all.

### ⚠ The tie-break is the answer, not an implementation detail

The stack is LIFO and re-pushes a tile every time it improves; the neighbour
order is `nbrs`; the improvement test is a strict `>`. Between them they decide
which parent wins a tie and therefore **which of several equally long walks
`path_to` returns**. Two floods can agree on every distance and still hand back
different paths.

A first draft of the kernel got one detail of that wrong, and it is worth
writing down because the identity check did not catch it. `flow_past` and
`path_to` apply the zone-of-control zeroing **before** the improvement test:

```rust
if self.formation_enters_enemy_zoc(uid, n) { new_rem = 0.0; }
if best.get(&n).map(|b| new_rem > *b).unwrap_or(true) { ... }
```

so a second arrival at a tile inside a zone of control compares `0.0 > 0.0`,
fails, and never re-parents the tile. `approach_reach` stores the un-zeroed
movement and compares that instead. The draft compared the pre-ZOC value in all
three. Every distance stayed identical — the stored value is still 0 either way
— and **the 2-seed report-identity check passed**. What would have changed is
`path_to`'s parent for a destination *inside* a zone of control, i.e. the walk
returned for exactly the move an attack is made from. (Only the final tile can
be affected: a tile with zero movement is never expanded from, so it can never
appear as a parent.)

The shipped kernel compares `arrival.remaining()` — each caller's own rule —
and the counters below say how often that branch is taken.

### Two unit-only derivations hoisted out of the per-neighbour body

The direct sequel to the 2026-08-23 entry above, which hoisted the *per-unit*
movement profile into the `QueryMemo` scope. Two more terms did not depend on
the candidate tile and were still being re-derived per neighbour:

- `unit_max_moves_at`'s linked/escort branch — `units[&uid]`,
  `rules.units[kind]` and up to two `unit_shares_escort_movement` calls — is now
  `MovesCap`, decided once per flood, with `capped_moves_at` doing the tile half.
- `formation_enters_enemy_zoc`'s `unit_ignores_zoc` and `is_linked_leader` — a
  `SpecMap` lookup and four string comparisons — are now `ZocTest`, decided once
  per flood, with `enters_enemy_zoc` doing the tile half.

Both public entry points are the hoisted pair applied at one tile, so there is
still one definition of each rule.

### The counter

Per the standing rule of this file, the verdict is a counter, not a clock.
Instrumented over one whole game (seed 7320000, 6p 74x46, 9 city-states, 150 turns online, Continents, `--jobs 1`), counting every flood and every
relaxation the kernel performs:

| | | per flood |
| --- | ---: | ---: |
| floods (`relax_movement` calls) | **232,000** | |
| neighbours examined | 7,621,833 | 32.9 |
| arrivals relaxed | **5,310,220** | 22.9 |
| tiles reached | 2,704,390 | 11.7 |

(counters printed every 1,000 floods, so the totals are the last print and
undercount the tail of the game by under half a percent)

Each arrival used to evaluate `unit_ignores_zoc` and `unit_max_moves_at`'s
unit half; both are now evaluated once per flood. **5,310,220 evaluations of each became 232,000** — a factor of 22.9, and 5.08 M `SpecMap` lookups plus their string comparisons removed per game, twice over. The 11.7 tiles reached per flood also reproduces the 2026-08-23 entry's 13.5 at a different shape, which is the number that entry used to reject the dense frontier.

And the tie-break above, counted directly — relaxations where the pre-ZOC
movement improves on the stored value but the post-ZOC movement does not, i.e.
exactly the comparisons the draft would have decided differently:

| | |
| --- | ---: |
| divergent comparisons in one game | **10,657** |
| as a share of arrivals | 0.20% |

Two tenths of a percent of relaxations, in one 150-turn game, on the tiles a
unit attacks from. Not a hypothetical.

### Rejected again, without re-measuring: a dense frontier

The 2026-08-23 entry above measured a dense `route_scratch`-style frontier for
`flow_past` at **+0.81%** and rejected it, with the counter that explains why:
58.7% of these floods reach 11 tiles or fewer, which is a single `BTreeMap`
node — a flat, cache-resident array with no tree descent to remove — against a
`Vec<f64>` sized to every tile on the map and a sort to rebuild the ordering the
tree supplies for free. The ceiling on the whole idea was computed there at
0.4%.

This change keeps the `BTreeMap`. Folding three copies into one is orthogonal to
the container, and re-litigating a measured null inside a kernel whose
visitation order is load-bearing is the wrong risk to take for an 0.4% ceiling.
The relevant standing rule from that entry — *the payer is an expensive
derivation that is recomputed, not a cheap operation that is frequent* — is also
why the two hoists above are the part of this change that could pay.

### The measurement

`tools/speed_ab.py` hashes each game report, so the exactness claim is the half
worth quoting on a loaded host:

```
seeds 7320000..7320001 (2 games x 1 interleave(s) = 2 pairs),
6p 74x46 9CS 150t online continents, --jobs 1
  load average 101.24 at start, 101.24 peak, 84.57 at end
  — same game on every seed

seeds 7320000..7320003 (4 games x 1 interleave(s) = 4 pairs),
6p 74x46 9CS 150t online continents, --jobs 1
  load average 84.57 at start, 106.84 peak, 106.84 at end
  — same game on every seed
```

Read the identity line, not the timing: the host carried a load average above 90
for the whole window and a dozen agents share it.

## 2026-08-27 — `units_at` copied the occupancy list at 292 call sites for one that reads it

`Game::units_at(pos)` is `self.unit_ids_at(pos).to_vec()` — a fresh heap `Vec<u32>`
on every call, for a value that lives one statement. `Game::unit_ids_at(pos)`
returns the same ids as a `&[u32]` borrowed straight out of the occupancy
map, no allocation, same order. Both have existed since early on; almost every
call site had kept using the allocating one, including the ones inside a
per-neighbour or per-tile loop — `in_enemy_zoc` over six neighbours,
`unit_heal_rate`'s chaplain search over `wdisk(unit.pos, 1)`, every ZoC and
combat-target scan.

A census at the start of this change found 292 call sites across `game.rs`,
`ai.rs`, `ai/advanced.rs`, and their test/submodule files — roughly twice the
number a line-number sample from an earlier commit had suggested, because the
submodule files (`src/ai/advanced/*.rs`, `src/game/*.rs`) hold as many sites
between them as the three hotspot files do.

### Converting 292 sites by hand does not scale; converting them by compiler does

Reasoning about each site's borrow shape individually — does the surviving
code hold the slice across a `&mut self` call, does a closure need one deref
or two — is exactly what the borrow checker already does per site, correctly,
every time. The conversion here was mechanical instead of manual:

1. Rewrite every `.units_at(` to `.unit_ids_at(` in the claimed files (a
   `sed` pass; the function *definition*, `fn units_at`, doesn't match the
   call-site pattern `.units_at(`, so it is untouched).
2. `cargo check --message-format=json`, and revert to `.units_at(` only the
   specific lines a compile error's spans implicate.
3. `cargo fix --broken-code` picks up everything with a machine-applicable
   suggestion — mostly `for id in unit_ids_at(...)` loops where the bound
   name changed from an owned `u32` to a borrowed `&u32` and downstream
   `*id` / `self.units[&id]` needed a deref adjusted to match.
4. Repeat 2–3 until the error set stops shrinking, then hand-fix what neither
   step reaches: `.collect()` into an owned `Vec<u32>` (or a tuple containing
   one) needs `.copied()` or a `*id` inside the constructing closure — cheap,
   because only the *surviving filtered subset* gets copied, not the whole
   occupancy list up front, which is a net win over the pre-change code, not
   a wash; and the borrow-conflict idiom below, which the compiler correctly
   refuses and this change leaves alone.

The one idiom that has to keep allocating: a site that finds a target unit
and then calls `&mut self` methods against it for the rest of the block
(`apply_unit_damage`, `remove_unit`, `record_war_unit_participation`, …) needs
an *owned* id, because a borrowed `&u32` sourced from `self.occ` would still
be live across those mutations. Religious combat resolution and the
encampment-strike defender search are both this shape; both were left on
`units_at`, exactly as the task that produced this change predicted.

### The result, by file

| file | now borrowing (`unit_ids_at`) | still allocating (`units_at`) |
| --- | ---: | ---: |
| `game.rs` | 65 | 11 |
| `ai.rs` | 56 | 0 |
| `ai/advanced.rs` | 34 | 2 |
| `ai/advanced/*.rs` (submodules) | 97 | 1 |
| `game/*.rs` (submodules) | 37 | 2 |
| **total** | **289** | **16** |

The 16 remaining sites are the mutate-while-holding-the-id shape above, plus
one `.collect()` into an owned `Vec` that a caller elsewhere still consumes by
value — converting it would only move the allocation, not remove it.

### The counter

A temporary `AtomicU64` on `units_at` (not committed — a scratch build only),
one 150-turn, 6-player game, seed 7320000, `--width 74 --height 46
--city-states 9 --speed online --map continents`, `--jobs 1`:

| | calls to `units_at` |
| --- | ---: |
| before | **19,731,233** |
| after | **274,822** |

A 71.8x drop — 98.6% of what used to be a fresh heap allocation per call is
now a slice borrow. The 274,822 that remain are the sites this change
correctly left alone.

### Exactness

`tools/speed_ab.py` hashed both arms' reports on seeds 7320000–7320001
(2 games, 6p) — same game on every seed. The two runs that produced the
counter numbers above are the same comparison with the instrumentation left
in: their stdout (turn timer aside) is byte-identical.
`advanced_v1_plays_the_same_game_it_always_did` passes, and the full suite
(`cargo test --profile ci --locked`) is green: 2,586 lib tests plus every
integration and protocol-parity suite, 0 failures.

## 2026-08-27 — the policy review valued the whole empire to price a Great-Scientist card

`AdvancedAi::production_weights` sets `PolicyDeck::Live`, so every deployment
game runs the counterfactual policy deck. `revise_policy_deck` reviews the deck
every turn while a slot stands empty and every `POLICY_REVIEW_EVERY = 8` turns
once it is full, and `policy_card_score` prices each candidate — every card
`available_policies` offers, plus every card already slotted — by running one
**whole-empire `empire_reading` sweep** with that card added or removed.

Today's profile of a culture-win seed puts the chain at **7% of the main
thread**, with `city_yields_inner` at 11% inclusive:

    research_with_government → revise_policy_deck → policy_card_score
        → empire_reading → city_yields → city_yields_inner
                         → item_prod_mult

### What that sweep actually reads

`empire_reading` is five terms, and this is the whole list:

1. `city_yields(cid)` for every city the seat owns;
2. `item_prod_mult(pid, cid, queued)`, the production multiplier toward the item
   that city is building;
3. `observed_yield_adjustments`, a live-bridge correction no card can move;
4. `unit_strength(unit, false)` and `unit_strength(unit, true)` for every unit;
5. `policy_effect(pid, "influence_per_turn")`, plus `unit_gold_maintenance(pid)`
   behind `maintenance_aware_deck`.

Most of the catalogue reaches none of them. `data/policies.json` ships 129 cards
carrying 157 distinct effect keys between them — Great-Person points, envoys,
espionage, tourism, war weariness, loyalty, upgrade and purchase discounts,
grievances — and one sweep asks for a few dozen. For every other card the sweep
recomputes a number the review already had in hand: it had valued the unchanged
empire one line earlier, as `current_reading`.

### The classifier is a trace, not an allow-list

The obvious implementation is a hand-written allow-list of inert effect keys.
It was rejected. Being right about 157 keys means being right about every branch
of `city_yields_inner`, `player_tile_yields`, `item_prod_mult`, `unit_strength`
and the maintenance bill, in a call graph nobody holds in their head — and an
allow-list that is wrong is wrong *silently*, in the direction that changes
decisions. It also goes stale the first time a card or a yield path is added,
with nothing to say so.

`Game::trace_policy_reads` records instead. While its guard is alive, the three
functions that are the only routes from a slotted card to an answer —
`policy_effect`, `policy_effect_for_unit`, `has_policy` — note the effect key or
card name they were asked for. The review opens the trace over the one sweep it
runs anyway, and gets back the exact set of questions that sweep asked this
seat's deck on this board.

The argument the skip rests on is three sentences. A card whose effect keys all
sit outside the recorded set changes no answer the sweep read. The two runs
therefore return the same value at every lookup, take the same branch at every
branch, and ask the same next question. So the second sweep lands on the same
`f64` bits as the first, and running it is a way of finding out something
already known.

Three holes, each closed rather than argued away:

- **A card read by name.** `has_policy(pid, "x")` names a card rather than a
  key, so the trace records card names too and a named card is never inert.
- **Runtime modifier attachments.** `Game::modifier_context` hands the whole
  deck to `ModifierRequirements::matches`, which can gate a modifier on holding
  one named card — by name, not by key. A trace taken on a seat carrying any
  attachment is therefore marked *opaque* and rules nothing inert. It is the
  same seat class `policy_effect`'s own index short-circuit already excludes.
- **Anything reading `players[pid].policies` directly.** `grep` over `src/`
  finds five non-test sites: `has_policy`, `modifier_context`, `policy_effect`,
  `policy_effect_for_unit`, and the mutators (`trim_policies_to_slots`,
  `prune_policies_to_government`, `policies_fit`, `available_policies`,
  `Game::apply`) — none of which the reading calls. That grep is the
  completeness claim, and it is cheap to re-run.

**It can only be wrong slowly.** An unknown card, a key the sweep did ask for,
an attachment, a seat in anarchy: every unclassifiable case answers "not inert"
and pays exactly the sweep it would have paid anyway. No arm of this is fast
and wrong.

### Counted, not clocked

Three `AtomicU64`s on a scratch build — one on `empire_reading`, one on the
skip, one on `city_yields_inner` — plus an env switch that restores the old
behaviour, so **one binary measures both arms of the same game**. Seed 7320000,
6 players, 74×46, 9 city-states, 150 turns, Continents, `--jobs 1`:

| per 150-turn game | before | after | |
| --- | ---: | ---: | ---: |
| policy reviews | 155 | 155 | — |
| `empire_reading` sweeps | 4,665 | **1,317** | **−71.8%** |
| ↳ candidate sweeps (excl. the 155 baseline readings) | 4,510 | 1,162 | −74.2% |
| `city_yields_inner` calls, **all callers, whole game** | 29,927 | **19,623** | **−34.4%** |

**A third of every city-yield derivation in the simulator was the policy review
rediscovering that a Great-Person card is worth nothing.** 10,304 of the 29,927
went to candidate cards that could not move the answer, and the review as a
whole runs 3,348 fewer whole-empire sweeps per game.

### ⚠⚠ The clock is not quoted, and the control is why

Four paired runs were taken today, every one of them reporting *same game on
every seed*. **One of them compares the baseline binary with a byte-for-byte
copy of itself.**

| run | arms | load, start → end | median s/turn | resolves |
| --- | --- | --- | ---: | ---: |
| A | base vs change | 84 → 60 | +11.17% | ±30.06% |
| B | base vs change | 67 → 13 | +14.32% | ±23.22% |
| **C** | **base vs a copy of base — identical machine code** | 32 → 16 | **−13.18%** | ±12.12% |
| D | base vs change | 16 → 9 | +10.14% | ±19.07% |

**Run C is the whole finding.** The same 27,929,584 bytes against themselves
measured −13.18% per completed turn, pooled −15.19%, with an IQR spanning
[−27.33%, −6.05%]. Nothing was changed and a 15% improvement was reported. On a
host shared with ten sibling agents, this instrument cannot resolve anything
smaller than about ±15% today, and A, B and D all sit inside that.

Note the *signs*. `speed_ab` runs baseline then candidate within each pair, so
whichever way the host's load is drifting during a run biases the second arm.
Run C's load fell throughout and it reported the second arm 13% faster; runs A,
B and D each began under heavier contention than they ended. That is a
mechanism, not a mystery, and it is worth remembering that alternating arms
*within* a pair does not remove a drift that is monotone *across* a pair.

**Take a same-binary control whenever a paired reading has to carry weight on a
loaded host.** It costs two more games and it is the difference between a
number and a story. The counter above does not care what else the machine is
doing, and neither does the report digest.

### The identity, three ways

1. `tools/speed_ab.py`, the merge-base binary against the change, on **14
   paired 150-turn games** across runs A, B and D above (seeds 7320000–7320001,
   7320010–7320015, 7320040–7320043), 6p 74×46 9CS online continents:
   **`same game on every seed`**, every run.
2. The counter run: the same scratch binary with the skip on and off produced
   **the same report digest** (`f7b56b14…`) while running 3,348 fewer sweeps.
   Same code, same seed, one switch — the cleanest form of the claim, because
   it holds the compiler constant too.
3. `a_reading_inert_policy_card_moves_the_empire_reading_by_exactly_zero`:
   1,032 verdicts checked against the sweep itself, on `to_bits`.
4. `advanced_v1_plays_the_same_game_it_always_did`, the frozen-identity anchor.


### The test is the implication, card by card

`a_reading_inert_policy_card_moves_the_empire_reading_by_exactly_zero` plays
four majors and six city-states forward 110 turns under the production
controller, then walks **every card in the ruleset on every major seat**: it
asks the classifier, runs the sweep the classifier called unnecessary, and
asserts `to_bits()` equality — not an epsilon, because the skip reuses a number
and anything short of bit equality is a defect. Both sides of the counterfactual
(removal for a card the seat holds, slotting for one it does not) and both
`net_maintenance` arms, **1,032 verdicts** on one board:

| seat | cities / districts / units | inert, no maintenance | inert, with |
| ---: | --- | ---: | ---: |
| 0 | 3 / 1 / 15 | 104 of 129 | 101 |
| 1 | 3 / 1 / 10 | **109** of 129 | 106 |
| 2 | 2 / 3 / 24 | 105 of 129 | 102 |
| 3 | 1 / 2 / 20 | 105 of 129 | 102 |

**113 cards were inert on some seat and 38 were live on some seat**, and the two
sets overlap: the verdict is a property of the *board*, not of the card. A seat
whose capital is queueing a Settler asks `item_prod_mult` for
`settler_production_pct` and a seat queueing a Granary does not, so Colonization
is live on the first and inert on the second. That overlap is asserted, because
a classifier that answered the same on every board would not have needed the
trace.

`conscription` is the boundary case worth remembering, and the existing
maintenance test now pins it from both sides: its whole effect is
`unit_maintenance_discount`, so with the bill unread it is inert and the review
skips it, and under `maintenance_aware_deck` the same sweep asks for that key
and the same card is live. **The classifier describes the sweep, not the card.**

### What was not done: memoizing city yields across candidates

The other half of the idea was to memoize per-city yields across candidate
cards. `empire_reading` already opens a `query_memo` scope per call, so the
yields are shared *within* one sweep; sharing them *between* sweeps needs a key
on the yield-relevant policy subset, which is the classification above — and
once a card is classified inert there is no second sweep left to memoize. What
remains is a *per-city* trace: a card that can only reach cities with a Campus
leaves every other city's yields untouched, so a sweep that still has to run
could skip most of its cities. That is the next step here, and it needs the same
lockstep argument at city granularity.

## 2026-08-27 — 44 of the board's fields belong to the host, and no search branch has ever written one

The 2026-08-26 entry above found `Vec::clone ← Game::clone` and
`Vec::clone ← speculative_clone` inside the unnamed third of the profile,
**2.19% of the busiest thread between them** — and that is only the `Vec` half
of what a whole-board copy costs. `Game` has 139 fields. **82 of them are a
`BTreeMap`, `BTreeSet` or `Vec`**, and each one was deep-copied, tree node by
tree node, on every clone; there are 40 `speculative_clone` call sites and the
board is cloned outright in hundreds more places.

**45 of those 82 fields are not the simulator's state at all.** They are the
live bridge's import of what Civilization VI told this seat: `observed_*` (25),
`host_*` (10), `blocked_*` (10). Every write of all 45 was enumerated — `x =`,
`.x.insert(`, `.x.clear(`, `.x.entry(`, `.x.extend(`, `&mut g.x`,
`mem::take(&mut g.x)` — and every one lands in one of three places:
`src/mirror.rs`'s host-state steps, `Game`'s own mirror setters
(`replace_host_menus`, `replace_blocked_production`,
`replace_blocked_purchases`, `replace_host_competitions`,
`clear_mirror_cities`, `mirror_remove_city`), or a test fixture building the
board a live import would have produced. **Not one is written by `Game::apply`,
`begin_turn`, `do_end_turn`, or by anything reachable from `BasicAi` or
`AdvancedAi`.** A search branch reads them and never touches them.

44 of the 45 now hold an `Arc`, so cloning one is a refcount increment. Where a
write does happen it goes through `Arc::make_mut` — copy-on-write, so the
semantics are the same even if some future caller writes to a board it shares —
or rebuilds and `Arc::new`s in the mirror setters. Reads deref and did not
change. `GameSer`, the struct `Game` serializes through, was left holding the
plain collections, so no `Arc` reaches the wire and the JSON a save or `/state`
carries is byte-for-byte what it was;
`arc_shared_host_imports_keep_the_save_format_they_had` asserts that from
outside, including that the refusal sets the save format has always omitted are
still omitted.

### The counter, and the thing it says that a clock would have hidden

A scratch zero-sized field whose `Clone` impl bumps an `AtomicU64` counts every
derived `Game::clone`, `speculative_clone` included. One 150-turn game, seed
7320000, at the screen's shape (6 players, 74x46, 9 city-states, `online`,
`continents`), `ci` profile:

| | |
| --- | ---: |
| whole-`Game` clones in the game | **111,458** |
| collections each clone no longer walks | 44 |
| `size_of::<Game>()` after | 3,456 B |
| the 44 fields' own bytes, before → after | 1,064 B → 352 B |
| struct memcpy removed, per clone | **712 B** |
| struct memcpy removed, over the game | ~79 MB |
| **entries those 44 fields held at turn 150** | **0** |

That last row is the finding, and it is the one no A/B could have told us.
**In a game the simulator plays by itself, all 44 fields are empty on every
turn** — nothing but the live bridge ever fills them — so the deep copy this
removes is, in the benchmark, 44 branches on an empty root and 712 bytes of
`memcpy`, repeated 111,458 times. The tree-walking half of the saving is
entirely a *live-bridge* saving, and that is where it is large: `host_observed`
alone is every plot the seat has revealed, `host_buildable` and
`host_purchasable` are a menu row per item per city, and
`host_district_sites` / `host_wonder_sites` / `host_district_plots` are
`BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>`. A mirrored board carries
thousands of entries there and cloned all of them per search branch. There is
no recorded host state in the tree to put a number on that, so this entry does
not invent one.

### What was left, and why

- **`observed_climate`**, the 45th, stays a plain `Option<ObservedClimate>`:
  seven `Option<f64>`/`Option<i64>` and not one heap allocation, so an `Arc`
  would add a pointer chase to a 112-byte memcpy rather than remove one.
- **`occ: BTreeMap<Pos, Vec<u32>>` and `city_by_pos: BTreeMap<Pos, u32>`** were
  considered and rejected. They are derived indexes that the simulation itself
  rewrites — every unit step, every founding, every capture — so they are
  written on the search path by definition. `Arc::make_mut` would deep-copy the
  whole index on a branch's first move and charge the `Arc` on top of that:
  strictly worse than the copy it replaces.

### Exactness

`tools/speed_ab.py`, two paired 150-turn games at the shape above, run three
times — twice against the merge-base and once against the `origin/main` this
branch merged: **"same game on every seed"** every time, byte-identical
reports. `advanced_v1_plays_the_same_game_it_always_did` passes; `mirror` is
224 tests green.

The timing half is not quoted, and here is why in one line: the same two-pair
comparison read **-11.23%** at load 27, **+1.59% (resolves ±1.66%)** at load
4.5, and **-13.40% (resolves ±0.63%)** at load 13 — three runs of the same
question, and one of them is the wrong sign. Two pairs do not resolve a change
of this size on a host shared with a dozen agents, which is the whole reason
the evidence above is a counter.

⚠ **`rustfmt --edition 2021 src/game.rs` reformats every `src/game/*.rs`
submodule too** — 41 files, 1,677 lines here, none of them yours. `game.rs`
declares those modules and rustfmt follows `mod`. The narrower trap beside the
known `cargo fmt -- <file>` one; check `git status`, not just the file you
named. Since 2026-08-27 the sweep reaches two more of them: the `city helpers`
and `action layer` sections of the single `impl Game` were carved into
`src/game/city.rs` and `src/game/actions.rs`, leaving `game.rs` itself at
about 35k lines of its former 53k.

## 2026-08-27 — movement loops stop measuring edges they just enumerated

The 2026-08-26 opportunity list measured `Sphere::distance` at 3.31% of
running self time and its ring `binary_search` at 1.61%. The generic movement
gate was one of those callers: `Game::entry_at` rejected `wdist(from, pos) !=
1` even when a flood or route loop had just obtained `pos` from `nbrs(from)`.
The predicate is necessary for a direct, arbitrary-coordinate `Move` request;
it is not work a loop needs to repeat for each of its already-adjacent
candidates.

`entry_at` therefore remains the general gate, with its exact distance guard.
Its rule body lives in a private `entry_at_neighbor` helper, used only by loops
whose destination comes directly from `Game::nbrs`: the shared
`relax_movement` kernel behind `flow_past`, `path_to`, and `approach_reach`;
`reach_steps`; the pass-through probe; and the first-edge gates in all three
route finders. The future-route terrain gate has the same private, neighbor-only
form. No public or arbitrary-coordinate caller lost its guard.

The existing movement counter makes the lower bound concrete: one 150-turn
deployment-shaped game reached **7,621,833** neighbor examinations in
`relax_movement` alone. Every one that reaches the gate now skips an exact
world-distance lookup; the route and per-step callers above are additional
savings not included in that flood counter.

### The precondition is tested on both world shapes

`neighbor_fast_path_matches_the_generic_entry_gate_on_both_world_shapes`
enumerates every `nbrs` edge of a wrapped cylinder and a Planet globe. It
asserts `wdist(from, to) == 1` for every edge, then compares the generic and
neighbor entry, stop, and crossing gates on every one. That catches the only
new assumption at the wrap seam and at the globe's pentagons, rather than
assuming ordinary hex-coordinate arithmetic describes either shape.

The focused 16-test movement suite, the frozen `advanced_v1` identity anchor,
and the complete local `cargo test --profile ci --locked` suite passed (2,611
library tests, 44 ignored, plus every binary, integration, protocol, and doc
target). A fresh 2-game 6-player, 74×46, 9-city-state, Online Continents soak
reached turns 212 and 243 without a failure.

### The local clock is deliberately not a speed claim

Two independent, two-pair `tools/speed_ab.py` windows at 6 players, 74×46, 9
city-states, 150 turns, Online Continents each reported **same game on every
seed**. Their clocks point in opposite directions because the host's load did,
and neither window resolves a change this small:

| seeds | load, start → end | median / resolution | pooled |
| --- | ---: | ---: | ---: |
| 7,320,200–201 | 22.81 → 11.73 | −4.45% / ±12.84% | −5.18% |
| 7,320,210–211 | 9.27 → 29.29 | +25.78% / ±18.71% | +23.76% |

The equal report hashes are load-bearing; the opposite timing signs are not.

## 2026-09-03 — clone topology, indexed movement, and allocation-free geometry

The current-main profile still put the simulator's speculative-action path under
the microscope: `Game::clone`, movement floods, attack envelopes, visibility
disks, and the persistent worker pool were all paying for data that was either
immutable topology or immediately consumed. This pass kept the public answers
and tie-breaking rules intact while moving the transport underneath them.

### The changes

- `TileGrid` now shares its immutable offset-to-tile slot table across clones,
  and `Cities` shares its B-tree until a mutable city operation actually
  detaches it. This removes the map-sized slot copy and the city-roster walk
  from the common speculative clone; writes retain copy-on-write semantics.
- `WorldMap` builds and shares topology adjacency once. It also retains the
  neighbor tile indices beside the public position form, so dense movement and
  route floods stay in tile-vector space instead of resolving every edge back
  through the position index. The cache checks both topology and the slot
  allocation before use, so public tile-grid replacement still takes the old
  safe path.
- `RouteScratch` now owns reusable dense movement scores, stop bits, touched
  slots, and frontiers. The movement API still returns its historical sorted
  `BTreeMap`, and its strict-improvement/LIFO order is unchanged; only the
  inner relaxation avoids a tree operation per candidate. A compact-vector
  return experiment was measured and reverted: it fell to 259 turns/sec on the
  small benchmark versus the 281–284 turns/sec baseline.
- A worker publishes its completed `WorkPool` results as one batch rather than
  taking the result-channel path once per candidate. Index validation,
  deterministic result placement, and panic/drain behavior remain unchanged.
- Globe and flat-map disks now have an internal visitor form. Attack envelopes,
  visibility rays, and immediate city-state sight folds consume disks without
  allocating a temporary `Vec`; the owned sorted `disk` API remains available
  to callers that retain the answer. Adjacent globe distances also answer from
  the six-entry topology row before the general ring search.

### Evidence

The developed 6-player, 74×46, 9-city-state, Online Continents rollout is a
useful end-turn probe, but it is not a paired benchmark: this machine runs other
agents and a live spectator. The previously recorded current-main medians were
28.4 µs for `clone`, 26.6 µs for speculative clone, 145.1 µs for clone + move,
2,833.9 µs for clone + end turn, 26.3 µs for no-fog clone + move, and 879.1 µs
for no-fog clone + end. The final release probe reported 13.6, 13.2, 87.1,
1,993.7, 16.7, and 763.1 µs respectively. Treat those as directional local
evidence, not a resolved percentage claim.

The standard release benchmark reported **291 turns/sec** for 16 games,
100 turns, one job, and **776 turns/sec** for 32 games, 100 turns, eight jobs.
The earlier current-main serial recordings were 281–284 turns/sec. A fresh
150-turn deterministic simulation produced the same winner and complete report
as the baseline; its only diff was the wall-clock line (`20.254s` versus
`19.550s`).

The final macOS sample still identifies the honest next frontier: advanced AI
turn evaluation dominates, with attack reach around 14.4% inclusive, movement
floods around 10.3%, visibility around 6–7%, `Sphere::distance` about 6.4%
self-time, and allocator/libc primitives about 16.8% of running samples.
`Sphere::disk` is down to about 1.1% self-time after the visitor path. The
remaining AI decision logic is shared with active strategy work, so this task
does not rewrite it under another agent's ownership claim.

The full locked suite passed after the implementation: **2,960 library tests
passed, 46 ignored**, plus 14 main-binary tests, 143 order-channel tests, 17
integration tests, 4 protocol-parity tests, and four ignored documentation
tests. The focused movement, routing, world-disk, Sphere, and persistent-pool
tests also passed. No generated profile or benchmark output is part of the
checkout.

### The first CI gate saw no measurable regression

GitHub's required five-pair deployment gate, against base `49722445`, also
reported **same game on every seed**: −0.24% median per completed turn, ±1.61%
resolution, −0.39% pooled (600 turns per arm), at load 4.77 → 1.03. That is
inside its 1% noise floor and comfortably inside the +8% regression budget:
the honest conclusion is no measurable change in the runner, not a speed
claim. The gate will run again after this branch's current-main integration;
that final result is the merge guard.

## 2026-09-10 — the allocator is the one entry on the profile that needs no attribution

The 2026-09-03 pass above closes by naming the frontier and not acting on it:
"allocator/libc primitives about 16.8% of running samples." The 2026-09-09
profile puts the same roll-up at **16.84%**, and its largest single named leaf
is macOS's own `_xzm_free` at 3.66% self. Nothing in this tree had ever set a
`#[global_allocator]`; every binary allocated through the platform.

### Why this is not the class of change the profile retires

"Where this profile stops being actionable" is the strongest argument in this
document and it is correct: **33.32% of samples sit behind linker-folded
frames**, re-running with `--parents` over the whole set of libc leaves
attributes only **1.34%**, and the day's record is that of six paired changes
the two that paid were the ones whose loop could be named exactly. A change
aimed at a leaf share is "a guess dressed as a measurement."

⭐ **The allocator is exempt from that objection, and it is the only entry that
is.** The objection is about attribution — you cannot fix `_xzm_free` because
you cannot see who calls it. Replacing the allocator does not need to see who
calls it, because it changes no caller. The 33.32% of folded frames allocate
through the new implementation exactly as the named 66.68% do.

This is also why the entry could sit at the top of every profile for months
without being acted on: it reads as a leaf, and this document had correctly
taught its readers to distrust leaves.

### The change

One line in `src/lib.rs`, not twelve in the binaries. `#[global_allocator]` is
chosen by the final artifact, so declaring it per binary means twelve chances
for the next `[[bin]]` to be added without it and quietly measure the platform
allocator while this section says otherwise — the "discover, never list" failure
in `AGENTS.md`, in its compiled form. Setting a global allocator in a library
overrides the choice of whoever links it; nobody links this one, which the crate
docs state in their first sentence.

⚠ **Both halves are gated to native, and both are needed.** `mimalloc` vendors
a C library with no wasm32 target, while `.github/workflows/tests.yml` runs
`cargo check --lib --locked --target wasm32-unknown-unknown`. A `cfg`-ed out
`static` alone still leaves an unbuildable crate in that target's dependency
graph, so the dependency itself is declared under
`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`. Verified locally:
the check passes and `mimalloc` does not appear in its compile list.

### Evidence — two disjoint blocks, 42 pairs, every one the same game

`tools/speed_ab.py` at the gate shape (6p, 74×46, 9 city-states, 120 turns,
Online Continents, `--jobs 1`), three interleaves per seed:

| block | seeds | pairs | median per turn | pooled | resolves | range |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| first | 900001–900006 | 18 | **−3.91%** | −5.11% | ±2.81% | −15.40% … +8.22% |
| confirm | 910001–910008 | 24 | **−6.89%** | −7.65% | ±1.48% | −14.86% … −0.13% |

Pooled over both: 542.52s → 506.70s of user CPU across 5,040 completed turns
per arm, **−6.60% per completed turn**.

⭐ **All 42 pairs reported "same game on every seed."** `speed_ab.py` strips the
timing line and hashes each report, so this is the claim that matters twice
over: the swap is *overhead* and not a behaviour change wearing a timing
costume, and the per-seed determinism the crate docs promise survives an
allocator with an entirely different address layout.

⚠ **The two blocks differ by 3 points and the honest range is −4% to −7%, not a
point estimate.** They are not equally good measurements. The first block ran on
a rising host (load 4.95 → 10.30 peak, because the benchmark is itself the load)
and its IQR is 8.04pp with readings on both sides of zero; the second ran on a
falling host (10.07 → 6.35), resolves twice as tightly, and has no positive
reading in 24 pairs. Quote the range, or quote the confirm block and say which
it is.

### ⭐ The CI runner reads it nearly twice as large — −11.68%

`speed.yml`'s own paired gate is a third measurement, on hardware nobody in this
session chose, against the base commit (run `34560777465`):

    -11.68% per completed turn (median of 5 pairs) -- same game on every seed
    spread: IQR 2.57pp over [-14.66%, -10.17%]; this run resolves +/-1.70%
    pooled -11.92%; load average 4.50 at start, 4.50 peak, 1.02 at end
    within the +8.00% budget, per completed turn

Every one of its 5 pairs lands between −10.17% and −14.66%. Counting it with the
two local blocks, that is **47 paired games across two machine classes, every
single one reporting "same game on every seed."**

⚠ **Quote the machine with the number.** This host reads −4% to −7%; the runner
reads −11.7%. The gap is not noise — the runner's pairs do not overlap this
host's at all — so there is no single figure for "the speedup," and a future
reader comparing a ledger row to one of these must know which machine produced
it. `docs/speed_ledger.json` already records the runner at 2.57× this host's
cost per turn, so the two are not measuring the same computer in any respect.

⭐ **That reading matters on its own terms, not merely as confirmation.** CI
`cargo-test` is roughly 11 minutes per run at about 40 pull requests a day, and
it is the second-ranked operational cost on this project's perf list. A
simulator that costs 11.7% less per turn on the runner pays there as well as in
screen throughput, and unlike the screen, nobody has to schedule it.

### What this buys, and why it was worth a task

Nothing about the agent is stronger. The screen is what gets stronger: seats per
hour is the binding constraint on every gene question this project currently
cannot answer — resolving a realistic effect at Emperor needs tens of thousands
of seats per arm against the ~300 a 200-game screen buys — and this is 5–7% more
of them per hour, permanently, on every machine, for one line that no future
change has to remember.

### Not attempted here: profile-guided optimization

The other untried compute-side lever. It is deliberately a separate question:
PGO needs a training corpus and a two-stage build, which is an operational
commitment to the release path rather than a dependency line, and `lto = "thin"`
with `codegen-units = 1` has already taken some of what it would find. This task
stays single-purpose.

## 2026-11-21 — the browser build gets an allocator of its own

The 2026-09-10 entry replaced the platform allocator in every native binary
and left the browser build where it was: mimalloc has no wasm32 target, so
the module a visitor runs still allocated through the target's `dlmalloc`. A
profile of 140 debugger turns on published build `145fabd` (`node --cpu-prof`,
names from the `civvis-wasm-symbols` artifact) put **5.5%** of all samples in
its `malloc` and `free` alone, the two largest leaves in the profile.

### The change

`src/pools.rs`, the global allocator on wasm32 only (`lib.rs`). A block of up
to 2 KB aligned to 16 or less comes off a free list kept for its size, rounded
up to 16 bytes, and goes back onto it: one pop, one push. Lists are fed from
256 KB slabs of `dlmalloc`; a pooled block is never handed back, only reused
for its size. Larger blocks are `dlmalloc`'s as before. It keeps no lock and
is `Sync` only on wasm32 without threads, the one build that uses it.

### Evidence

Production modules built by `wasm-qualify` for main `d06dbf7` (run
44874688296) and for the change on top of it (`f8b2292`, run 44874664476),
each driven in node for 100 debugger turns of a six-seat game, alternating,
twice a seed. Instructions retired are the whole process, V8's compiling
included, which is the same work in both arms:

| seed | world at turn 100 | instructions, main | with pools | | engine memory |
| ---: | --- | ---: | ---: | ---: | --- |
| 7 | the same (`dd7eb097bcd3`) | 217.2 G, 217.3 G | 206.2 G, 206.6 G | **−5.0%** | 214 MB to 217 MB |
| 8 | the same (`e007e93bde46`) | 219.3 G, 219.1 G | 208.6 G, 209.2 G | **−4.8%** | 217 MB to 220 MB |

The same game on both seeds, as the native allocator change found: nothing
in the engine reads an address. A run repeats to 0.3%, so the difference is
sixteen times the noise. Wall time on the host that measured it (load 25)
moved the same way and is not quoted. Memory grows by the slabs' slack, 3 MB.

A small module that does nothing but allocate (maps of strings, vectors that
grow, clones) ran in 550 ms where it took 835 ms, with the same checksum.

## 2026-11-21 — a globe's local rings are flooded over a table

Every engine builds its globe once, in the first new game it makes: on the
site that is every page load. A profile of that first game in the published
browser build (six seats, Continents, node) put a quarter of it in
`sphere::build`, and nearly all of that in the local rings: one flood per
tile out to six steps, each keeping what it had seen in a `HashMap` of its
own (SipHash, some seven hundred probes a tile, and the map's growth) and
then sorting the 127 tiles it reached by position.

Storage order is ascending position order, so a ring sorted by storage index
is the same ring. The flood now marks a table indexed by tile, shared by
every flood of the build and blank again when each hands it back, and sorts
plain integers. The position rings are read off the index rings instead of
the other way round. The lattice weld, which asks its map 27 questions a
point and never walks it, takes `FastMap`.

### Evidence

Production modules built by `wasm-qualify` for main `f7cc0c3` (run
44884406184) and the change on top of it (`a0bf262`, run 44884403419), each
making one new game in a fresh node process, alternating, three times:

| | main | with the change | |
| --- | ---: | ---: | ---: |
| instructions retired, whole process | 18.28 G, 18.25 G, 18.28 G | 16.37 G, 16.39 G, 16.43 G | **−10.3%** |
| the first `POST /new`, as the engine is timed | 465, 425, 423 ms | 308, 316, 334 ms | about −110 ms |

The state the new game answers with is the same in both (seeds 7, 8 and 11),
and so is every seat's score thirty debugger turns on. The process figure
includes V8 compiling the module, the same work in both arms; a process that
only instantiates it retires 0.82 G. On a synthetic 5,060-tile hex grid the
old flood took 32 ms natively and the new one 4 ms, with the same rings.

### Measured and left

- `mapgen::starts::region_center` is the other quarter of a first new game
  and 43% of each later one (about 65 of 155 ms): 48 floods a call, and a
  pass of the region division asks for every region's centre. One flood for
  all 48 sources, a bit a source, gives the same sums and was slower (1.67 ms
  against 0.64 ms for a 637-tile region): the sources are spread over the
  region, so nearly every tile is on some source's front at every step, and a
  region about 40 across takes as many steps as there are sources to share.
  Answered another way on 2026-12-23, in the next section.

## 2026-12-23 — a region's centre is read from bearings, and proved with one search

The middle of a region is the tile with the least weighted distance to 48
sample tiles. The six-seat Continents world the site opens on asks for one
some eighty times, and each asked for 48 searches of a third of the globe:
36 of the 110 ms a first world took to make in the browser build's profile.

The globe already kept exact distances from its twelve pentagons, as the
pathfinder's estimate: two tiles are at least as far apart as any of those
distances differ, and on one face of the solid exactly as far as the largest
difference. Over the 239 regions of three opening worlds that floor was the
distance for 99.5% of the pairs. So every tile of a region gets the sum of its
floors, the lowest is measured with one real search, and the next only while
its floor is under the best sum found. That took 1.2 searches a region on
average, 7 at most, and the answer is proved, not guessed. Opposite pentagons
say the same thing twice (what is nearer one is farther from the other), so a
tile keeps six distances, side by side, and the pathfinder's estimate reads
those in place of twelve far-apart rows.

Two smaller things in the same first world: laying the lattice down asked 27
hash lookups for every point, though two rhombi can only meet on an edge; and
each tile's ring of 127 was sorted, where a bitmap read off gives the order.

### Evidence

Browser modules built by `beta/publish.sh` with the site's compiler (no
`wasm-opt`), before and after, each making the opening world as the first
request of a fresh node process, alternating, six seeds:

| | before | after | middle of the pairs |
| --- | ---: | ---: | ---: |
| the first `POST /new`, 30 pairs | 270 ms | 226 ms | **−18.1%** |
| a later `POST /new` | 102 ms | 64 ms | **−41.0%** |
| instructions retired, whole process | 9.0 G | 7.7 G | −13.0% |
| the first `POST /new` on this host's slow cores, 18 pairs | 399 ms | 374 ms | **−15.5%** |

Every world is the same, on the globe, the tetrahedron and the flat map, and
so are three whole games to turn 165, which cost 0.6% fewer instructions.

## 2026-11-21 — the browser build makes the world it is asked for, once

A profile cannot show a thing done three times over as anything but a larger
number. Reading the route did: in the browser build `POST /new` let
`start_new_game` build the session and then threw it away for a second one
built from the same setup (`reseat_browser_session_from_host`, left from
when a desktop page's seats came from its host). Every new game generated
its world twice. And a visit whose link names a world (the AI Debugger, every
Play link) asks for that world before anything else, so the engine first made
the stock opening world, which nobody looked at.

The second session also lost what the first had been given: the rivals
`start_new_game` seats from `rival_strategy`. Choosing who to play against
in the setup panel did nothing in this build.

`POST /new` now plays the session `start_new_game` leaves, and when nothing
has asked for the opening world yet it makes the asked-for world in its
place (`Session::first_game_asked_for`, which leaves every refusal to a
session opened the old way).

### Evidence

Production modules from `wasm-qualify` for main `f3bc188` (run 44893545556),
with the one build (`804c780`, run 44893543389) and with the opening world
skipped as well (`bd34e40`, run 44893772407). One `POST /new` (six seats,
Continents, played) as the first request of a fresh node process,
alternating, three times:

| | main | made once | and no opening world | |
| --- | ---: | ---: | ---: | ---: |
| instructions retired, whole process | 16.48 G, 16.49 G, 16.50 G | 15.19 G, 15.17 G, 15.21 G | 13.47 G, 13.48 G, 13.51 G | **−18.2%** |
| that `POST /new`, as the engine is timed | 325, 395, 380 ms | 325, 324, 314 ms | 236, 239, 204 ms | about −130 ms |
| a later `POST /new` | 145 ms | 79 ms | | |

The new game's state is the same in all three, and so is every seat's score
thirty debugger turns on, whether the game is asked for first or after the
opening world has been read. With `rival_strategy: "wheels"` those scores
were the house fleet's on main and are another game's now. An unknown rival
and an unforced request are refused as before, with the opening world behind
the answer.

With the rivals seated, 80 lean debugger turns of that game take 5.8 s
against the house fleet, 4.6 s against `stock`, 3.1 s against `oldguard` and
2.9 s against `wheels`: a search that only needs the seat's own line can buy
its rollouts at half price.

## 2026-11-21 — the policy ledger reads the empire once per sub-deck that can differ

`/policy-effects` prices each slotted card as its share of what the deck is
worth, averaged over every order the cards could be slotted in. That needs
the empire read under every sub-deck: 2^n readings, 512 at nine cards. In
the browser build, six seats, seed 7, it was 23 ms at turn 70, 69 ms at turn
130 and 450 to 700 ms at turn 150 with nine cards, and the page asks for it
after every step or jump that stands on screen.

Each reading is now taken under a policy-read trace
(`Game::trace_policy_reads`), which records every question the sweep asked
the deck. A card that answers none of them cannot move that reading, slotted
or not, bit for bit (`PolicyReadSet::card_is_inert`, the property the policy
scorer already plays by), and the sweep then asks the same questions again.
So every sub-deck that differs from a read one only in such cards has its
reading already, and is not read. A late deck holds cards for what the
empire is not doing at the moment: a unit class nobody is training, spies,
upgrades, tile purchases.

A traced reading costs about a fifth more than a plain one, so a deck whose
every card the bare empire already asks about is read plainly, as before,
and so is a seat carrying a runtime modifier attachment, which no trace can
speak for.

### Evidence

Production modules from `wasm-qualify` for `bd34e40` (run 44893772407) and
the change (`81727aa`, run 44904484019), one game each in node, the request
timed three times at each stop and the middle one kept; seed 7 run twice.
The host was at load 22 to 28, so the times are ranges:

| seed | turn, cards | before | after | the answer |
| ---: | --- | ---: | ---: | --- |
| 7 | 70, six | 18 to 23 ms | 9 ms | the same |
| 7 | 110, six | 29 to 48 ms | 38 to 42 ms | the same |
| 7 | 130, six | 69 to 82 ms | 31 to 43 ms | the same |
| 7 | 150, nine | 447 to 702 ms | 92 to 153 ms | the same |
| 7 | 160, eleven (shares in deck order) | 12 to 19 ms | 13 to 17 ms | the same |
| 8 | 100, 125, 150, six | 14, 15, 14 ms | 13, 4, 5 ms | the same |
| 11 | 100, 125, 150, six | 14, 21, 30 ms | 5, 12, 32 ms | the same |

"The same" is the whole answer, byte for byte, at all thirteen stops, and
the games reached the same scores. Where the time did not move, every card
was one the bare empire asks about.

## 2026-12-23 — a turn's document is written by its own writer, and tiles are marked by what can differ

In the browser every turn ends as a document of about 350 KB, and writing it
was about 3% of the engine's time. `serde_json` looks each byte of each
string up in a table of what needs escaping and works each float's shortest
text out from its bits. Here nearly every string needs no escaping and nearly
every float has one decimal or none.

- `obs::frame_text` writes the same text. It asks whether a string is plain
  eight bytes at a time, writes a float of one decimal from its digits, and
  hands whatever is not so plain to `serde_json`. Its tests compare 400,000
  numbers and every character that needs escaping, at each place of a word.
- `obs::tile_mark` tells which tiles changed by a hash of each. It hashed the
  names of the tile's fields too, 3,242 times a turn, though marks are only
  compared between documents of one type. It now hashes the values, and that
  a value is null or skipped.

### Evidence

Production modules from `wasm-qualify` for `f8915d9b73` (run 51350813901) and
the change (`d34839b421`, run 51350807820), a game of 165 turns in node, both
engines at once so that the machine's load falls on both. Seeds 5150, 8 and
11, five games each:

| | time | the last turns | cycles | instructions |
| --- | ---: | ---: | ---: | ---: |
| the change, 15 pairs | -1.2% to -2.0% | -0.4% to -2.5% | -0.4% to -1.5% | -0.2% to -0.4% |
| the old engine against itself, 6 pairs | -0.1% to +0.3% | -0.1% to +0.5% | -0.2% to +0.5% | -0.1% to +0.1% |

Faster in 15 pairs of 15, and every pair played the same game. A native build
does not use the writer: only the browser writes this document every turn.

## 2026-12-23 — what a city can buy is priced once for its menu

Every order a player gives is answered with the state, and the state lists
every legal action. Late in a game a fifth of the engine's time for that
answer went on what the player's cities could buy: `push_city_purchase_actions`
asked for the price of each unit, at each of three sizes, in each of two
currencies, and each asking worked out again what the empire has unlocked,
what the city is discounted and whether it can build the unit at all.

The agents' purchase menu (`legal_purchase_actions`) has long worked those out
once for the empire and once for the city. The list is taken from it now, and
the producible items are put between its blocks as before, so the actions and
their order are the same.

### Evidence

Production modules from `wasm-qualify` for `f240977ecc` (run 51498538549) and
the change (`92e6d03d04`, run 51498524532), both holding the same saved game in
one node process on the 4 GB Windows laptop, asked turn about, 60 pairs each:

| the answer to an order | before | after | pair by pair |
| --- | ---: | ---: | ---: |
| turn 51 | 17.1 ms | 14.2 ms | -20% |
| turn 76 | 19.8 ms | 16.2 ms | -24% |
| turn 101 | 26.6 ms | 24.3 ms | -13% |
| turn 126 | 23.5 ms | 18.9 ms | -19% |
| turn 101, the old engine against itself | 25.5 ms | 25.5 ms | -1% |

The two engines gave the same 114 answers to the same orders and ends of turn
from the saves of turns 76 and 126, and wrote the same games at the end.
`city_menu_tests` keeps the old way and compares the two lists over boards of a
played game: as played, with everything researched, with formations, a religion,
a golden theocracy, governors who open districts, refused items, a host's own
menu and all of it together, each poor, comfortable and rich.

## 2026-12-24 — cheap questions first in three planning steps

Three steps of a major's turn worked out something dear and then threw it away
because a cheap check said no.

- `air_surge_open` asked whether a city of ours is threatened, which weighs
  every enemy in sight against every city, before it asked whether Advanced
  Flight is anywhere near. It asks that last now.
- `silent_counters` worked out which rival the denial layer had chosen, and our
  own best clock, before it looked whether any rival was urgent. It ranks the
  rivals first and stops there when none is.
- `queue_card_signature` listed every policy card on offer and then compared
  each card's effects by name with the eighteen that only help production. The
  policy catalog marks those cards once for a rule set, and
  `available_queue_cards` leaves the others out before their dearer checks.

Every check is a pure reading of the board, so the order does not change an
answer. One thing can differ, in a late game: the note why no launcher war names
a racer with two space projects landed is written once less a pass, because
`silent_counters` no longer always asks. The denial step after it still writes it.

### Evidence

`site-bench`, instructions retired, against `main` at `69d4149472`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 12 seeds | -0.52% | -0.46% to -0.70% | yes |
| flat, 6 players, 100 turns, 6 seeds | -0.11% | -0.04% to -0.31% | yes |

## 2026-12-24 — two whole tables read for a handful of rows

- `emergency_defender_price` priced and sorted every land unit in the rules,
  later eras included, and then asked every city about each from the dearest
  down. It drops what the empire has not unlocked or has outgrown first: no
  city can build those.
- `advanced_great_people` copied the class name of every Great Person into a
  sorted set, on every pass, to learn the nine classes. The rules hold that list
  already (`great_people_by_kind`, in the same order), and the legal-action list
  reads it. The score sprint reads it now as well.

### Evidence

`site-bench`, instructions retired, against `main` at `d5ef9ed8bc`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -0.73% | -0.68% to -0.93% | yes |
| flat, 6 players, 100 turns, 4 seeds | -1.18% | -1.00% to -1.48% | yes |

`the_defender_price_is_the_one_a_search_of_every_unit_finds` keeps the old
search and compares the two after each technology and civic in the rules.

## 2026-12-24 — a Trade Route's search queues each tile once a step

A route's way pays by its water and Railroads (#9718) and is refilled at
Trading Posts (#9704), so the search for the cities a Trader reaches carries
more with it. The kept answers go whenever a city is founded, and a game of 100
turns on the globe searches about 830 times. The two rules together with the
others merged that hour had made `site-bench` 2.5% dearer.

- Each Trader queued a copy of itself for every tile next to it, those it had
  come past included, and the queue was sorted before most were passed over. A
  tile is marked when a Trader is queued for it now, and the next one needs more
  tiles left: they are taken best first, so it has nothing else to offer.
- The player's Trading Posts are a bit on the tile, not a list to look through
  at every step.
- `trade_route_destinations` lists the cities open to a route from one origin and
  looks up once what the player's Traders can do. The loops over every city use
  it. A refusal nobody reads is no longer written out as a string.

### Evidence

`site-bench`, instructions retired, against `main` at `dde916abda`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -1.47% | -1.22% to -2.53% | yes |
| flat, 6 players, 100 turns, 4 seeds | -0.39% | -0.30% to -0.48% | yes |

`the_search_finds_what_following_every_trader_finds` keeps the plain search and
compares the two on random boards with water, canals, Railroads, portals and
Trading Posts.

## 2026-12-25 — the page's map skips land that has not changed

Every frame described and hashed all 3,242 tiles of the globe to find the few
that changed. Most of them belong to nobody, and nothing happens on them for
whole ages.

What such a tile's document says comes from the tile, the six around it and a
few facts of the whole world: the rules, the era, and which resources somebody
can see. `src/obs/still_ground.rs` keeps the last frame's marks and asks the
map's own write log what was opened since. A tile keeps its mark when neither it
nor a neighbour was opened, none of them is owned, and there is no fallout,
planned district or Tourism on it. Any other tile is described as before.

### Evidence

`site-bench`, instructions retired, against `main` at `4bbbf44b13`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -2.48% | -2.19% to -2.81% | yes |
| flat, no frames drawn (`simulate`), 4 seeds | +0.07% | -0.02% to +0.11% | yes |

A build with debug assertions describes every kept tile as well and stops at the
first mark that differs. Three games of 160 turns (seeds 7, 12 and 21) ran
through, and so does every test that draws a spectator's frame.

### Where the processor waits

Instruments' CPU Counters on the published browser engine (seed 7, 100 turns,
main thread) give the share of its capacity:

| useful work | waiting for data | waiting for code | wrong guesses |
| ---: | ---: | ---: | ---: |
| 24% | 22% | 38% | 16% |

Of the 38%, 28 are misses of the instruction cache. They are spread over the
whole turn, and V8's switches for inlining, loop unrolling, tiering and stack
checks move nothing beyond noise. So there is no one place to arrange better:
work that is not done is what saves time, and code that runs once a turn costs
more than its instructions say.

## 2026-12-25 — the standings' clocks add up each empire's income once a frame

The victory clocks beside the standings are worked out for every seat, and each
seat's Culture road reads the income of every rival, from two forecasts. Cities
answer that once a frame (`Game::query_memo`); what an empire earns beside its
cities was derived again each time, about 70 times a frame with six seats.
`player_yield_extras` is kept in the same scope now.

The Science road asks what research is still owed at each of up to five stages,
each stage a few technologies more than the last. `ResearchOwed` reads the
seat's costs once and grows by goal, where every stage had started afresh.

### Evidence

`site-bench`, instructions retired, against `main` at `cf435bc937`:

| boards | change | pair by pair | same games and frames |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -0.94% | -0.83% to -1.02% | yes |

## 2026-12-25 — shelter is looked for nearby on the globe, sites only for a Settler

Two answers of the basic AI, which also plays the city-states and Barbarians:

- A wounded unit whose side has no city looks for shelter within twelve steps.
  On a flat map it asks only which enemies reach that far (#8171). On a globe
  it still asked what every enemy in the world reaches, although `ReachRuler`
  has measured globes since. Both use the near question now.
- The city step asked for a practical settle site before it looked for a
  Settler, on foot or in a queue, that would use one. City-states never have
  one and asked every turn.

### Evidence

`site-bench` on globes and `simulate` on flat maps, instructions retired,
against `main` at `a7d65f61ab`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -0.71% | -0.56% to -0.90% | yes |
| flat, 100 turns, 4 seeds | -0.24% | -0.17% to -0.36% | yes |

Counted alone on the globe: settle sites -0.30%, shelter -0.41%. Two more were
tried and left out for saving under 0.3%: a distance check before a storm's
forecast (-0.08%) and asking for a free district slot before the empire's Faith
income (-0.03%: the cities' yields are only worked out later instead).

## 2026-12-25 — a Trade Route's search ends where no city is left within range

The search follows a Trader until its range is spent, 15 tiles by land and 30
by water, and most of the last steps lead to no city at all. The fewest steps
from each tile to a city are kept beside the ground now and change only with
the cities. A Trader with less left than that is let go: it would find
nothing, and nor would any it kept from the tile, which has less still.

Stopping as soon as every city within the straight line was found as well
saved nothing more: some city is nearly always near and out of reach.

### Evidence

Instructions retired, three rounds on globes and two on flat maps, against
`main` at `79ed369e3e`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 12 seeds | -0.37% | -0.13% to -0.59% | yes |
| flat, 100 turns, 4 seeds | -0.31% | -0.27% to -0.33% | yes |

## 2026-12-25 — a view names the tiles that changed

About thirty caches ask the tile grid which tiles were written since they last
looked, and read only those again. A player's view is built by patching the
last one, a few tiles at a time. When a patch revealed ground, which most do,
it was logged as a write to the whole map, and every one of those caches began
again, about 1,400 times in a hundred turns.

`WorldMap::patch_tiles` logs the tiles that did change: the patched ones and
the unknown ones whose guess (`assumed_traversable`, `assumed_navigable`) came
out different. A patch is still a history of its own, as a whole-map write is:
the log says where something was written, never what, and two views can patch
the same tiles with different ground. Past 256 tiles, where most readers give
up, it stays a whole-map write. Naming up to 900 saved nothing more.

About 145 whole-map writes a game are left, one for each view built from
nothing.

### Evidence

Instructions retired, against `main` at `928d965fb5`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -2.62% | -2.28% to -2.82% | yes |
| flat, 100 turns, 4 seeds | +0.01% | -0.15% to +0.15% | yes |

Four globe games with all 25 `CIVVIS_*_AUDIT` switches on found no stale
answer. With one patched tile in five left out of the log on purpose, all four
stopped at the first comparison.

## 2026-12-25 — a walk over a globe's disk hands out the tile

Callers that walk a disk usually want the tiles on it. On a flat map they
compute a tile's index as they go; on a globe they were handed positions and
looked each one up again. The globe keeps its rings by cell number as well,
and a globe's cells carry the same numbers as the grid's tiles while none is
missing. `WorldMap::for_each_disk_tile` hands out index, position and distance
from there.

Whether a tile is missing is told once, when the map is built. Two readers
asked `is_complete_dense`, which is never true of a globe, whose grid leaves
corners empty by design: the check before a view is patched looked up every
tile on the map again, and the kept border sight was dropped at every change
of terrain. Both ask `is_whole` now.

| part (globe, 8 seeds, one round) | change |
| --- | ---: |
| `is_whole` in both places | -0.32% |
| loyalty around each city, nine tiles out | -0.32% |
| tiles near a city, for Settler sites | -0.21% |
| land around a Scout's goal | -0.10% |

Left as they were, for saving nothing: sight lines, dropping kept site values
around a changed tile, and shelter for a wounded unit. Up to three tiles out
the walk by position is shorter and is still taken.

Another idea that cost more than it saved: a view rebuilt from nothing, after
a city changed hands or a resource was revealed, could keep the last view's
history and name the tiles that differ. +0.46% on eight globes: the caches do
better starting over there.

### Evidence

Instructions retired, two rounds, against `main` at `9ad056dee6`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -0.88% | -0.81% to -0.96% | yes |
| flat, 100 turns, 4 seeds | +0.01% | -0.05% to +0.14% | yes |

## 2026-12-25 — a state is found in the write log by halves

A cache that holds something of several players' maps asks each of them whether
the map at hand came from it. Most did not, and to say so the log of up to
1,024 writes was read from end to end: some 67,000 times in a hundred turns on
a globe. The states in a log ascend, so `single_writes_since_state` halves its
way to the answer.

Tried beside it and left out: patching the mask of tiles next to a Natural
Wonder where it is rebuilt (870 times a game). All of it is about 0.1%.

### Evidence

Instructions retired, against `main` at `d80b743222`:

| boards | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| globe, 100 turns, 8 seeds | -0.39% | -0.32% to -0.75% | yes |
| flat, 100 turns, 4 seeds, two rounds | -0.37% | -0.27% to -0.45% | yes |

## 2026-12-26 — a seat's bundles are found by name, not by text

Every question about what a seat's attached bundles add (`policy_effect`,
`has_ability`, a unit's or a city's modifiers) reads the seat's
`attached_modifiers` and finds each bundle in `rules.modifiers`. The set held
the bundles' names as text, so each lookup hashed the name and compared it:
some forty bytes, for every bundle, on every question.

Most seats carry no bundle and never get there, which is why no entry above
met it: none of the three boards `tools/speed_ab.py` times seats a rival with
bundles. A Deity screen does. Each of the five rivals of a `--rival-mod` field
carries the mod's AI rules as bundles, and a profile of 72 whole games of
`rhai-5-live-whole` (`main` at `60e8eb80d9`, `sample`, eight threads) had
`SpecMap<ModifierSpec>::get::<&String>` first of every function at 9.0% of the
samples, and 22% under the walk over a seat's bundles.

The set holds interned names now, and a lookup is one read of an array
(`get_interned`). A name sorts by its text and is saved as its text, so the
order the bundles are added in and a saved game are what they were:
`a_seats_bundles_are_kept_added_and_saved_in_the_order_of_their_text` has
three bundles whose sum depends on the order, met last name first.

### Evidence

Whole Deity games against five RHAI rivals (the arguments of
`deity_gene_screen.py --profile rhai-5-live-whole`), one game a process on one
thread, the two builds by turns on the same seed, user time of the process,
against `main` at `400640a8c4`:

| games | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| 12 whole Deity games, 250 turns | -8.5% | -16.5% to +0.9% | yes |

All twelve together took 158.7 s before and 146.3 s after.

### What is left there

A profile of the new build has a quarter of the samples still under the same
questions, asked of each bundle's own table of effects by text:
`effects.contains_key` for `policy_effect` (5%) and a range search for the
`grant_ability:` keys behind `has_ability`, most of it from
`strike_reach_reading` (10%) and `modifier_grants_ability` (6%). Rules are
never changed in place (`Rules::edit` makes new ones), so what a bundle
carries can be worked out once for a set of rules. The next entry does.

## 2026-12-26 — the rules know what each of their bundles names

With the entry above in, a quarter of the samples of a whole Deity game were
still under one question: does a bundle this seat carries name this effect?
(`attachments_carry`, and its sibling for a family of keys.) It is asked
behind nearly every effect lookup of a seat that carries bundles, and the
answer is nearly always no. Each bundle answered from its own `effects`, a
search of sorted strings, and a Deity rival of a `--rival-mod` field carries
six. `modifier_grants_ability`, which is behind `has_ability`, was 12% of the
samples by itself.

`Rules::bundle_index` works the answer out once for a set of rules: every
effect some bundle names, a row of bits for each bundle, and the families each
has a key of. An effect no bundle names ends at the first read, an array read
where the caller holds a `Name`; the seat's own bundles are then asked a bit
each.

`modifiers` is the one table that is replaced in the middle of a game (a World
Congress resolution installs a bundle), which is why nothing indexed it
before. Replacing it is an edit, and `Rules::edit` leaves rules that have no
index yet: `a_seat_is_asked_about_its_own_bundles_of_its_own_rules` gives a
copy of a game another table and asks the copy and the first game.

### Evidence

Whole Deity games as in the entry above, against that entry
(`f7951d6be7`):

| games | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| 12 whole Deity games, 250 turns | -14.5% | -23.6% to -2.6% | yes |

All twelve together took 145.9 s before and 125.5 s after. With the entry
above that is 158.7 s to 125.5 s, a fifth less.

Both entries against `main` before either (`400640a8c4`), on 36 other whole
Deity games:

| games | change | pair by pair | same games |
| --- | ---: | ---: | --- |
| 36 whole Deity games, 250 turns | -21.5% | -30.2% to -12.5% | yes |

`tools/compare_games.py` draws no game whose rivals carry bundles, so its
hundred games say nothing of either entry: these games are the proof that
play is what it was.

A profile of the result has these questions at 2% of the samples
(`modifier_grants_ability`), and nothing above 5%.

## 2026-12-26 — a bundle that says nothing of units costs a unit nothing

Several short ways through the engine were open only to a seat that carries no
bundle at all. Every rival of a `--rival-mod` field carries six, and not one of
those names a unit's sight, shores, rivers, hills or woods: they are discounts,
stockpiles and one permission for siege units that is asked of the seat. So
five of the six major seats of a whole Deity game took the long way each time:

- `player_has_unit_effect_modifiers` said yes for any bundle, so a rival's sight
  was put together unit by unit on every look, past the union and the stamp
  that are kept for a seat whose units see as their kind does;
- `unit_modifier_effect` worked out what the unit is and does, then found no
  bundle that asked;
- `player_modifier_effect_in_collections` looked in each bundle's own table by
  text;
- `card_effects` asked for its effects one at a time instead of adding up the
  cards once;
- `modifier_grants_ability` asked all six bundles whether they grant any
  ability, whichever one was meant (`BundleIndex::ability` now looks for that
  one among the three the shipped bundles grant).

Each now asks the index of the entry above whether a bundle of the seat names
the effect, and takes the long way only then.

### A kept view that was not dropped

The new test for this failed on an old fault. `attach_modifier_to_player` and
`detach_modifier_from_player` dropped two of the three things kept of a seat's
sight and left the third, the stamps its finished view is found by. A seat
given a bundle with two more tiles of sight went on seeing 37 tiles until one
of its units moved. Both now go through `forget_kept_sight`, which drops all
three. No game that was played is touched: a screen hands its bundles out
before the first turn.

### Evidence

`tools/speed_ab.py --workload deity`, against the commit this branch left
`main` at (`6da9da2eeb`):

| games | instructions | game by game | time a turn | same games |
| --- | ---: | ---: | ---: | --- |
| 6 whole Deity games, seeds from 951000400 | -9.4% | -9.9% to -8.0% | -4.6% (±2.0) | yes |
| 6 whole Deity games, seeds from 951000406 | -10.0% | -11.0% to -7.4% | -4.6% (±3.1) | yes |

A third of that is the ability question: before it was asked about one ability,
the same twelve games read -6.4% and -6.7%.

`tools/compare_games.py` played 100 random games on both, one in ten of them
against this field: 1,040,854 lines, 0 differ.

## 2026-12-26 — one reading for a pass over the cities, one budget a siege

Two answers of a whole Deity game were worked out again where nothing had
changed since the last time.

- `follow_live_yields` pulls the field's rivals toward the yields live ones
  make, once a world turn, and asks every rival city what it makes. Each city
  opened a `QueryMemo` of its own, so what it reads of its empire (the
  luxuries, the Amenities, the shares in per cent) was worked out once a city.
  The pass now opens one for all of them, as `public_science_and_culture` does,
  and shuts it before the factors are written.
- `assess_siege` asked whether the damage budget was ready, which works the
  budget out, and on the next line worked out the same budget for its own use.
  Each one draws a firing post for every gun of the train. It is now worked out
  once and asked whether it is ready (`conversion_siege_budget_is_ready`).

### Evidence

`tools/speed_ab.py --workload deity`, against the commit this branch left
`main` at (`fffa19fd3c`):

| games | instructions | game by game | time a turn | same games |
| --- | ---: | ---: | ---: | --- |
| 6 whole Deity games, seeds from 951000400 | -2.3% | -2.7% to -1.9% | -1.9% (±3.4) | yes |
| 6 whole Deity games, seeds from 951000406 | -2.4% | -3.8% to -2.0% | -1.5% (±3.8) | yes |

The time is inside what the runs can tell apart; the count is the measure.
`tools/compare_games.py` played 100 random games on both: 1,040,952 lines, 0
differ.

### What is not left there

A private build counted, by the asker, every question for a city's yields that
no memo was open for. With the first change in, six whole games spend 0.37
seconds in all of them together, about half a per cent. The rest of what city
yields cost (an eighth of a game) is asked under a memo already, so another
memo buys nothing.

## 2026-12-26 — a build for playing test games, without the gate's debug assertions

Test games on one's own machine are played with `--profile ci`, because
`--release` takes three to four times as long to build and wins that back only
past about 2,000 games. `ci` is also the build the gate tests, so it keeps the
debug assertions on. What they cost a game had not been measured: the 2026-12-22
section on how the tournament binary is built tried a profile, `panic=abort` and
the machine's own instructions, not this.

`--profile games` is `ci` with `debug-assertions = false` and nothing else.
Both built at `d533802daf`, `tools/speed_ab.py --workload deity`:

| games | instructions | game by game | time a turn | same games |
| --- | ---: | ---: | ---: | --- |
| 6 whole Deity games, seeds from 951000400 | -8.7% | -9.4% to -8.2% | -6.9% (±5.5) | yes |
| 6 whole Deity games, seeds from 951000406 | -8.9% | -9.1% to -8.3% | -12.7% (±7.6) | yes |

`tools/compare_games.py` played 100 random games on both: 983,391 lines, 0 differ.

It costs nothing to build. The two were built at the same time, three jobs each,
so that other load fell on both: 324 s against 335 s for `ci` from nothing, and
141 s against 140 s after an edit to one file.

`ci` stays the build for the first games of a new rule, for the proof that a
change plays the same games, and for a replay of one that went wrong: there a
broken assertion should stop the game. Hosted games are built with `--release`
and never had them.

## 2026-12-27: a sweep of sight over a globe reads its lines in one pass

A unit's sight of two or three tiles on a globe asked for each sight line by
itself: the target's number, the row of the tile it looks from, a search in
that row. The lines of one tile lie side by side in that row, so a sweep walks
it once now (`Sphere::visit_short_sight`), and it asks how high a target
stands only when something on the way rises above the observer. **-0.90%** of
instructions over 150 turns of `civvis site-bench` (-1.05% to -0.86% on six
seeds) and -0.49% on the gate's shape on a globe. Flat maps have no such
lines and cost the same. Every game the same.

⚠ `--workload deity` plays flat maps and read 0.00% for this change. Count a
change to the globe with `--workload site` or `--shape planet`.

Built beside it and dropped: keeping the Trade Routes that lie far from a
changed tile (#10248). It saved 0.05% on flat maps, 0.13% on the site's world
and 0.30% on the gate's shape on a globe, for two hundred lines.

## 2026-12-31: late turns, what paid in two days and what did not

Turns 110 to 170 of four games, counted by callgrind on both sides of each change.
Every change plays the same games: recorded decisions, and whole random games on
flat maps and on the globe, line for line.

| Change | Instructions |
| --- | ---: |
| a Trader's routes are looked for when the seat asks about them (#13356) | -2.34% |
| what holds for a whole empire, tour or review is read once (#13388) | -1.81% |
| a seat asks only for what it uses (#13384) | -1.75% |
| a city's rates are kept until its land pays something else, a view takes all but the routes (#13455) | -1.66% |
| a rival's kept numbers outlive a deal, an ally's cards and a missionary (#13311) | -1.43% |
| dear questions are asked only where the answer is read (#13247) | -1.60% |
| a card that pays Amenities reads again only the cities whose mood it moves (#13240) | -1.1% |
| six small savings that look something up once (#13323) | -1.09% |
| a raider's reach on a globe, an army's strength, Faith's list, units in sight (#13375) | -1.06% |
| a Trader is bought in the cheapest safe city, a route shows its own way (#13363) | -1.01% |
| whom a seat is at war with is kept, a short culture is measured only where a city could mend it (#13516) | -0.92% |
| which cities a regional building reaches is measured once (#13289) | -0.61% |
| the ground that cities rule out for another is drawn once, a search checks its kept values once (#13499) | -0.60% |
| a Settler near home and a soldier after a civilian ask the cheap question first (#13238) | -0.56% |
| whether a land road exists is asked of the kept land areas first (#13245) | -0.54% |
| ground without a way out is searched once, a unit's two strengths come from one question (#13433) | -0.53% |
| what an empire's government and Wonders give is asked once (#13273) | -0.53% |
| an empire's Luxuries and the plots that may pay Amenities are kept with its land (#13472) | -0.50% |
| a view changes in place when a city is founded or captured (#13228) | -0.5% |
| rules by name, deals copied when one changes, two rounds of prices nobody needs (#13502) | -0.48% |
| demand for Power reads only the buildings that need some (#13235) | -0.47% |
| what a city's citizens can work is kept until its ground changes (#13412) | -0.44% |
| a gun's way to its post is searched toward the post (#13224) | -0.43% |
| war first, saved work, kept tables: three small questions (#13300) | -0.40% |
| whether two seats are at war is read from a row of bits (#13515) | -0.31% |
| a step asks for a unit's full Movement only where it could matter (#13490) | -0.30% |
| what a turn has seen is written down from new ground alone (#13404) | -0.30% |

A shared sort that compares through one indirect call instead of three (#13298) shows
only in WebAssembly: 1.27% to 0.70% of a late turn in the browser.

### Where they were

- A condition on the whole world that turned a fast path off: one open deal, one
  ally, one Emergency anywhere.
- A dear question asked before the cheap one that settles it.
- The stamp of a kept answer that holds more than the answer reads.
- Work that does not change inside a loop, done again for each item.
- An answer prepared for every item though few are asked about: a Trader's routes
  from every city, a price for every policy card. Keep the board the question was
  about (a copy costs about 30,000 instructions, and one copy of every city if the
  real board's cities change while it is held) and answer from it when asked.
- An answer kept for the one seat asked about last. Two that are asked about in turn
  throw each other's away: of 940,000 rows of wars, 159,000 were needed.
- A whole family of actions listed to use one kind of them.
- A row of numbers copied where a pointer to it was meant: `let mut row = match ...
  { Some(kept) => Cow::Borrowed(kept), ... }` moves the whole `Cow`, as large as
  the row, out of the variable again.

⚠ A `Game` is about 7,700 bytes. Past 8,192 the C library copies with `rep movsb`,
which callgrind counts byte by byte: a field that takes the struct over that line
looks like a loss of its own. Keep new tables behind a pointer.

### Counted and left out

The first two were built and played the same; the others were only counted.

- Regional buildings in each city's stamp instead of the empire's (#13319): +0.09%,
  and +1.13% with what holds at a turn's start taken over. Filling the rates a view
  lends costs about 190,000 instructions each time, and it was filled more often.
- A far mountain keeps what a view knows of its rivals (#13314): +0.02%. All the
  times a view forgets its rivals come to 0.4% at most, before the check.
- Skipping a policy card's second reading where only Housing or Amenities move:
  about 6,000 of 26,000 come out the same, and proving which costs the reading.
- What stands around a district, kept and compared with the ground before each use
  (#13399): -0.08%. The six neighbours were counted 418,017 times instead of
  1,029,370, but finding and comparing a kept answer costs about 700 instructions,
  nearly what the count costs.
- Whole roads kept for any board where the ground, the rules and the unit are the same:
  4,102 of 58,739 searches, but only 4% of the tiles looked at. Searches that find
  nothing look at 12% of them, and closed ground is what is kept now (#13433).
- A rival's kept numbers on a view, city by city (#13470): +0.13%, of which 0.23% is the
  copy of a `Game` that grew past 8,192 bytes. A rival's city on a view lists its center
  alone, so working it out costs about 9,000 instructions and checking it 4,000. With
  it, 2 of 120 random games played with the checks on met a stale number, and without
  it none more than before; four checked late games had not shown it.
- A civilization's tourists counted once for all who ask (#13484): -0.01%.
- What a seat's units see together, kept across changes of far ground (#13486): -0.07%.
  It saved 0.24% and spent 0.23% on telling whether a sight still holds.
- The readings a review of policy cards starts from, taken only when a card is first
  priced: of 757 late reviews, one prices none.

⚠ A kept answer that is compared before each use pays only if it is dear and seldom
thrown out. The list of tiles a city can work (#13412) cost 0.46% at first and saves
0.44% now, with the same tiles kept. A seat's view has a `Rules` object of its own, so
one list for view and board was thrown out by each in turn. And what an owner has learned
differs between them, though it seldom changes what a tile pays: compare what is paid.

⚠ How often a kept answer is thrown out for one reason is not what that reason costs.
Most cities thrown out by an ally's rank change for another reason too: sparing 16% of
them spared 0.5% of the calls. Count a change first and prove its play after: the first
two above were proven the same before the count closed them.
