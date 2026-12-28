# BBG Expanded structures in CPL practice

The simulator loads these structures in the `cpl_practice` ruleset. Use a
[Civ VI Premier seat](CPL_EXPANDED.md) with its drafted leader. The normal
BBG rules and the historical roster keep their own construction menus.

| Civilization or leader | Structure | Unlock | Placement or replacement |
| --- | --- | --- | --- |
| Anacaona | Conuco | Craftsmanship | Grassland, Plains or Tundra, including hills |
| Thule | Hunter's House | From the start | Flat or hilly land, including Woods |
| Taino | Batey | Games and Recreation | Entertainment Complex, excludes Water Park |
| Tibet | Dzong | Astrology | Holy Site |
| Teotihuacan | Pochteca Enclave | State Workforce | Diplomatic Quarter, one per empire, no population slot |
| Austria | Coffee House | The Enlightenment | Zoo, requires Arena |
| Goths | Hlaiw | Astrology | Shrine |
| Swahili | Pillar Tomb | From the start | Monument |
| Ahiram | Royal Tomb | Writing | Library, including free Library grants |

The two improvements require an adjacent bonus or luxury resource and a
gap between copies. The Conuco's terrain bonus can continue beside a
revealed strategic resource after harvesting the original neighbor.
Hunter's Houses count each adjacent Camp and sea resource after Foreign
Trade. Adjacent cold land and Camps or Fishing Boats get their own bonus
once after Sailing. A cold City Center gets its food earlier. Flight pays
Tourism from the Conuco's Culture and the Hunter's House's Faith.

In the combined BBG and Expanded database Papyrus has one Science and one
Production. Penguins provide one Science and one Food. A Camp connects
them on land and Fishing Boats connect them on coastal water next to land.
The simulator applies the terrain and resource placement rules. It does
not reproduce the map script's custom Penguin distribution.

A Coffee House pays Science and Culture for each working district including
the City Center. Its three slots theme for three different creators.
Hlaiw adds Faith and Culture with population. The Pillar Tomb counts owned
districts one or two tiles from the city. Only the thresholds of two and
four have active international trade modifiers. Royal Tomb Science starts
at zero and remembers each Admiral recruited while Ahiram held that city.
Dido keeps the standard Library.

## Movement, combat and purchases

Theodoric's Melee, Ranged, Anti-Cavalry, Siege and Recon units get one
extra movement point when starting within six tiles of a working Hlaiw.
Distance is measured from its Holy Site. Overlapping sites count once.

Trisong's units gain five strength when defending a friendly Dzong. Training
a land unit in a city with a Dzong, an Encampment and a worship building
grants enough experience for a promotion. This uses the normal training
rules, including the cap on multiple sources of free promotions.

Tibet can spend Faith on eligible buildings in a district bordering a
mountain. The twelve district families include Holy Sites, Preserves
and Diplomatic Quarters. They exclude the City Center and Government
Plaza. The mountain must border the district itself. The Dzong's 10%
discount applies to Faith as well as Gold. A supplied host purchase
menu remains authoritative. The inactive Dzong construction callback
grants no Governor title.

## District adjacency

A working Nubian Pyramid adds one point per neighboring tile to a Campus,
Holy Site, Theater Square, Industrial Zone, Harbor or Commercial Hub. The
Suguba gets one Gold per adjacent Oasis. These rules name individual
districts. Replacements have their own adjacency rows.

Nine natural wonders each add one Campus Science per neighboring tile in
BBG. The Premier database adds seven more, plus two Campus Science per
tile of Old Faithful and Bioluminescent Bay and two Commercial Hub Gold
per tile of Salar de Uyuni. The [map exclusions](CPL_WONDERS.md) still
apply. A named adjacency and a generic natural-wonder adjacency have
separate requirements and appear separately in the district breakdown.

## One improvement of each limited type per city

The [Premier rules](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
also prohibit combining two limited improvements by founding a city.
The private Premier database lists City Park, Golf Course, Ice Hockey Rink,
Nubian Pyramid and Open-Air Museum. This is a limit per type. Different
types may coexist.

In team practice, the simulator checks the plots a new city would take.
Pillaged improvements still count. The City Center clears its own plot,
and nearby plots that stay with another city do not count. If extra land
could create a duplicate, the check uses the same border selection as
founding. It applies to settler planning and final orders. It does not
intercept orders in the Firaxis game.

## Verify a resolved private game

Keep the gameplay database outside the checkout. The checks open it
read-only and compare active rows, including the actual trait owners,
prerequisites, replacements and attached modifiers.

```sh
export CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite
python3 tools/civ6_cpl_structures.py "$CIVVIS_CPL_DATABASE"
python3 -m unittest tools/test_civ6_cpl_structures.py tools/test_cpl_expanded.py
python3 tools/harness_share.py --only src/game/city/premier_structures
```

Use `--write` on the first command to refresh the structure entries.
The generator preserves the resource associations tested separately by
`test_cpl_expanded.py`. A new local database also calls for a review of the
conditional effects in `src/game/city/premier_structures.rs`.
