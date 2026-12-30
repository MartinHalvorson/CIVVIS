# Settler travel and expansion

_2026-12-30 · Six players on Continents at Online speed_

Searching nearby first earned 35 more assisted Science wins on 300
maps and 21 more on a fresh set of 300. A separate charge for walking
time reduced wins by 21 on the first set. The best time to start the
search in live play remains an open question.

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
250-turn limit. The first two profiles use the RHAI field. Assisted
Science gives the measured player Emperor bonuses. The third uses `--target-mix science`
against the calibrated Firaxis field without bonuses to the measured
player. Both Science profiles turn off Diplomatic victory. The profiles
differ in more than one respect. Compare within each.

After the assisted result, [test timing directly](https://civvis.ai/github/actions/runs/52801106283)
on two fresh blocks at `8e9112400f`, starting at 1961000000 and 1961100000. Keep the same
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
All 39 Settlers first seen while we held one or two cities went on
to found a city. Their median time to found was four turns.
Twelve other games had the walking price and eleven had neither.
None combined the rules. Builds, starts and opponents differ across
those groups, so the recordings cannot isolate the effect of either rule.

### A second Settler with nowhere to go

In `civvis-t12-20261228T020543Z` our empire held three cities.
The host verified another Settler order in Ottawa on turn 55. The first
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

The later Deity Religion game `civvis-t12-20261230T171755Z` at ledger
`ab55f1b3` used the merged revision `e6c396b644` with all three rules.
It ended in defeat. In a separate check, the two builds returned the
same orders on all 119 frames through turn 60. Neither reported a
stranded Settler during the opening. This confirms use of the build
without giving a live comparison of the changed decision.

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

There are 3,600 games on 1,200 distinct seeds. Each seed contributes
two comparisons sharing one game, giving 2,400 pairs. All wins in
both Science profiles and the repeat were Science victories.

| Profile | Rule | Wins, first 150 | Wins, next 150 | Gains / losses | Change, pp | 95% interval | Exact p |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed | Search | 77 → 69 | 67 → 67 | 34 / 42 | −2.67 | −8.3 to +3.0 | 0.4222 |
| Mixed | Price | 69 → 74 | 67 → 61 | 48 / 49 | −0.33 | −7.0 to +6.0 | 1.0000 |
| Assisted | Search | 65 → 88 | 62 → 74 | 55 / 20 | +11.67 | +6.3 to +17.3 | <0.0001 |
| Assisted | Price | 88 → 78 | 74 → 63 | 26 / 47 | −7.00 | −12.7 to −1.7 | 0.0186 |
| Unassisted | Search | 10 → 10 | 14 → 24 | 23 / 13 | +3.33 | −0.7 to +7.3 | 0.1325 |
| Unassisted | Price | 10 → 10 | 24 → 17 | 19 / 26 | −2.33 | −6.7 to +2.0 | 0.3713 |
| Repeat | Search | 75 → 84 | 66 → 78 | 49 / 28 | +7.00 | +1.3 to +12.7 | 0.0220 |
| Repeat | Immediate | 81 → 84 | 77 → 78 | 38 / 34 | +1.33 | −4.0 to +7.0 | 0.7239 |

Search helped in all four assisted blocks. The first test went from
127 to 162 wins, the repeat from 141 to 162. In the first test, Price
dropped wins from 162 to 141. The table gives unadjusted p-values.
Applying Holm's correction across the two original profiles (Mixed
and Assisted) separately for each rule gives 0.00013 for Assisted
Search and 0.0372 for Assisted Price.

The mixed result for Search went from 144 to 136 wins. The exploratory
unassisted test went from 24 to 34. Both intervals include zero. On
the fresh assisted maps the four-turn delay won 158 times. Compared
with no search on those same maps, that is 45 gains and 28 losses
(exploratory, exact p = 0.0604). Starting immediately added four wins
over the delay, with a wide interval in both directions.

### Expansion and cost

Each entry is the mean paired change ± one standard error. Count the
first turn reaching three cities as 61 if the empire had yet to do so
at turn 60. With Search off → on, 275 → 282 mixed, 299 → 300 assisted,
294 → 295 unassisted and 299 → 299 repeat games reached three by 60.
For Price the counts were 282 → 283, 300 → 300 and 295 → 293 in the
same order. For Immediate they were 300 → 299.

All 300 pairs have turn 60 data. Two early endings left 299 pairs for
assisted Search and 298 for assisted Price at turn 100. All other rows
have 300. CPU and elapsed time use 100 times the log ratio of seconds
per turn on the hosted runners.

| Profile | Rule | Turn of city 3 | Cities at 60 | Techs at 60 | Science at 60 | Production at 100 | CPU per turn, % | Time per turn, % |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed | Search | −0.85 ± 0.37 | +0.12 ± 0.05 | −0.08 ± 0.08 | −0.19 ± 0.32 | +4.91 ± 1.94 | +0.97 ± 1.39 | +1.17 ± 1.39 |
| Mixed | Price | −0.02 ± 0.64 | −0.01 ± 0.08 | +0.19 ± 0.14 | +0.63 ± 0.41 | −1.72 ± 2.70 | −0.69 ± 1.81 | −0.90 ± 1.81 |
| Assisted | Search | −0.91 ± 0.30 | +0.20 ± 0.09 | +0.32 ± 0.16 | +0.30 ± 1.25 | +32.68 ± 10.06 | +0.76 ± 1.55 | +0.92 ± 1.55 |
| Assisted | Price | −0.13 ± 0.30 | +0.20 ± 0.10 | +0.43 ± 0.18 | +3.25 ± 1.36 | +8.70 ± 12.18 | −1.74 ± 1.28 | −1.91 ± 1.29 |
| Unassisted | Search | −0.34 ± 0.33 | +0.09 ± 0.05 | +0.01 ± 0.08 | +0.72 ± 0.31 | +9.28 ± 2.75 | −0.71 ± 1.87 | −0.21 ± 1.89 |
| Unassisted | Price | +0.02 ± 0.57 | +0.01 ± 0.07 | −0.02 ± 0.11 | −0.24 ± 0.49 | +1.34 ± 4.21 | −1.11 ± 1.73 | −1.63 ± 1.75 |
| Repeat | Search | −0.32 ± 0.27 | +0.43 ± 0.08 | +0.40 ± 0.16 | +1.63 ± 1.25 | +34.42 ± 9.52 | −0.10 ± 1.45 | +0.24 ± 1.48 |
| Repeat | Immediate | −0.06 ± 0.20 | +0.19 ± 0.08 | +0.32 ± 0.16 | +1.75 ± 1.25 | +16.78 ± 9.70 | +0.01 ± 1.30 | +0.36 ± 1.32 |

Travel is the mean number of turns on the board for Settlers that
founded, computed per game. Include a pair for this column only when
at least one Settler founded in both games (296 mixed pairs, 300
elsewhere). The remaining columns count events per game across all
pairs. Rivals include city-states.

| Profile | Rule | Travel turns | Founded | Taken by rivals | Taken by barbarians | Cities lost |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | Search | −1.49 ± 0.33 | +0.30 ± 0.09 | −0.12 ± 0.04 | +0.12 ± 0.04 | +0.08 ± 0.12 |
| Mixed | Price | +0.03 ± 0.28 | −0.15 ± 0.12 | −0.01 ± 0.04 | +0.08 ± 0.06 | +0.01 ± 0.14 |
| Assisted | Search | −2.46 ± 0.36 | +0.39 ± 0.10 | +0.03 ± 0.04 | +0.45 ± 0.06 | −0.17 ± 0.11 |
| Assisted | Price | −0.36 ± 0.35 | +0.15 ± 0.11 | −0.03 ± 0.04 | +0.05 ± 0.08 | −0.04 ± 0.10 |
| Unassisted | Search | −1.29 ± 0.33 | +0.19 ± 0.09 | −0.03 ± 0.02 | +0.37 ± 0.08 | +0.13 ± 0.10 |
| Unassisted | Price | −0.17 ± 0.32 | −0.21 ± 0.11 | +0.01 ± 0.02 | +0.05 ± 0.10 | −0.15 ± 0.11 |
| Repeat | Search | −2.42 ± 0.41 | +0.63 ± 0.09 | +0.01 ± 0.04 | +0.58 ± 0.07 | −0.08 ± 0.10 |
| Repeat | Immediate | −0.62 ± 0.35 | +0.17 ± 0.09 | +0.02 ± 0.04 | +0.33 ± 0.07 | −0.05 ± 0.08 |

In both assisted tests, Search cut travel by about 2.4 turns and
increased turn 100 Production by about 33 to 34 per turn. Barbarians
took more Settlers in both tests. Starting immediately cost another
0.33 Settlers per game to barbarians compared with waiting four turns.
Price raised early Science in the assisted profile even as wins fell.
Using turn 60 Science as the sole criterion would have picked the
wrong rule here.

## What was decided

Keep the existing nearby search and leave `settle-sooner` off.
Retain the four-turn delay in live play. The assisted Science result
replicated, but a general win benefit across profiles remains unproven.
The timing test gives little reason to accept the extra captures.
No deployment defaults changed.

Keep the production fix for a second Settler after a failed search.
It freed Ottawa's queue in replay. Its effect on live wins remains
unknown.
