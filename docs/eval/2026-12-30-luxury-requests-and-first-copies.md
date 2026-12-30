# Luxury requests and first copies

_2026-12-30 · six players on Continents_

## What was asked

Can the same sellers, payment offers and spending limits yield requests
for more distinct luxuries? Do the existing Builder and research priorities
for connecting luxuries help the seat win?

Herson's [guide to trading luxuries](https://www.youtube.com/watch?v=s9yKxO8PuPg&t=331s)
recommends exchanging duplicates for types the empire lacks and checking
the [resource overview](https://www.youtube.com/watch?v=s9yKxO8PuPg&t=405s)
for imports and city-state copies. The
[indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate the example. The multiplayer rules in the guide differ from
a game against computer opponents. CIVVIS keeps the host's actual trade
menu, including the ability to pay in Gold.

## How it was measured

### The order of requests in Civilization VI

In the recording ending 014207Z on December 29, turn 94, one seller
offered Amber and Gypsum. Another had only Gypsum. The first request
took Gypsum and the second failed with `buy_no_luxury`. Asking the second
seller first leaves Amber for the first.

The host binds each `LUXURY_ANY` order to one missing type. A type
requested from another seller in the same turn stays out of consideration
while its reply is pending (`CivvisControlAgent.lua` at `7dd9c21156`,
lines 25031–25062). Change only the order of the selected requests.
After dropping repeated orders, move a seller with a single choice
just ahead of the first seller who offers it and has an alternative.
Skip the move for a seller whose entire menu recently drew no price.
Keep the original offer attached to each seller. This uses the public
trade screen.

Use the [economic tempo](2026-12-29-economic-tempo.md) recordings at
ledger `05096164`. The study includes 40 Deity games from December 23–29.
The older check covers 64 other Deity games ending December 15–22 with
at least 90 turns, excluding continuations. Much of that period predates
the change to reserve pending requests in `cf765510dc`.

For a separate check take every other six-player Continents benchmark
at `d61d3dff` launched from December 23 whose best run has its root tag
and a target. This adds 44 games, including 31 Prince, two King, three
Emperor, seven Immortal and one Deity. All 148 map seeds differ.
The separate check tests the shared trade code across difficulty levels.

Group the recorded `deal_offer` events for `LUXURY_ANY` by game and turn.
Keep rounds with at least two different sellers. Match them to the first
state of the turn. Of 817 multi-offer rounds, 13 lack a usable menu and
35 cannot reproduce the original requests with all asks pending. A reply
can arrive before the next request. Exclude those rounds in both arms.

Apply the Rust ordering to the remaining rounds. Use the Lua 5.1
`deal_luxury_quote_test.lua` fixture to run the actual selector, supplying
each recorded menu with its original choice first and equal quantities.
Keep all earlier requests pending in the round. Check that the original
order reproduces every recorded choice and empty result before comparing
the two orders. This exercises item selection only. No rival answers.

As a sensitivity check allow every fixed seller preference consistent
with the old choice. If that choice remains available, only a newly
available item can outrank it. If it is gone, branch over every remaining
item. Carry the set of pending types into the next request. The lowest
and highest final counts agreed for every retained round.

### Paired games for the economic rules

At `2911ec6b47`, run `tools/deity_gene_screen.py run --mode paired --hosted`
with `--genes first-luxury-first-2,connect-the-luxury --games 150
--confirm-blocks 2 --block-stride 100000`. Both rules start on. Turn
off one at a time against the same baseline. The Builder premium rewards
connecting a missing luxury during a shortage. The research detour
pursues an improvement unlock. The simulated seats never call the
native luxury order adapter.

| Profile | Baseline | First seed of each block | Rules enabled |
| --- | --- | --- | ---: |
| [`rhai-5-live-whole`](https://github.com/MartinHalvorson/CIVVIS/actions/runs/52696195673) | `live` | 1951000000, 1951100000 | 630 |
| [`rhai-5-live-science`](https://github.com/MartinHalvorson/CIVVIS/actions/runs/52696223774) | `live-science` | 1951300000, 1951400000 | 642 |

The first profile mixes targets with every victory open. The Science
profile gives the measured seat Emperor bonuses and disables Diplomatic
victory. Both use five simulated RHAI opponents at Deity, Online speed
and a 250-turn limit. Count wins by any allowed victory condition.

### An unassisted Science check

After seeing the assisted production result, [test the research detour
again](https://github.com/MartinHalvorson/CIVVIS/actions/runs/52704389691)
at `77331266ff` with `--profile deity-no-diplo`, `--target-mix science`
and `--baseline-genome live-science`, keeping the 150-map block
size and stride. Begin at 1951600000 and 1951700000. This changes the
rival calibration as well as removing the Emperor bonus. Test for a
positive production difference at turn 100 in each block and a pooled
paired 95% interval excluding zero. Examine wins separately.

## What it measured

### Distinct requests

| Recordings | Paired rounds | Request slots | Original | Reordered | Extra per game, 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| Study | 264 | 665 | 644 | 653 | 0.225 (0.100 to 0.375) |
| Separate check | 367 | 949 | 907 | 916 | 0.205 (0.091 to 0.341) |
| Older check | 138 | 306 | 306 | 306 | 0 observed, all slots filled |

Empty requests fell from 63 to 45. Eight games gained a request in each
of the two recent groups. No game lost one. Resample complete games
20,000 times within each group, retaining zero changes for games without
a matched round. The table gives the 2.5th and 97.5th percentiles.
These intervals capture variation across the recordings. They cannot
measure the uncertainty about prices or the timing of replies.

In a separate exhaustive check give each of four sellers any nonempty
ordered subset of four missing types. There are 64 menus per seller.
With every seller eligible and earlier requests pending, the new order
filled one extra slot in 1,093,980 combinations and two in 7,056.
The remaining 15,676,180 tied. These combinations have no observed
frequency weights.

### Full order replay

Compare `civvis_orders` at `7dd9c21156` with the same build plus #12922
(`05aa06d637`). Feed each recording in order to `--serve --fresh-board`
using the assigned lane and the pinned build's live flags. Keep the
order of the reply, which the normal `live_decisions.py` comparison
sorts away. Compare the counts and positions of each kind, verb,
subject and pair of parameters.

An early version ranked before removing repeated orders. On turn 130 of
December 24's 012734Z, seller 3 was dropped on the second frame but its
menu still moved seller 1 ahead of 5. The final version ranks only the
contiguous luxury requests that survive the filters.

In 57,532 frames from 148 games, 126 frames changed the order of requests
and 124 changed the order of their verification rows. Every frame kept
the same orders with the same terms. All unrelated orders kept their
positions. The request order agreed with the final menus in all 126.
Of these, 46 also matched the archived comparison on frame, sellers,
original and revised order, menus and price caps. Those rounds account
for 15 of the 18 extra requests. These are overlapping checks.

Repeat 16 affected games, alternating which build runs first, and verify
every order against its earlier replay. Using macOS `time -l`, the paired
mean of 100 times the log ratio of processor instructions was +0.007%
± 0.018% (one standard error). The cycle estimate was +0.48% ± 0.53%.

A later Deity loss at ledger `d3461b5a`, December 30's 072744Z, ran
`493bcf0ad6`, which predates the fix. Keep it separate. All six requests
in its two multi-seller rounds found types, and both builds returned
identical order vectors across 355 frames. The fix would not have
changed those decisions.

### What actually closed under the original policy

Across the two recent groups, 387 of 393 closes had the following
turn recorded. The acquired type was absent before and present after
in 385. In 156 rounds with a known prior inventory, one close, one new
type, no lost type and the same city list, 90 had at least one city gain
luxury amenities and improve its yield modifier while its demand and
other amenities stayed constant. Four had at least one city move down.

In seven of the 18 rounds with an extra request the original seller
already closed a deal for the contested type. Its replacement might
charge more or refuse. A gain in distinct requests does not establish
a gain in completed deals, yields or wins.

### What the existing economic rules bought

Both profiles used 74 by 46 maps with nine city-states. Check each
game's map seed, index, seat, civilization, initial land, difficulty,
target and genome. The same 300 baseline games per profile serve both
comparisons. This makes 1,800 games across 600 maps.

Each row compares the rule off with the rule on. The two win columns
each cover 150 pairs. Gains and losses count maps that switched winner
for the seat. Each ± is one standard error of the paired differences.
The p-value is the two-sided exact test on discordant pairs. The last
column gives the tool's composite verdict, which includes other
outcomes besides winning.

| Profile | Rule | Wins, block 1 | Wins, block 2 | Gains / losses | Win change, points | p | Screen |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| Mixed | Research | 65 → 72 | 79 → 78 | 28 / 22 | +2.00 ± 2.36 | 0.480 | consistent-weak |
| Mixed | Builder | 71 → 72 | 80 → 78 | 4 / 5 | −0.33 ± 1.00 | 1.000 | confirmed-helps |
| Assisted Science | Research | 72 → 72 | 74 → 81 | 29 / 22 | +2.33 ± 2.38 | 0.401 | confirmed-helps |
| Assisted Science | Builder | 70 → 72 | 81 → 81 | 4 / 2 | +0.67 ± 0.82 | 0.688 | consistent-weak |

Changes on turn 100 use all 300 pairs in each row. CPU cost covers
the full games and uses 100 times the paired log ratio of CPU seconds
per turn on the hosted runners.

| Profile | Rule | Production | Science | Luxury types | CPU change, % |
| --- | --- | ---: | ---: | ---: | ---: |
| Mixed | Research | +2.12 ± 1.88 | +0.76 ± 1.02 | +0.22 ± 0.10 | +0.32 ± 0.72 |
| Mixed | Builder | +0.81 ± 0.41 | +0.42 ± 0.19 | +0.04 ± 0.03 | −1.48 ± 0.54 |
| Assisted Science | Research | +33.13 ± 7.33 | +9.66 ± 4.27 | +0.48 ± 0.10 | −0.02 ± 1.71 |
| Assisted Science | Builder | −0.04 ± 0.05 | +0.03 ± 0.07 | 0.00 ± 0.00 | −0.16 ± 1.51 |

With Emperor bonuses, the research detour lifted production on turn
100 from 502.6 to 535.7. The two blocks gained 34.24 ± 10.39 and
32.01 ± 10.36 respectively. The change can affect the whole research
path. The data cannot assign all the production to amenities.

### Unassisted Science

With the research detour the seat won **26 of 300** games, up from
**11 of 300**. The paired change was **+5.0 percentage points**
(95% bootstrap interval +1.7 to +8.3, exact two-sided p = 0.0041).
Twenty losses became wins and five wins became losses. Every win in
both arms was a Science victory. Each block helped on the composite
screen as well.

| Seeds | Wins off → on | Production change at turn 100 | Science change at turn 100 |
| --- | ---: | ---: | ---: |
| 1951600000–1951600149 | 7 → 13 | +6.97 ± 2.87 | +6.31 ± 1.71 |
| 1951700000–1951700149 | 4 → 13 | +13.23 ± 2.99 | +8.13 ± 1.69 |

At turn 100 the seat averaged 6.91 luxury types with the detour and
5.99 without it. Production rose from 136.83 to 146.93, a gain of
10.10 per turn (paired normal 95% interval +6.02 to +14.17).
Science rose by 7.22 ± 1.20 and the amenity balance rose by 4.43 ± 0.75.
The paired CPU cost per turn fell by 3.16% ± 0.51% and elapsed time
per turn by 3.06% ± 0.52% on the log scale. Different decisions change
how much work a turn takes. These timings describe the resulting games.

These 600 games bring the total to 2,400 games on 900 distinct seeds.
Treat this follow-up as evidence for an unassisted Science seat on
the calibrated field. In the first two profiles the win intervals
included zero. A 26/300 win rate also leaves considerable room to
improve. Rivals won 239 of those 300 games by Science.

## What was decided

Keep the new request order in [#12922](https://github.com/MartinHalvorson/CIVVIS/pull/12922). It recovered distinct asks while
holding the sellers and terms fixed. Check actual prices, closes and
next-turn holdings as live games on the new revision arrive.

Keep `connect-the-luxury` enabled. The production benefit repeated
without bonuses and the seat won more games on that field. Leave
`first-luxury-first-2` unchanged. The Builder comparison did not resolve
its effect on wins. Both rules were already active in all 35 Deity
games in the seven-day window at `d61d3dff`. No activation or lane
changes follow from this round.
