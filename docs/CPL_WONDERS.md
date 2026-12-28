# Natural wonders in Premier League practice

The [Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
calls for 51 eligible natural wonders. The private host loads all 54, then
excludes Bermuda Triangle, Matterhorn and Namib Sand Sea. The 4v4 simulator
applies the exclusions when placing wonders. Loading a ruleset alone does
not select a tournament format.

## Reproduce the comparison

Use a gameplay cache from a [verified private host](CPL_MATCHES.md)
after the mods have loaded. The comparison opens it read-only.

```sh
export CIVVIS_CPL_DATABASE=/path/to/Cache/DebugGameplay.sqlite
python3 tools/civ6_cpl_wonders.py "$CIVVIS_CPL_DATABASE"
python3 -m unittest tools/test_civ6_cpl_wonders.py
```

Run the first command with `--write` after reviewing a mod update. A
changed roster or unsupported footprint stops the export. The tool
compares all 54 records with stock plus Better Balanced Game and writes
only the differences to [the practice overlay](../mods/cpl-practice/features.json).

* 20 new entries carry the footprint, height, adjacency, water, river and
  distance restrictions alongside yields, appeal, movement, sight, defense
  and the feature flags. The [BBM 1.40.1 generator](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/1.40.1/Data/BBS%20Maps/Utility/BBS_NaturalWonderGenerator.lua)
  also checks two southern sea tiles for Gibraltar and river directions
  for Mosi-oa-Tunya.
* Dead Sea and Lake Retba supply fresh water. Pantanal and Torres del
  Paine distinguish a barred flat terrain from its hills. These four
  changes apply only to the practice profile.

This compares the feature records and checks selected placement rules.
The engine uses its own map generator. A shared seed does not reproduce
Firaxis geography. Contextual abilities and scripted events need separate
play tests. The comparison leaves existing effect handlers in place.
