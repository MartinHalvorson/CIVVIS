# Settler travel and expansion

_2026-12-30 · Six players on Continents at Online speed_

## What was asked

[Herson's third opening tip](https://www.youtube.com/watch?v=vXffi_LvKh4&t=332s)
is to settle a good nearby site before spending extra turns walking to a
slightly better one. Online speed shortens build times while movement
still costs whole turns. The [indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate his example. A longer walk can still make sense for a
particularly valuable site.

Does a price on walking time help in addition to the existing search
near home? What does the search itself buy? And when the Settler cannot
find a route, does the capital keep paying to send another?

## How it was measured

### Recorded games

Start with the 40 Deity recordings in the [luxury study](2026-12-30-luxury-requests-and-first-copies.md)
and add December 30's 072744Z and 150352Z at ledger `0c164db3`.
Read the settings and treatments from each game. Take the first
nonterminal state of each turn through turn 105. Follow our Settlers
first seen by turn 80 with at least one city already founded. Match
the unit identifier to a verified `FOUND_CITY` order. Count elapsed
turns from first sight. Treat a position sequence A, B, A on three
consecutive turns as a return if A and B differ. A return can be a
sensible retreat.

Measure spacing only when exactly one new city appears between the
first state of the founding turn and the next. Use wrapped hex distance
to the nearest city we already held. A unit with no verified founding
in the observation window may still found later.

### Simulated games

At `52ec1c3e0e`, run `tools/deity_gene_screen.py run --mode paired --hosted`
with `--genes settle-sooner,settler-founds-close-to-home`, `--games 150`,
`--confirm-blocks 2` and `--block-stride 100000`. The baseline includes
the near-home search and omits the additional walking price. Change
only one rule per comparison.

- `settle-sooner` charges for estimated turns to walk to a site during
  ordinary site selection. An affordable first step that still permits
  founding the capital that turn can escape that charge.
- `settler-founds-close-to-home` tries a reachable site within five
  tiles of an existing city and prices distance to the Settler. It can
  also keep a nearby target. Its search precedes ordinary site selection.

| Profile | Baseline | First seed of each block | Delay before local search |
| --- | --- | --- | ---: |
| Mixed, [`rhai-5-live-whole`](https://civvis.ai/github/actions/runs/52785786993) | `live` | 1960100000, 1960200000 | 4 turns |
| Assisted Science, [`rhai-5-live-science`](https://civvis.ai/github/actions/runs/52786536765) | `live-science` | 1960400000, 1960500000 | 0 turns |
| Unassisted Science, [`deity-no-diplo`](https://civvis.ai/github/actions/runs/52790046001) | `live-science` | 1960700000, 1960800000 | 4 turns |

The mixed and unassisted profiles pass `--assigned-lanes-stay`. Like
a live seat, they wait `standard_duration(6)`. The Online duration
factor is 66 percent, rounded up to four turns. The source comment
says three. For the assisted profile, `settler-turns-home-at-once`
starts the search on the first turn. This difference matters for how
often the ordinary site scorer gets a say.

All games use 74 by 46 maps, five rivals, nine city-states and a
250-turn limit. The first two profiles use the RHAI field. Assisted Science gives the
measured player Emperor bonuses. The third uses `--target-mix science`
against the calibrated Firaxis field without bonuses to the measured
player. Both Science profiles turn off Diplomatic victory. The profiles
differ in more than one respect. Compare within each.

After the assisted result, [test timing directly](https://civvis.ai/github/actions/runs/52801106283)
on two fresh blocks
at `8e9112400f`, starting at 1961000000 and 1961100000. Keep the same
assisted settings and baseline genome. Toggle `settler-turns-home-at-once`
alone to compare four turns with zero. Separately repeat the comparison
with no near-home search. The two contrasts share a baseline within
each profile. The two builds differ elsewhere, so keep the repeat
separate from the first test.

## What it measured

### First sightings and founding

Of 250 Settlers, 226 had verified founding orders in the window. The
median elapsed time among those 226 was six turns. Of 217 with a
single new city to measure, 202 settled within five tiles. Across
all 250, 44 returned to a tile in the next two turns at least once.

The near-home rule was active in 19 of the 42 games. Of 97 Settlers
in these games, 86 had verified founding orders, 83 within five tiles.
All 39 first seen while we held one or two cities founded. The median was four turns.
Twelve other games had the walking price and eleven had neither.
None combined the rules. Builds, starts and opponents differ across
those groups, so the recordings cannot price the effect of either rule.

### A second Settler with nowhere to go

Ottawa in `civvis-t12-20261228T020543Z` held three cities. The
recorded host verified another Settler order on turn 55. The first
Settler had stood in Ottawa since turn 44. The second arrived on
turn 61. Both were still in the empire on turn 105. The first
founded on 107. The second was still present on turn 171.

In a replay the first Settler reported no reachable site on turns
44 through 55. A city checks whether a plausible site exists. The
Settler also tries to get there. The ordinary governor consults
the Settler's recent failure. The early production rule missed it.

[The production fix](https://civvis.ai/github/pull/13030) makes the
early rule check for a recent failed search by a Settler of ours
before claiming another queue from three cities onward. A long trip
alone does not block the order. The record expires after seven turns
unless the search fails again. It leaves the calibrated rivals alone.
All 42 games had the three relevant rules active, `early-settler-floor`,
`settler-never-idles` and `settler-brake-counts-the-wanderer-2`.

Compare `civvis_orders` from `55d9f511b7` and the same source plus the
fix. Replay the 148 games of the earlier study and the two newer games
with `--serve --fresh-board --explain`, retaining memory within each
recording. Use each game's assigned lane and the build's live rules.
Through turn 60 the order lists differed in seven of 18,920 frames,
all in Ottawa's game. Four games reported a stranded Settler. Only
this one also started another through the early production rule during
the hold.

Through turn 55, the only change in 124 frames was Ottawa's order.
At population six and housing six it chose the Granary (32 Production,
three turns) over the extra Settler (100 Production, seven turns).
The same change occurred with explanations off. Later frames replay
the original board, which still contains the Settler order, so their
differences cannot tell us when the Granary would have finished.

Repeat the 124 frames twelve times per build without explanations,
alternating which ran first. Check identical orders within each build.
The mean of 100 times the paired log ratio from `time -l` was
−0.024 ± 0.021 for retired instructions and +1.68 ± 1.05 for cycles.
These timings are for a single opening on a shared machine.

The simulated games below vary site selection. They do not test this
production fix. Track new starts after a failed search and the next
five eligible cases in live play. A rare queue change would take
many more games to resolve its effect on Deity wins.

### Wins on matched maps

Each row reads off → on. **Search** turns on the nearby-site search.
**Price** adds the extra walking charge with the search already on.
**Immediate** starts the search on the first turn instead of waiting
four. The repeat uses the assisted Science profile.

Check seed, seat, civilization, starting land, difficulty, target,
build and the exact change in active rules for every pair. Count
a win by any enabled victory. Gains and losses are maps on which
the measured seat switched outcome. Report percentage points, the
2.5th and 97.5th percentiles of 20,000 paired resamples within blocks
and the exact two-sided test on discordant pairs.
