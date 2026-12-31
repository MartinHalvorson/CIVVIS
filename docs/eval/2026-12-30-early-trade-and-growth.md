# Early trade routes and city growth

_2026-12-30 · Online speed, six players on Continents_

## What was asked

In his [Commercial Hub opening](https://www.youtube.com/watch?v=L86-YHkfxbQ)
Herson sends early trade routes within the empire. He also shows
[domestic routes against Deity opponents](https://www.youtube.com/watch?v=7GN4bhlWyzc&t=2640s).
The [indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate the opening example. The bonuses depend on the ruleset
and civilization. This study uses each game's own offers.

Does valuing Production more highly bring those routes home? Does Food
earn more district slots when a city is one citizen short? And when
a rival army cuts across a route, can the Trader take another one?

## How it was measured

### Recorded games

Use the 148 recordings from the [luxury study](2026-12-30-luxury-requests-and-first-copies.md)
and add December 30's 072744Z, 150352Z and 171755Z. The original sample
of 40 Deity games and these three all ran `early-route-feeds-production`,
`trade-growth-to-district` and `trader-fills-the-idle-route`. The other
108 games include older builds and lower difficulties.

Through turn 99, look for a new combination of Trader ID, origin
and destination in consecutive host observations. Match the Trader
at the origin, the offer on that board and the actual route in the next
observation. Match plots and destination owner because two players can
use the same city ID. Require a verified `TRADE_ROUTE` for that unit
and turn. Only compare offers the host showed. Menus can be truncated.

For a five-turn check, find the first observation five turns after
departure. Count a Trader as missing only if its ID is absent from
both units and active routes. Follow departures through turn 104.
Exclude missing observations. This test cannot tell who took a Trader
or whether another route would have saved it.

### Comparing decisions

Replay each game in order through turn 99 with `civvis_orders` in server
mode with `--fresh-board --explain`, its assigned target and the live
rule lists at `f7147e4a84`. Preserve the planner's memory within the game.
Compare by frame index, turn and turn-local frame. Read the activated rules
from each process. After a changed order the next observation still
shows the original game. A better offer in a replay need not become
income in play.

For the 43 Deity games remove one valuation at a time, including any
explicit launch flag and the deployment default. For the danger check,
compare the original program to the same source plus the
[departure change](https://civvis.ai/github/pull/13125). Include all
151 games. Then add the 96 six-player Deity games on Continents ending
December 11–14 UTC with a target and a root recording, and the four new
six-player Continents games after 171755Z through ledger `68058880`.
The last four include one Deity game and three Immortal games.

After the first two versions, check the final change separately on all
242 six-player Continents Deity games ending December 4–10 UTC with a
target and a root recording. All three sets have distinct recording IDs.
Compare all orders. Check changed routes against current offers and
the original board on the following turns.

### Simulating the value of different destinations

Use `tools/deity_gene_screen.py run --mode paired --hosted` at
`f7147e4a84`, 74 by 46 tiles, nine city-states, five RHAI v5 rivals
and 250 turns. Use `--confirm-blocks 2 --block-stride 100000` and
`--genes early-route-feeds-production,trade-growth-to-district`.

- **Production** removes the premium for foreign Gold and adds four
  points per unit of quoted Production through turn 99. It can still
  choose a foreign route.
- **Food** rewards bringing forward the next citizen when a stable
  city of three, six or nine is using all its district slots and
  growth opens another. It checks the origin and its food surplus,
  Housing, Amenities and loyalty.

Both rules were already active in each baseline. Each comparison removes
just one. The first two profiles use 150 games per block. Mixed uses
all victories and no bonus for the measured player. Science disables
Diplomatic victory and gives that player Emperor bonuses. Repeat
only Production after the first Science result, with 300 new maps
per block and the same assisted settings.

| Profile | Runner profile | Baseline | Starting seeds |
| --- | --- | --- | --- |
| [Mixed](https://civvis.ai/github/actions/runs/52846753500) | `rhai-5-live-whole` | `live` | 1972100000, 1972200000 |
| [Science](https://civvis.ai/github/actions/runs/52849194559) | `rhai-5-live-science` | `live-science` | 1972400000, 1972500000 |
| [Repeat](https://civvis.ai/github/actions/runs/52868932690) | `rhai-5-live-science` | `live-science` | 1972700000, 1972800000 |

Check the settings, build, actual rule sets, civilization, seat,
starting land, victory target and seed within every pair. Count any
victory by the measured player. Read each comparison off → on. Gains
and losses count maps where the seat changed outcome. Resample pairs
within each block 20,000 times for the 95% percentile interval. Use the
two-sided exact test of the split of gains and losses. Apply Holm's
correction to the two original profiles for each rule separately.
Report the independent repeat on its own.

## What it measured

### How often Traders went home

Of 1,016 starts, 974 matched an offer and 966 also had a verified order.
Of those, 609 went to another city in the same empire. When the menu
contained both a domestic and a foreign destination, 502 of 790 went
domestic. Through turn 40 the corresponding count was 74 of 101.

Eight verified destinations appeared to give up at least one yield
without gaining any over another domestic offer. In seven cases another
Trader took that pair from the same city on the same turn. At Nicaea
on turn 87 of 072744Z, going to Trebizond would have added one Food.
There were enemy troops at the city. The Trader took the route to
Constantinople and was still present five turns later.

Five turns after each verified domestic start, 15 of 138 Traders were
missing when the empire was at war at departure, compared with 11 of
471 at peace. Several routes can come from a single
game. War, terrain and opposing armies vary across these observations.

### What the yields paid for

Across 9,495 decisions in the 43 Deity games, the baseline proposed
285 departures. Without the Production preference it proposed 284.
The two builds chose different destinations with matching Trader and
origin and quotes for both in 135 cases. Across those changes the
preference raised the domestic count from 2 to 96. Per changed offer
it added 1.44 Production and 1.41 Food per turn at a cost of 4.71 Gold.
In 125 of the 135 the game also verified the baseline route and the
next observation showed it. On those 125 the differences were +1.43
Production, +1.36 Food and −4.71 Gold.

The Food rule changed four destinations, all at population six.
Together their four offers paid nine Food per turn with the rule and
two without it. Production fell from six to five. The host verified
three of the four baseline choices. A quote alone says little about
the timing of the next district.

### When a route is exposed

The native guard already checked the first step a barbarian could
reach. For a rival army it checked occupied tiles. At London on turn
54 of 20261224T204824Z a Warrior occupied (7,21). The Trader went
through (6,21) next to it and was gone on 55. A replacement sent
on 71 was gone on 72. Both orders were verified. On 71 the actual
first move went away from the destination. The host chooses the
path. A test of direct exits cannot predict the exact move.

The first version allowed a detour without a new wait. In the first
151 games it changed one route. The original Trader survived five
turns and the detour gave up one Production. The second version
applied the same movement check to all visible hostile land fighters
in the existing two-tile radius. It caught both London starts.
Across the first 251 recordings it also changed three routes where
the original Trader survived five turns. Each faced a lone rival.

The final version uses the movement check for rivals when a second
visible threat is nearby. One rival still blocks its own tile. A
barbarian still triggers the check alone. An open direct exit keeps
the route. The guard can redirect to a legal domestic offer with
clear direct exits. A wait requires an occupied exit and no clear
way out. A test removes the blocker and verifies the Trader leaves.

| Sample | Games | Decision frames | Changed frames | Games affected |
| --- | ---: | ---: | ---: | ---: |
| Original | 151 | 33,743 | 3 | 2 |
| Additional | 100 | 22,701 | 1 | 1 |
| Independent | 242 | 55,904 | 7 | 5 |

In the first two sets, all four changes held a Trader that disappeared
by the next turn in the original game. At Washington and Kinchassa
the route appeared on the board, though the two receipts say `no_route`.
Count these separately from verified starts.

In the independent set the result was mixed.

- Beijing and Uxmal waited. Aachen switched from three Food and two
  Production to one of each.
  The three original Traders were still present five turns later.
- At Heidelberg the rule redirected one Trader on turn 88 and held
  it on 91. In the original game the Trader returned to Heidelberg
  after the first route, left for Hamburg and disappeared by turn 93.
  These two changes concern the same unit.
- An Angkor Thom order moved to a later frame of the same turn.
  The original receipt said `no_route`.

Only Trader orders changed across 112,348 frames. In the eight affected
games all 1,756 frames reproduced the same orders with explanations off.

Twelve runs per build of the London opening alternated between builds.
The paired changes in 100 times the log ratio, with one standard error,
were −0.19 ± 0.20 for retired instructions and −5.74 ± 1.45 for cycles.
One opening on a shared machine cannot establish a general speed gain.

### Wins and the economy on matched maps

The simulations test the two route valuations. The departure guard
requires observations supplied by the live host. No simulated win
can be credited to that change. The same binary played 3,000 games
on 1,200 distinct seeds. The first two profiles share one baseline game
between two comparisons on each seed, giving 1,800 comparisons in all.

| Profile | Rule | First block | Second block | Gains / losses | Change, pp | 95% interval | Exact p |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed | Production | 68 → 72 | 69 → 62 | 34 / 37 | −1.00 | −6.3 to +4.3 | 0.8126 |
| Mixed | Food | 71 → 72 | 60 → 62 | 5 / 2 | +1.00 | −0.7 to +2.7 | 0.4531 |
| Science | Production | 75 → 78 | 68 → 80 | 34 / 19 | +5.00 | +0.3 to +9.7 | 0.0534 |
| Science | Food | 77 → 78 | 79 → 80 | 5 / 3 | +0.67 | −1.0 to +2.7 | 0.7266 |
| Repeat | Production | 149 → 150 | 142 → 136 | 57 / 62 | −0.83 | −4.5 to +2.7 | 0.7140 |

The Production rule changed game records beyond the rule list and
timings on 239, 295 and 591 maps in Mixed, Science and Repeat. Food
changed 39 and 120. The win differences in percentage points with
one paired standard error were −1.00 ± 2.81, +5.00 ± 2.41 and
−0.83 ± 1.82 for Production, +1.00 ± 0.88 and +0.67 ± 0.94 for Food.

The screen called Production `confirmed-helps` on Science alone.
Its first 300 maps gave 143 → 158 wins. The percentile interval
excluded zero but the exact two-sided test gave 0.0534. After Holm
correction the original Mixed and Science p-values were 0.8126 and
0.1069 for Production, 0.9063 and 0.9063 for Food. The new 600 maps
gave 291 → 286 wins. Both Mixed and Repeat changed sign between
blocks for Production.

Every win in Science and Repeat was a Science victory. In Mixed the
baseline won 133 Diplomatic victories and one Religious victory.
There were no Science wins in either comparison in Mixed. The settings
differ in target, bonuses, available victories and rival behavior.
Comparing these profiles cannot isolate the effect of choosing a
Science target.

### Where Production changed the opening

Each entry below is the mean paired change ± one standard error.
All pairs had observations at turns 60 and 100. First route is the
first ten-turn snapshot with an active route through turn 100, with
110 assigned if none appeared. Other route yields sum the non-Gold
yields of active routes. Production is the empire's output per turn.

| Profile | Rule | First route | Domestic at 60 | Foreign at 60 | Route Gold at 60 | Other route yields at 60 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | Production | −0.30 ± 0.20 | +0.33 ± 0.04 | −0.34 ± 0.04 | −1.65 ± 0.18 | +1.01 ± 0.14 |
| Mixed | Food | 0.00 ± 0.00 | +0.01 ± 0.00 | −0.01 ± 0.00 | −0.05 ± 0.04 | +0.02 ± 0.01 |
| Science | Production | 0.00 ± 0.05 | +1.05 ± 0.10 | −0.91 ± 0.08 | −4.34 ± 0.40 | +3.61 ± 0.52 |
| Science | Food | −0.07 ± 0.07 | +0.02 ± 0.01 | −0.01 ± 0.01 | −0.03 ± 0.03 | +0.27 ± 0.08 |
| Repeat | Production | −0.05 ± 0.04 | +1.15 ± 0.08 | −1.05 ± 0.06 | −4.84 ± 0.30 | +4.27 ± 0.37 |

| Profile | Rule | Population at 60 | Cities at 60 | Techs at 60 | Production at 60 | Population at 100 | Production at 100 | Districts at 100 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed | Production | +0.20 ± 0.10 | −0.01 ± 0.03 | −0.01 ± 0.05 | +0.55 ± 0.33 | +1.00 ± 0.57 | +2.44 ± 1.73 | +0.27 ± 0.16 |
| Mixed | Food | 0.00 ± 0.00 | 0.00 ± 0.00 | 0.00 ± 0.00 | +0.02 ± 0.01 | 0.00 ± 0.03 | +0.13 ± 0.22 | +0.00 ± 0.02 |
| Science | Production | +0.70 ± 0.20 | −0.04 ± 0.05 | +0.11 ± 0.11 | +7.06 ± 1.47 | +1.73 ± 0.63 | +17.80 ± 7.61 | +0.46 ± 0.26 |
| Science | Food | +0.02 ± 0.03 | −0.01 ± 0.01 | +0.00 ± 0.01 | +0.06 ± 0.23 | +0.11 ± 0.22 | −0.52 ± 3.15 | +0.08 ± 0.10 |
| Repeat | Production | +0.79 ± 0.17 | +0.01 ± 0.04 | +0.20 ± 0.07 | +7.97 ± 1.02 | +1.94 ± 0.49 | +23.36 ± 5.71 | +0.87 ± 0.20 |

In Repeat, turn 60 Production went from 168.25 to 176.22. The gains
in the two blocks were 9.00 and 6.94. By turn 100 the empire produced
523.41 per turn against 500.06 without the preference. Those gains
were 24.71 and 22.01. It had nearly two more citizens and almost
one more district. The tradeoff was less Gold from routes. There
was little change in when the first active route appeared.

### Losses and cost

Losses cover the game. CPU and elapsed time per turn use 100 times the
paired log ratio, approximately a percentage for small differences.
The runners were shared. The repeat is compatible with little change
in computing cost.

| Profile | Rule | City losses | Civilian losses | CPU per turn, % | Time per turn, % |
| --- | --- | ---: | ---: | ---: | ---: |
| Mixed | Production | +0.22 ± 0.11 | −0.20 ± 0.19 | +0.72 ± 1.95 | +0.81 ± 1.99 |
| Mixed | Food | −0.01 ± 0.03 | −0.03 ± 0.04 | +1.43 ± 1.89 | +1.58 ± 1.93 |
| Science | Production | −0.01 ± 0.09 | +0.26 ± 0.25 | +0.17 ± 1.64 | +0.57 ± 1.66 |
| Science | Food | −0.01 ± 0.03 | +0.07 ± 0.11 | +0.80 ± 2.27 | +1.19 ± 2.29 |
| Repeat | Production | +0.01 ± 0.06 | +0.07 ± 0.18 | +0.19 ± 1.03 | +0.28 ± 1.04 |

## What was decided

Keep both existing valuations at their current settings. In assisted
Science games the Production rule repeatedly improved output. The
extra Production did not reliably turn into more wins. Food changed
too few wins to support increasing its weight. The increase in city
losses with Production in Mixed also warrants checking before
extending the preference.

The change in [#13125](https://civvis.ai/github/pull/13125) extends
the existing `trader-fills-the-idle-route` check. It can delay a route
that would have survived. No deployment
default changed.

For the next 200 recorded games with that change, compare orders
through turn 99 with the check reverted. Inspect the first five
waits and first five redirects if they occur. Check the observed
path, the next verified departure after each wait, and the Trader
and its route five turns later. Report how often a safe offer was
missed and how much Food, Production and Gold the empire gave up.
A paired test with a host that plays both decisions forward would
still be needed to count losses prevented.
