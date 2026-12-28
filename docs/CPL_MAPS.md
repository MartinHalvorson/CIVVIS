# Premier map pool

The [private league draft](CPL_DRAFT.md) uses the nine maps from the
[Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/).
The [Firaxis host](CIV6_LAB.md#private-cpl-practice-against-rhai) runs the
installed Better Balanced Maps scripts. The simulator uses independent
seeded generation. A matching seed number does not imply matching terrain
between the two engines.

| League map | Simulator identifier | Standard grid |
|---|---|---|
| Pangaea | `pangaea` | 84 × 54 |
| Lakes | `lakes` | 84 × 54 |
| Seven Seas | `seven_seas` | 84 × 54 |
| Primordial | `primordial` | 84 × 54 |
| Tilted Axis | `tilted_axis` | 84 × 54 |
| Continents and Islands | `continents_islands` | 84 × 54 |
| Rich Highlands | `rich_highlands` | 84 × 54 |
| Rich Riverlands | `rich_riverlands` | 74 × 46 |
| Pangaea Ultima East-West | `east_west` | 84 × 54 |

## City-state spacing

On generated Premier 4v4 maps, the simulator checks each city-state site
against the actual starting Settlers. A city-state within six tiles of
a Settler moves to the nearest eligible plot at least seven tiles from
every major. The replacement also leaves at least four tiles to other
city-states, including pending sites. If the map has no room, the
[opening review](CPL_SCRIMMAGE.md) records the conflict. Use
`--require-clear-start` to withhold that pair. [Imported boards](CPL_REPLAY.md)
retain the original placements.

## BBM variants

With [the verified BBM cache](CPL_MATCHES.md), compare the input settings
in `Data/BBS Maps/` and the assignment rules in its `Utility/` folder.

* Rich Highlands keeps Highlands relief and uses the normal resource
  generator's luxury and sea bonus settings. Ordinary Highlands limits
  these. The two can be compared on the same terrain seed.
* Rich Riverlands uses the smaller dimensions in `rich_riverlands.lua`.
  It keeps the selected profile for the number of continents, religion
  limit and wonder count. Rivers are traced downhill from hills first,
  then from other land. The simulator uses two whole hexes for the source
  separation and a ceiling of one river edge per plot on a landmass.
* East-West uses the central land and water distribution in
  `pangaea_ultima.lua` as generation targets. CIVVIS connects the central
  bands directly before relief and removes isolated islands. Under the
  uncast 4v4 practice setup each team's first two seats take the back
  line. On Standard, they start over 17 columns from the middle. The
  remaining two seats use the front band 5 to 11 columns from the middle.
  If all four teammates share a continent, the generator looks for a
  site on a second continent in the same band. A replacement must have
  fresh water and remain ten or more tiles from every other major.
  Unresolved starts stay on the technical remap list.
  Each pair can exchange starts to fit its leader preferences. The map
  seed determines which side starts in the west. The automatic draw
  leaves out both Malian leaders. Coastal leaders can only be drawn for
  the rear. A manual roster keeps the requested choices. The watched
  league preset requires eligible seats and the scrimmage records any
  ineligible leader or starting column in its opening review.

The simulator does not reproduce BBM's full sequence of redraws, river
smoothing, mountain corrections or last-mile yield balancing. Check the
actual opening before accepting a game for a comparison. A technical
remap is a property of the drawn board. It can differ between engines.

## Starting resources

Generated Balanced Premier 4v4 starts use the resource checks in BBM
1.40.1's [CleanSpawnTile](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_SpawnBalancing.lua#L127-L158)
and [ApplyGaranteedStrategics](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_SpawnBalancing.lua#L1552-L1656).
The simulator clears resources under the Settlers and tries to move
each one three tiles away. It removes late strategic deposits within
two tiles. Horses and Iron get a walkable site in the first two rings
if possible, with the third ring as a fallback. When Niter, Coal, Oil,
Aluminum or Uranium is absent within five tiles, the generator tries
the fourth ring and then the fifth.

BBM can flatten hills or clear features to make room. The simulator
keeps the terrain, features, villages and other deposits intact. A
relocation or placement can fail if no legal plot remains. Imported
openings keep every host resource.

The [BBM luxury check](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_SpawnBalancing.lua#L1014-L1073)
aims for two or three luxury deposits within three tiles and at most
seven more in rings four through six. It counts deposits on water too.
The simulator adds missing luxuries only on eligible land in rings two
and three. It uses the destination continent's original land luxuries
and keeps second-ring Turtles on reefs. It runs this step after strategic
placement so that scarce Horses and Iron keep their legal sites.

## Housing on the coast

On a flat Balanced 4v4 practice map in this pool, the simulator checks each
starting site after assigning civilizations and before revealing the map.
For a dry coast it tries one short river between two land tiles, with one
end at the sea. Australia's saltwater placement keeps its coast unchanged.
The same check applies to both teams, including human players. It uses no
random draw and gives no player a housing modifier. Imported openings
keep the river edges and Settler positions recorded by the host.

This follows the coastal water step in Better Balanced Maps 1.40.1
([when to add a river](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_SpawnBalancing.lua#L643-L678),
[which bank to use](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_MapUtils.lua#L3029-L3125)).
If a site cannot hold a city or a dry coast lacks a suitable bank, the
generator checks adjacent plots before deploying the Settlers. A substitute
must keep the same continent, terrain type, coastal status and East-West
role, have two complete rings and stay at least ten tiles from every other
major. It cannot contain a resource, improvement or natural wonder. The
generator prefers existing fresh water, then more passable land next door.
Site selection leaves the draft intact. If no neighbor qualifies, the
original site remains in the review. This local fallback is a simulator
approximation of BBM's [starting site checks](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBM_MapUtils.lua#L1303-L1329).

An island or narrow peninsula can still lack a suitable bank. The
[scrimmage review](CPL_SCRIMMAGE.md) checks the actual housing after
generation. Keep reviewing flagged starts before playing. Desert oases
and the rest of BBM's start balancing are separate.
