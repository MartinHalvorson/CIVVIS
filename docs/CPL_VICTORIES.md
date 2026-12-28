# Premier practice victory rules

[Premier League Season 6](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
calls for BBG Default requirements. The [private host](CIV6_LAB.md#private-cpl-practice-against-rhai)
enables all six victories and checks the gameplay database after each game.
Keep earlier runs that lack this receipt out of comparisons under these conditions.

## Why the host sends two values

In [BBG 7.5.1](https://steamcommunity.com/sharedfiles/filedetails/?id=2865001760)
the lobby configuration ID is `BBGVictorySpeedSlider`. The manifest condition
for the three default victory SQL files checks `VictoryMasterSlider`, the
parameter ID. During private autoplay on Mac, sending only the lobby ID
left 200 tourism per starting player and a Modern Era World Leader vote.
Sending both as 5 on the same board loaded all three actions. The resolved
values were 150 and Medieval.

## What a receipt covers

`inputs.json` contains `database.victories` when the following checks pass.

* The tourism divisor is 150 per starting major, wonder tourism starts at
  5 and the art movement lock is 2 turns. The religion pressure radius is 10.
* World Leader begins in Medieval. Diplomatic and Science goals remain 20
  points and 50 light years. Future Civic has base cost 5250.
* The Moon Landing culture award uses a science multiplier of 5. Computers
  adds 50% tourism, Environmentalism and Cultural Hegemony add 25% each.
  Printing and Opera and Ballet each have a writing scaling factor of 200.
  Steam Power has a factor of 150 for each of the four art types.
* Each category of Great Work is present. Every entry has the expected
  tourism and primary yield. Duplicate-artist slot rules are checked for
  art museums, archaeological museums and palaces.

| Work | Tourism | Primary yield |
| --- | ---: | --- |
| Writing | 2 | 3 culture |
| Art | 4 | 4 culture |
| Artifact | 8 | 6 culture |
| Music | 8 | 12 culture |
| Relic | 4 | 4 faith |

Use the following read-only check on a completed lab profile before its
cache is reused. A mismatch names the affected setting and exits nonzero.

```sh
python3 -m tools.civ6_control.cpl_victory /path/to/DebugGameplay.sqlite
```

This tests the effective rules in Firaxis. Actual point awards and endgame
decisions require gameplay observations. All automated games are private.
