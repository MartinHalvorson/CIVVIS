# Private CIVVIS matches under CPL settings

Use the [event comparison](COMPETITIVE.md) to choose the format. AI benchmarks
belong in a private game. The [Premier League rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
prohibits scripts in competition.

## Prepare a match host

From the repository root, run these commands with the Python used for the lab.

```sh
python3 -m tools.civ6_control.cpl fetch
python3 -m tools.civ6_control.cpl check
```

The first command downloads the four releases below from the authors into
`civvis-civ6-cpl` in the home directory. Allow about 2.3 GB unpacked plus
room for each private game. Set `CIVVIS_CPL_DIR` for a different cache.
An existing release is checked and reused. If any file differs, the process
stops and leaves the directory alone. Point at a fresh cache to fetch again.
The second command works offline. Both print the verified file digests, mod
IDs, commit pins and Multiplayer Helper (MPH) configuration updates as JSON.
Compare these receipts across hosts before pooling results.

| Mod | Release | Workshop item |
|---|---|---|
| Better Balanced Game (BBG) | [7.5.1](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/releases/tag/7.5.1) | [2865001760](https://steamcommunity.com/sharedfiles/filedetails/?id=2865001760) |
| BBG Expanded | [2.1](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGameExpanded/releases/tag/v2.1) | [3533091092](https://steamcommunity.com/sharedfiles/filedetails/?id=3533091092) |
| Better Balanced Maps (BBM) | [1.40.1](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/releases/tag/1.40.1) | [3179425402](https://steamcommunity.com/sharedfiles/filedetails/?id=3179425402) |
| Multiplayer Helper | [1.8.0](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/releases/tag/v1.8.0) | [3307282026](https://steamcommunity.com/sharedfiles/filedetails/?id=3307282026) |

Season 6 lists BBM 1.39.5 and calls for stable updates during the season.
These pins select the 1.40.1 release for reproducibility. A Workshop update
can change the files behind an item ID. A cast requires Better Spectator Mod.
Leave it out of these private, unbroadcast games. The [private Mac
host](CPL_ART.md) also isolates Teotihuacan’s registration for games
that draft Spearthrower Owl.

## What each preset sets

The [MPH configuration](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/tree/v1.8.0/configuration)
gives the following overrides. MPH also applies [wonder exclusions in the lobby](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/v1.8.0/ui/hostgame.lua#L868-L876).
The tool reads the mod's own files. A complete lobby also needs the selected
map, defaults, event rules and an in-game check.

| MPH option | Premier League (4) | CPL free-for-all (2) |
|---|---|---|
| Map size | Standard | Large |
| World age and ridges | New, Classic | New, Classic |
| Resources and strategics | Standard | Abundant |
| Capital yields | Balanced | Maximum |
| Barbarians | Off | Off |
| City trading | Off | Off |
| Trading gold and strategics | On, subject to event rules | Off |
| Military alliance | On | Off |
| Event-specific wonder exclusions | Bermuda Triangle, Matterhorn and Namib | No Premier League filter |

The FFA column describes the released preset only. Verify the current event
rules separately. Keep the six-player Continents ladder and all prior results
separate from these matches. Preparing the cache neither changes a running
game nor enables any Steam subscription. Confirm the active mods, players,
teams, settings and bonuses inside the game before accepting a result.

## Play and review a private pair

The [Firaxis lab instructions](CIV6_LAB.md#private-cpl-practice-against-rhai)
cover the game installation, profile isolation, lock and controller setup.
Use the same verified stack for both games. The following example keeps
both sides on immediate gold transfers, a stricter policy than the event's
conditional allowance for gold per turn.

```sh
python3 tools/civ6_cpl_match.py PremierPrivate01 --pair --immediate-gold
```

The program generates a practice draft, runs the CIVVIS and control games,
then compares settings, seats, seeds and the full opening. It refuses to
overwrite a fixture. A technical hold can stop the pair before game two.
If the result needs [conduct review](CPL_CONDUCT.md), retain the records
and exclude the pair from win rates. The observer cannot veto a native
governor move or infer a human player's intent.

For multiple starts or machines, [predeclare the round](CPL_SERIES.md).
The [domestic Amani option](CPL_GOVERNOR_POLICY.md) is a stricter private
experiment. It removes legal city-state assignments for both teams. Keep
these results separate from ordinary Premier practice.

## Simulator coverage

Use `--ruleset cpl_practice` to load the [BBG overlay](COMPETITIVE.md#better-balanced-game)
and the supported [BBG Expanded resources](../mods/cpl-practice/resources.json)
together. The game saves the profile ID. The separate `bbg` setting keeps its
previous resource pool. For example, this runs a short, unassisted 4v4 check.

```sh
civvis soak --games 1 --jobs 1 --turns 30 --players 8 --teams 0,1,1,0,1,0,0,1 \
  --ruleset cpl_practice --shape flat --map lakes --city-states 12 --speed online \
  --turn-structure simultaneous --difficulty prince --cheat-levels 0 \
  --start-position balanced --world-age new --disasters 0 --barbarians off
```

The practice overlay adds Maple, Opal, Papyrus, Penguins, Plums and Pomegranates.
Their yields, land placement weights, valid terrain and features, and the
improvements that connect them come from the active Gathering Storm database
with [BBG Expanded 2.1](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGameExpanded/releases/tag/v2.1).
Opal, Plums and Pomegranates have different terrain lists on hills and flats.
Penguins can appear on land or coastal water. Papyrus gives both production
and science. The simulator also loads the [Expanded roster](CPL_EXPANDED.md)
and [structures](CPL_STRUCTURES.md). Generated maps and the rules for some
abilities still differ from the private game.

To compare the resource file with a new lab run, set `CIVVIS_CPL_DATABASE` to
the path of that game's `Cache/DebugGameplay.sqlite` and run
`python3 -m unittest tools/test_cpl_expanded.py`. This reads the game database
without changing it. Without a database the tests still check the overlay and
its links to the original improvements.

## Compare a private opening

The [private board recorder](CPL_BOARDS.md) keeps the full opening grid
and the twenty seats in each game directory. The pair checks the grid
digest in addition to the seeds and the in-game lobby readings. Keep this
file with the other private match records, away from the players.


[Replay the opening](CPL_REPLAY.md) for a simulator comparison. Use the
[local qualification command](CPL_QUALIFICATION.md) to verify both host
databases, installed versions, settings and the imported starts. The
receipt distinguishes tested maps from maps without evidence.
