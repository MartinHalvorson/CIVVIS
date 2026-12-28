# Premier starting preferences

A private [Premier game](CIV6_LAB.md#private-cpl-practice-against-rhai) loads
the Better Balanced Game, Expanded and Better Balanced Maps rules together.
Use its completed gameplay database to check the simulator's
`cpl_practice` overlay.

```sh
python3 tools/civ6_cpl_bias.py "$CIVVIS_CPL_DATABASE"
python3 -m unittest tools/test_cpl_bias.py
```

After a mod update, run the projection with `--write` in a feature worktree
and review the resulting changes. The checker verifies the full live draft
roster and uses only major civilizations with supported Civ VI mechanics.
Babylon denotes Hammurabi's civilization here. The older city-state has a
separate identifier.

For the simulator's 50 base civilizations, the projection compares ocean
starts, terrain, features, resources, rivers, negative features and custom
placement. It changes 35 civilizations. Kupe's Settler starts on land and
has a tier-one coastal preference. Terrain rows distinguish flat land and
hills. Egypt, Kongo, Gaul, Maya and Scythia keep separate priorities for
different features or resources. Negative rows avoid the listed features
within three hexes.

The simulator scores existing sites. It can place Spain near a reachable
second continent, Australia on a coast, Maya inland, Sweden near tundra and
the Inca near mountains. It uses a six-ring reachable land share as an
estimate for the BBM peninsula score and one mountain terrain for all
climates. A preference may go unmet when no remaining site qualifies.
The Firaxis host uses BBM's actual site search, balancing and redraws.
Additional Expanded leaders need their own gameplay support before they
can enter the simulator draw.
