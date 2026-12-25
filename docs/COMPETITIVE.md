# Competitive Civ VI baseline

CIVVIS treats "tournament rules" as two distinct layers:

1. **Official Gathering Storm gameplay.** Every ordinary game mechanic remains
   in scope, including pre-game team rules. This is the deterministic engine
   baseline tracked in [MECHANICS.md](MECHANICS.md) and audited in
   [FIDELITY.md](FIDELITY.md).
2. **Community tournament packages.** Current competitive events commonly use
   Better Balanced Game (BBG), Better Balanced Starts (BBS), Multiplayer Helper
   (MPH), and a spectator/map package. These are versioned mods and lobby tools,
   not one permanent Firaxis ruleset. CPL describes them as community-maintained
   tools used to create a level playing field, while its World Cup uses 4v4 teams
   and a rotating map pool.

## Implemented competitive behavior

- Official free-for-all and pre-game team relationships and team victory rules.
- Deterministic seeded games, stock map sizes/speeds, selectable maps and
  victories, full save/restore, fog-filtered observations, and an omniscient
  spectator view.
- Headless agent tournaments, paired-seat evaluation, and replayable action
  logs.
- Ruleset overlays through `--mods`, with reference validation before play.
- The Gathering Storm world systems a tournament lobby actually configures:
  Ages with both halves of every Dedication, climate change and sea-level
  rise, and random natural disasters on the five-step intensity slider
  (`--disasters 0..4`). Events run their lobbies at a chosen intensity
  rather than off, so this is a pre-game setting a tournament preset must
  pin like any other; `--disasters 0` reproduces a no-disaster lobby
  exactly, leaving only the CO2-driven sea-level rise.

## The CPL lobby, setting by setting

The league publishes the lobby it plays, and every line of it is a pre-game
setting an engine either reproduces or does not. Where CIVVIS reproduces one,
this is the flag that pins it:

| CPL setting | CIVVIS |
|---|---|
| Game Speed: Online | `--speed online` |
| Limit Turns: By Game Speed | default (`data/speeds.json`; Online is 250) |
| Map Size: Firaxis Default for Number of Players | default (`MapSize::for_players`) |
| City States: Firaxis Default for Map Size | default (`--city-states` overrides) |
| All Victory Conditions: ENABLED | default (`--victories` pins a subset) |
| Barbarians ON for FFA, OFF for Teamers | `--barbarians on\|off` |
| Tribal Villages: ENABLED | default (`data/goody_huts.json`) |
| Teams Share Visibility: ENABLED | implied by `--teams` |
| Start Era: Ancient | default |
| All Game Modes: DISABLED | The default leaves all modes off. Use `--game-modes` with a comma-separated selection of `apocalypse`, `secret_societies` and `monopolies` to opt in. Meteor showers and forest and jungle fires still happen under [ordinary disaster rules](FIDELITY.md). Apocalypse comets, solar flares and Soothsayer-called disasters stay off. Luxuries still supply Amenities, with no Monopoly bonuses. |
| Duplicate Civs and Leaders: ALLOWED | seats past the eighth reuse the roster |
| Start Position: Balanced (FFA) | `--start-position balanced`, by the script's own rules; not the default — see below |
| Teamers Start Position: Standard | default, and what every game gets: the stock scripts' own site tests, then a draw by the ground each site stands on (`docs/FIDELITY.md`, "the tests a start site has to pass"). Nothing evens the starts out afterwards |
| Starts clear of Natural Wonders | `START_DISTANCE_MAJOR_NATURAL_WONDER` 2 and `START_DISTANCE_MINOR_NATURAL_WONDER` 3; majors already satisfied theirs (Natural Wonder tiles are not candidates), city-states now do too |
| City-States: placed at the shipped distance | `add_minor_spawns` aims `START_DISTANCE_MINOR_MAJOR_CIVILIZATION` 6 from the nearest major and `START_DISTANCE_MINOR_CIVILIZATION_START` 5 from another city-state, both within `START_DISTANCE_RANGE_MINOR` 3 |
| Major civilizations 10–14 tiles apart | `targeted_layout` aims the shipped `START_DISTANCE_MAJOR_CIVILIZATION` 12 ± `START_DISTANCE_RANGE_MAJOR` 2; 96% of nearest-neighbour distances land in band on the Standard 8-player map |
| Temperature / Rainfall / Sea Level: Standard | not exposed by the generator; these three are at their defaults, so the gap is expressiveness rather than divergence |
| World Age: New | `--world-age new`, by the scripts' own numbers; not the default — see below |
| Smart Timer: Competitive · Turn Mode: Simultaneous | out of scope: sequential engine. CPL now publishes the timer as "Smart Timer: Competitive"; the older "MPH Dynamic" wording is gone |
| Map Pins: DISABLED (MPH) | out of scope: a client annotation, not engine state |
| No Gold or strategic-resource trading, no military alliances | referee policy, not a rule |

### The two map lines are not defaults

Every other unreproduced line above sits at its stock value. These two do not,
so a CIVVIS map is a CPL map only when it is asked to be:

- **Start Position: Balanced.** `civvis simulate --start-position balanced` (and
  `soak`) deals the starts by the Balanced rules of the game's own map script
  ([FIDELITY.md](FIDELITY.md#balanced-and-legendary-starts-2026-12-25)). The
  default stays Standard, which is what a single-player lobby opens on and what
  the live ladder plays. `civvis play` takes the same flag, and the setup page
  has it as "Start position" under Advanced Settings.

  What it changes, over 120 starts for each setting on six-player Continents
  (three map types, flat and globe, read alike):

  | | Standard | Balanced |
  |---|---:|---:|
  | Horses and Iron both within three plots | 5% | 93% |
  | Mountains beside a start | 0.24 | 0 |
  | water plots beside a start | 0.57 | 0.40 |
  | bonus resources within three plots | 4.6 | 3.5 |
  | best-worst spread of site quality in one world | 33% | 30% |

  The name promises more than the script does. It evens out strategic resources
  and the worst neighbours, not yields. League games add a mod for the rest
  (Better Balanced Starts), which is not ported.
- **World Age: New.** `--world-age new|standard|old`, and "World age" under
  Advanced Settings on the setup page, hand the map scripts the number the game's
  own setting does ([FIDELITY.md](FIDELITY.md#world-age-2026-12-25)). Standard is
  the default in the game's lobby and here.

  Over 20 six-player worlds for each, flat Continents: Hills are 33.8% of the
  land on New against 25.2% on Standard, Volcanoes 9.3 a world against 6.2, and
  Mountains 8.1% against 8.4%. The two rings around a start hold 5.5 Hills
  against 4.2.

  This page used to say the setting had been removed from Civ VI and was not to
  be ported. That was wrong: the installed game offers it on 15 map types, in
  `MapSettings.xml` and the scripts themselves.

A league free-for-all map is both together:

```bash
civvis play --players 6 --speed online --start-position balanced --world-age new
```

For a stock 4v4 match, which is a teamers lobby and so plays without
barbarians:

```bash
civvis play --players 8 --teams 0,0,0,0,1,1,1,1 --speed online \
  --barbarians off --spectate
```

## Remaining tournament-specific gaps

| Layer | Current boundary |
|---|---|
| BBG balance/content | Overlay files can change existing data, but many BBG leader, civilization, policy, belief, and wonder changes require the general modifier interpreter in [MODIFIERS.md](MODIFIERS.md). CIVVIS currently ships 8 leaders rather than the full tournament roster. |
| Balanced starts and maps | The game's own Balanced setting is ported (`--start-position balanced`). It leaves about a 30% spread between the best and worst start of a world. Exact BBS/BBM start normalization, remap tokens, and the World Cup map rotation (including Highlands, Seven Seas, and Tilted Axis) remain to be ported. |
| Multiplayer Helper | Lobby validation, dynamic turn timers, ready checks, pause/remap voting, reconnect administration, concede detection, and tournament result reporting are client/server work rather than simulation rules. |
| Turn mode | The authoritative engine is sequential. Simultaneous-turn ordering, dynamic/hybrid turns during war, and network lockstep remain separate protocol work. |
| Event policy | Drafts, civilization bans, disconnect/reload policy, no-quit enforcement, scheduling, and referee decisions belong to a tournament harness, not `Game` state transitions. |

The practical implementation order is therefore: finish the modifier
interpreter and full civilization roster; import a pinned BBG release as data;
port the BBS start and map algorithms; then add simultaneous multiplayer and the
lobby/referee workflow. A tournament preset should pin every mod version rather
than silently tracking latest releases, so old matches remain reproducible.

## Sources

- [Civilization Players League](https://cpl.gg/) — current competitive community
  and its maintained mod stack.
- [CPL in-game rules](https://cpl.gg/rules/in-game-rules/) — the published lobby
  settings tabulated above.
- [Civ VI World Cup](https://cpl.gg/civilization-world-cup/) — 4v4 format and map
  rotation.
- [Official team overview](https://www.civilopedia.net/en-US/standard-rules/concepts/teams_1/)
  and [team diplomacy](https://www.civilopedia.net/en-US/gathering-storm/concepts/teams_2/).
- Official team victory pages for
  [science](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_3/),
  [culture](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_4/),
  [domination](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_2/),
  [religion](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_5/),
  and [score](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_6/).
