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
Move a seller with a single choice just ahead of the first seller who
offers it and has an alternative. Skip the move for a seller whose
entire menu recently drew no price. Keep the original offer attached
to each seller. This uses the public trade screen.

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
| `rhai-5-live-whole` | `live` | 1951000000, 1951100000 | 630 |
| `rhai-5-live-science` | `live-science` | 1951300000, 1951400000 | 642 |

The first profile mixes targets with every victory open. The Science
profile gives the measured seat Emperor bonuses and disables Diplomatic
victory. Both use five simulated RHAI opponents at Deity, Online speed
and a 250-turn limit. Count wins by any allowed victory condition.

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

