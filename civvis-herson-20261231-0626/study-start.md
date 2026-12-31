# Research before Rocketry

_2026-12-31 · Online speed, six players on Continents_

## What was asked

In [Mastering the Midgame](https://www.youtube.com/watch?v=z2IctrOY0sU&t=3643s),
Herson weighs Research Labs against Tanks. If the empire can defend itself,
he wants the Labs working early enough to help with the rest of the tech
tree. He also checks whether more Labs will exhaust Coal and considers
switching a plant to Oil. His [Oxford example](https://www.youtube.com/watch?v=z2IctrOY0sU&t=4564s)
uses two free technologies to save turns. The
[indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate these examples. The demonstration uses BBG. The measurements
below use the rules and offers of each game.

Where does the Science seat lose research? Does it reach Chemistry late,
wait to build the Labs, or leave them without Power? Can the seat buy fuel
without giving up a good sale? Which of its existing rules win more games?

## How it was measured

### Recorded games

Take every original recording in ledger `d5a06633` from December 1 through
30 UTC with six players on Small maps, Online speed, Deity rivals
and Science as the assigned target. The map script was `Continents.lua`.
Keep the 67 starts from December 11 through 30 for development and the 151
from December 1 through 10 for a separate check. Exclude continuation files.
Keep the available turns from two unfinished starts in the first set and
nine in the second. Two early exits contributed no boards from turn 32 on.

Use the first nonterminal frame zero per turn from turn 32 onward for
milestones and Power. Count a Lab once per city per turn while unpillaged.
A powered Lab is one in a fully powered city. For the yield comparison,
match the same city ID and coordinates on consecutive turns where Power
changed. Keep the building list, pillage, district status, population,
established governor types and happiness multiplier fixed. Read the Lab
line from the host's Science breakdown on both turns. Repeat visits to
one city are correlated. The comparisons measure the value of having
Power and cannot say which purchases would deliver it.

The recorded seats span several builds and settings. Diplomatic victory
was available in 22 and 52 starts respectively. Of the 11 and 29 recorded
wins, only one and seven were Science victories. Compare proposed orders
on identical boards to isolate the code change.

### Planner and trade controller

Build the same `civvis_orders` at `8957220169670fe442c36248a532fc669348b05b`
three ways. Keep the original, try billing every unit of recurring Coal at
the usual trade priority, then defer only the extra requests until the
market has had its turn. Use one chronological process per recording per
build with the same live Science rules. Feed each the events through the
current decision, including later frames in the turn. Compare ordered
requests with prior order receipts filtered out. Replay uses the original
next board regardless of the orders proposed.

Separately, link plain Coal requests to the responding rival and request
turn. A verified buy order can mean the controller opened a session. Count
a close separately. Run recorded response terms through the Lua 5.1
session fixture before and after the change. Only in a second step inject
a matching adjusted reply to exercise the acceptance path.

### Paired games
