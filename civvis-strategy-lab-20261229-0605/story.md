# When to spend Production on economic growth

## What was asked

Can a Science seat win more often by timing its Builders for Serfdom, feeding cities about to earn a district slot and letting its strongest city build an Industrial Zone? How much room is there for these investments when the first siege arrives?

The questions come from Herson's [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ&t=4363s), [midgame guide](https://www.youtube.com/watch?v=z2IctrOY0sU&t=514s) and [discussion of growth](https://www.youtube.com/watch?v=UfRggDDyj7o&t=70s). The [opening notes](https://www.youtubesummary.com/summary/L86-YHkfxbQ), [midgame notes](https://www.youtubesummary.com/summary/z2IctrOY0sU) and [indexed transcripts](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru) helped locate the examples. The guides use multiplayer balance changes. The tests use the costs, boosts and ability to change policies in the game being played.

## How it was measured

At ledger `05096164` through 2026-12-29 05:24 UTC, the six-player Continents Deity seat won **23 of 42** games. Rivals won 13 by Science. Of seven Science assignments the seat won one by Diplomacy and lost all five with Diplomatic victory off. Five faced RHAI, one the stock opponents and one the AI fix. The versions and active rules varied. These games locate decisions to test. They cannot measure the effect of the changes.

Use `python3 tools/live_status.py --ref 05096164` and the 40 available histories in this cohort. Read the first observation per turn for yields, units and ownership. For replay, use each recording's lane and the checkout's corresponding live flags. Stream the events through `civvis_orders --serve --fresh-board` in order, as in `tools/live_decisions.py`. An isolated decision uses the event prefix through that frame with `--turn`. This can lose the planner's knowledge of which queues it started. Neither replay changes the next host observation.

In the simulator each comparison keeps the map, seat, target and five rivals fixed. Confirm the genome and match the seed and game index. A gain is a loss that became a win. A loss is a win that went away. The win change in percentage points is 100 times their difference divided by all paired maps. Each ± is one standard error from the paired differences. Inspecting many choices can produce a striking result by chance.

## What it measured

{{PACE}}

### The civic can arrive before there is work for the card

Herson prepares Builders before the civic that unlocks Serfdom. In the model, Serfdom adds two charges when a Builder is created. All six Science seats that reached Feudalism had already taken Recorded History and Divine Right. They took 21 to 33 turns after Defensive Tactics to get there. In that interval 26 new Builders with three or four charges appeared on a city that had been training one at the previous turn's final observation. The queue match makes the timing worth testing. It does not establish how the unit arrived.

[The optional rule](https://civvis.ai/github/pull/12289) advances Feudalism after Political Philosophy with three cities, no immediate threat and no recovery plan. It keeps the existing check for a Builder due to finish and a free policy change. On the first board with Defensive Tactics it changed six of seven isolated proposals from Drama and Poetry to Feudalism. The one-city seat, seven opening controls and six boards with Feudalism already known kept all their orders. Only the two December 29 recordings provided an explicit Feudalism offer. Older boards reconstruct it.

In two 32-map pilots on a local working build based on `765837a484` with the new rule, from seed 1862925000, the civic arrived earlier on 20 assisted maps and 18 unassisted ones. During the extra turns before the control reached it, the prior queue matched just 7 of 74 newly seen Builders with the rule on in assisted play and 15 of 73 without the bonus. Sum the charges at first sight of each new unit through turn 100 on all 32 maps in each setting. The change was +1.09 ± 2.04 assisted and −0.38 ± 0.84 unassisted. Natural Philosophy lost 2.12 ± 1.12 and 3.28 ± 0.99 turns respectively. The earlier civic left less time for a Campus adjacency card without a dependable gain in Builder charges.

### Which population gain actually opens a district slot?

A city with three specialty districts that falls to population six can regain its seventh citizen without gaining a free slot. At turn 119 of `civvis-t12-20261224T205307Z`, Alexandria by the Latmus had a Campus, a Commercial Hub and an Industrial Zone, 31 of 33 Food and no surplus. Six Food from a route was enough to grow next turn. The next free slot still needed population ten. In the other direction, a foundation already uses a slot while its district is unfinished.

The [trade estimate](https://civvis.ai/github/pull/12323) counts occupied slots and checks for equality with current capacity. On the seven Science recordings, match a new Trader, origin and destination through turn 125 to the preceding host offer. Of 97 starts or changes, 96 had a matching offer and a mobile Trader at the origin. For this estimate, check origins at population 3, 6 and 9 with two spare Housing, covered Amenities and at least 76 Loyalty. Skip a deficit below 100 Gold in reserve. Round up the turns to the next citizen with and without the offered Food, capping the wait at ten. On five occasions a route from there shortened the estimated wait for an open slot, and the seat already chose one on all five. Another 36 opportunities would require transferring the Trader first. A transfer costs time, and later offers can differ. The test leaves that choice alone.

{{TRADE}}

### Paying for a defence in time

{{DEFENCE}}

{{OTHER}}

{{CONFIRM}}

{{SPLIT}}

{{CODE}}

{{SCOUTS}}

## What was decided

{{DECISION}}
