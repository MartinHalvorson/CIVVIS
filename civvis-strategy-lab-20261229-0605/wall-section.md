### Who stays inside a crowded city?

The host can put two soldiers on a city centre, which can prevent the shooter from firing. The AI moves one away. In two of 40 recorded games that move cost ten points of city defence just as an enemy could exploit a breach. The [garrison decision](https://civvis.ai/github/pull/12470) now uses the battle planner's own test. The extra cases have at most 150 city health and either 40 wall strength or a third of the wall left. A visible enemy land capturer must be within two tiles and the defender must outscore the shooter by at least eight strength.

| Recorded game and turn | Health / wall | Recorded outcome | Revised order |
|---|---:|---|---|
| Lixus, `civvis-20261223T170821Z` 74 | 115 / 38 | Defence 48 → 38, city lost next turn | Keep the Horseman. The Archer moves three tiles away from the closest visible enemy melee unit and gives up its shot. |
| Ziz, `civvis-20261224T012700Z` 86 | 96 / 32 | Defence 60 → 50, city lost six turns later | Keep the Courser. The Crossbowman moves and gets an attack order against the Knight. |

Those were the only two changed decisions in 14,404 frames. Both revised shooter destinations were vacant. Each change also diverted one nearby unit. Neither city's survival can be inferred from that. In 60 simulator games from seed 1, 572,429 lines matched. None gave the unstacking reason. The two traced native decisions exercise the changed path, which requires host observations.
