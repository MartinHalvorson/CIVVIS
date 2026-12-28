# Competitive Civ VI baseline

CIVVIS treats "tournament rules" as two distinct layers:

1. **Official Gathering Storm gameplay.** Every ordinary game mechanic remains
   in scope, including pre-game team rules. This is the deterministic engine
   baseline tracked in [MECHANICS.md](MECHANICS.md) and audited in
   [FIDELITY.md](FIDELITY.md).
2. **Community tournament packages.** League games run Better Balanced Game
   (BBG), Better Balanced Maps (BBM, which replaced Better Balanced Starts),
   Multiplayer Helper (MPH), and a spectator mod. These are versioned mods and
   lobby tools, not one permanent Firaxis ruleset. The Civilization Players
   League (CPL) plays its Premier League 4v4, on a map drafted from a pool.

## Implemented competitive behavior

- Official free-for-all and pre-game team relationships and team victory rules,
  including the alliances teammates may sign and the friendships that keep a team
  from war ([FIDELITY.md](FIDELITY.md)).
- Deterministic seeded games, stock map sizes/speeds, selectable maps and
  victories, full save/restore, fog-filtered observations, and an omniscient
  spectator view.
- Headless agent tournaments, paired-seat evaluation, and replayable action
  logs.
- Ruleset overlays through `--mods`, with reference validation before play, and
  the league's rules mod as a ruleset a game can be started on: its numbers,
  policy cards, governments, beliefs, World Congress and the abilities it
  re-values, not yet the ones it rebuilds
  ([Better Balanced Game](#better-balanced-game)).
- The Gathering Storm world systems a tournament lobby actually configures:
  Ages with both halves of every Dedication, climate change and sea-level
  rise, and random natural disasters on the five-step intensity slider
  (`--disasters 0..4`). The league plays at 0. In the stock game that is its
  Minimal setting, with fewer and milder disasters. BBG takes them out of it,
  all but the eruptions of the three volcanoes that are Natural Wonders.

## The CPL lobby, setting by setting

The table follows the Premier League rulebook of October 2, 2026
([Sources](#sources)): 4v4 on a Standard map. Where CIVVIS has the setting, this
is the flag that pins it.

The league's free-for-all settings were on cpl.gg, read here on 2026-07-25. That
domain no longer belongs to the league and must not be linked. The rows marked
FFA are from that reading, and no current page was found to check them against.

| CPL setting | CIVVIS |
|---|---|
| Game Speed: Online | `--speed online` |
| Limit Turns: By Game Speed | default (`data/speeds.json`; Online is 250) |
| Map size: Standard, for eight players | default (`MapSize::for_players`) |
| City-States: 12 | default for that size (`--city-states` overrides) |
| Disaster: 0 | `--disasters 0`, the game's Minimal; not the default. "Disaster intensity" on the setup page |
| Start Position: Balanced (4v4 and FFA) | `--start-position balanced`, by the script's own rules; not the default — see below |
| World age: New (4v4 and FFA) | `--world-age new`, by the scripts' own numbers; not the default — see below |
| No Barbarians in 4v4; FFA plays with them | `--barbarians on\|off`. "Barbarians" on the setup page |
| Victory Conditions: all but Territorial | default (`--victories` pins a subset) |
| Tribal Villages: on | default (`data/goody_huts.json`) |
| Teams Share Visibility: Yes | implied by `--teams` |
| Start Era: Ancient | default |
| Game Modes: none | default. `--game-modes` opts in to `apocalypse`, `secret_societies` and `monopolies`. Meteor showers and forest and jungle fires still happen under [ordinary disaster rules](FIDELITY.md), though not at setting 0 with BBG's numbers. Apocalypse comets, solar flares and Soothsayer-called disasters stay off. Luxuries still supply Amenities, with no Monopoly bonuses |
| Duplicate civilizations and leaders: allowed | `--civs` may name one twice, and [any of the 77 leaders](FIDELITY.md#a-seat-may-be-given-any-of-the-77-leaders-2026-12-27) in place of a civilization. Seats left open never share one until all 50 civilizations are seated |
| Resources, Strategic Resources, Natural Wonders Density: Standard | what the generator does |
| Temperature, Rainfall, Sea Level: Standard | what the generator does; there is no flag for another value |
| Teamers Start Position: Standard | a BBM setting: whether teams are mixed or face each other as East and West. CIVVIS seats them as the map script does |
| Ridges: Classic; floodplains of at most 8; Break Mountain Clumps; at least 5 attempts | BBM's own map generation, not ported |
| Settler Capture: Capture; City Center yields: Balanced | options its mods add, not ported |
| Smart Timer: Competitive · Turn Mode: Simultaneous | out of scope: sequential engine |
| Trades, alliances, map pins, remaps, bans and drafts | referee policy and client tools, not engine rules |

Starts are spaced by the game's own rule. BBM has its own, map by map: 12 tiles
between players on Pangaea, 15 on Lakes.

| Civ VI | CIVVIS |
|---|---|
| Starts clear of Natural Wonders | `START_DISTANCE_MAJOR_NATURAL_WONDER` 2 and `START_DISTANCE_MINOR_NATURAL_WONDER` 3 |
| City-States placed at the shipped distance | `add_minor_spawns` aims `START_DISTANCE_MINOR_MAJOR_CIVILIZATION` 6 from the nearest major and `START_DISTANCE_MINOR_CIVILIZATION_START` 5 from another city-state, both within `START_DISTANCE_RANGE_MINOR` 3 |
| Major civilizations 10–14 tiles apart | `targeted_layout` aims the shipped `START_DISTANCE_MAJOR_CIVILIZATION` 12 ± `START_DISTANCE_RANGE_MAJOR` 2; 96% of nearest-neighbour distances land in band on the Standard 8-player map |

### The league's maps

The Season 6 pool has nine maps, and each match drafts from it:

| Map | CIVVIS |
|---|---|
| Lakes | `--map lakes`, by the game's script |
| Pangaea, Classic Ridges | `--map pangaea`, by the game's script; BBM redraws one with too much water in its middle |
| Seven Seas | `--map seven_seas`, by the game's script |
| Continents & Islands | `--map continents_islands`, by the game's script |
| Primordial | `--map primordial`, by the game's script |
| Tilted Axis | `--map tilted_axis`, by the game's script; flat only |
| Rich Highlands | `--map highlands`, the game's own Highlands by its script. BBM's variant is the same land with more luxuries, on land and at sea |
| Rich Riverlands | BBM's own: a smaller Rich Highlands with more fresh water; not ported |
| Pangaea Ultima East-West | BBM's own; not ported |

### Three lines are not defaults

The lowest disaster setting, Balanced starts and a New world have to be asked for. Two of them
make the map:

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
  (BBM), which is not ported.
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
civvis play --players 6 --speed online --start-position balanced --world-age new \
  --disasters 0
```

A league 4v4, as near as the game's own rules come to it:

```bash
civvis play --players 8 --teams 0,0,0,0,1,1,1,1 --speed online --map lakes \
  --start-position balanced --world-age new --disasters 0 --barbarians off \
  --spectate
```

In a played game on the site, **8P League 4v4** over Start new game asks for the
same lobby, on one of the seven maps above drawn at random. A link asks for the
map settings with `start_position`, `world_age`, `disasters` and `barbarians`
(`beta/README.md`).

Eighty-four such games between the stock computer players (12 on each of the seven
maps, 2026-12-25) all finished: Science won 74, Diplomacy 9 and Religion 1, at a
median of turn 205 to 216 by map. With the default settings in place of the
league's (Standard starts and World Age, disasters at 2, Barbarians), 24 of the
same 4v4 games on Lakes and on Continents & Islands ended about 30 turns later,
and Science won 7 of them where it had won 20.

## Better Balanced Game

`--ruleset bbg` plays with the numbers of BBG 7.5.1, the version the rulebook
names:

```sh
civvis play --players 8 --teams 0,0,0,0,1,1,1,1 --map lakes --speed online \
    --disasters 0 --barbarians off --start-position balanced --world-age new \
    --ruleset bbg
```

It is a setting of the game, like its map: the save records it, and one server
can play a stock game and then a league one. On the setup page it is the "Better
Balanced Game" box under Mods, off unless asked for, and "8P League 4v4" turns
it on. The numbers are built in from `mods/better-balanced-game/`, which
`--mods` loads as well.

The overlay is written by `tools/civ6_bbg_overlay.py`. It runs the mod's 4,277
SQL statements on a copy of the game's own database, in the order the mod's
manifest gives, compares the result with the stock game table by table, and
writes 1,196 changed numbers. It then reads the overlay back through the rules
audit, which must agree with the modded database on every field it compares
except the ones below.

| In the overlay | Not in it yet |
|---|---|
| Unit Combat Strength, cost, Movement, range, sight, resources and prerequisites | A governor, a leader or a Great Person that the mod rebuilds: 1,227 new rows of `Modifiers`, 160 removed and 90 with another value |
| Every government, and every policy card: 38 that do something else than in the game, 14 new ones and one that is gone | Gold for a Neighborhood that replaces a Farm (Public Transport), which the engine does not have for the stock card either |
| Every belief: 36 that do something else than in the game | What two beliefs give one leader: Kongo's yields from a religion that is not his, and Philip II's cheaper Missionaries |
| The amounts of abilities the mod only re-values: governors, Great People, promotions, unique units, leaders, city-states | |
| Costs and prerequisites of technologies, districts, buildings, wonders and projects | |
| Yields of buildings, improvements, resources, Natural Wonders and district adjacency | Adjacency from the Nubian Pyramid, an oasis and single Natural Wonders |
| Eurekas and Inspirations, tribal villages, disasters at each setting (no droughts, tornadoes or meteor showers at any), government slots, what a raid pays | One Inspiration (Nationalism) with a trigger the engine does not have |
| The game's constants, from `data/parameters.json`: every blow between equals does 30 (the game draws 24 to 35), a free Amenity in every city and one less from the Palace, Amenity levels and their rates, one turn of peace instead of ten, fortifying, what a held capital pays, technologies ahead of the world | A level over Ecstatic, from 8 Amenities, that two abilities ask for. Its rates are Ecstatic's |

An ability is carried when the mod gives it another amount and leaves the rest of
it alone, or takes it away. One that also gets a new part would be stronger or
weaker here than in either game with only half of it, so it stays as shipped.
Eight are carried by the amount although the mod changed something small beside
it, such as who counts as a target; the tool prints them with what is left out,
and fails on one that is not on its list. The notes that the site shows beside a
belief, a card or a civilization state the league's number.

The combat traits of fifteen leaders are carried with their conditions: who has
them, against whom, and which classes of unit. Ba Trieu, Lady Six Sky, Hojo, Philip
II and Ambiorix have less Strength, Menelik II none, the Mapuche 3 against a Golden
Age instead of 10; Tomyris has 3 and from the Medieval Era 5, Barbarossa his 7
against unique units too, Cyrus 3 for every attack instead of Movement after a
Surprise War. Genghis Khan's are for light cavalry and Keshigs, Montezuma's not for
aircraft. Gilgamesh has 1 Strength and 2 Influence for each level of his strongest
alliance in place of Adventures of Enkidu, and a kill pays Alexander Science and
Tamar twice the Faith. Other parts of these leaders are still the game's: Philip's
cheaper Missionaries, Tamar's Faith for Envoys, Lautaro's Loyalty and Appeal, Hojo's
Commercial Hubs and Harbors, and the Culture of Cyrus's Trade Routes. The leaders
only a live game shows (Gorgo, Nader Shah, the other Roosevelt and Suleiman) have no
league numbers, as no league game has them.

A policy card is carried whole. The tool lists every modifier that a card gains,
loses or has under another condition, and fails when no number of ours says it.
What the cards needed in the engine is in effects that only they have, such as
`city_yield_with:campus:science` (Natural Philosophy pays a city that has a
Campus) or `foreign_land_heal` (Battlefield Medicine). "Overseas" is a distance in
the league: Colonial Offices and Colonial Taxes pay in a city 8 or more tiles from
the Capital, on any continent. That is the mod's database. Its text for Colonial
Taxes also promises Loyalty, which no modifier of the card gives.

A government is carried whole too, with the card it leaves behind, and the tool
fails the same way when a part of one is not said:

| Government | What the league changes |
|---|---|
| Autocracy | Its +1 to every yield is for the Government Plaza and the Diplomatic Quarter, not for the Palace; a Monument pays +1 Food and +1 Production in a city with a specialty district |
| Oligarchy | +1 Combat Strength for each promotion in place of +4 for melee units, +40% experience, and +1 Movement for civilians and support units that start at home |
| Monarchy | Renaissance Walls pay +2 Culture in place of Diplomatic Favor |
| Merchant Republic | +1 Movement for ships and embarked units |
| Communism | +1 Production for each Citizen under a Governor; its Science needs a Campus |
| Democracy | Its Trade Routes carry 5 Food, 2 Production and 4 Gold; no faster alliances; 4% more Gold, Culture and Faith in a city with 8 Amenities to spare |
| Fascism | +5 Combat Strength for defenders and Giant Death Robots too, without the war weariness; its card pays outside its own territory |
| Corporate Libertarianism | +5 Combat Strength, 5 Oil, Aluminum and Uranium a turn, +25% Gold with a Commercial Hub and +50% Production toward units with a Harbor, Encampment or Aerodrome |
| Digital Democracy | +2 Tourism from each district, half the Tourism of others, and no loss of Strength |
| Synthetic Technocracy | +100% Production toward the Campus, Harbor, Industrial Zone and Spaceport and their buildings, +50% toward the space race, 10 Power |

That is the mod's database. Its text for Fascism also promises 15% less war
weariness, and the one for Synthetic Technocracy asks a city for an Industrial Zone
and a Campus: no modifier does either. How little a government tolerates others'
Tourism is its own number now: 30% for Communism and Fascism, 40% for the first and
last of the Future era, none for the two democracies.

A belief is carried whole as well, and checked the same way. Nine are the game's with
another amount, and these do something else:

| Belief | In the league |
|---|---|
| Fertility Rites | +1 Food from Wheat, Cattle, Rice and Maize; +2 Housing without fresh water. No Builder and no faster growth |
| Religious Settlements | +20% Production toward Settlers, 2 more tiles for a new city, borders 50% faster. No Settler |
| Divine Spark | The Scientist's point comes from the Campus itself, and a Workshop pays an Engineer's |
| Goddess of the Hunt | +1 Food and +2 Gold from Camps |
| Stone Circles | +1 Faith and +1 Production from Quarries |
| Religious Idols | +3 Faith and +3 Gold from Mines over Luxury and Bonus resources |
| God of Craftsmen | Each improved Strategic source also gives 1 more of the resource a turn |
| Dance of the Aurora, Sacred Path | Tundra Hills no longer count; Woods and Marsh do |
| God of War | A point toward a General, Admiral or Merchant for each of six military, harbor and trade buildings. Nothing for a kill |
| God of Healing | +1 Culture from Fishing Boats. No healing |
| River Goddess | 1 Amenity and 1 Faith. No Housing |
| Initiation Rites | A Warrior, and Faith worth 25% of what each military or support unit cost. Nothing for a camp |
| Lady of the Reeds and Marshes | +1 Production: Marsh, Oasis, three Natural Wonders, and any Floodplains that are improved or under the City Center |
| Goddess of Fire | 3 Faith from a Geothermal Fissure, 1 from Volcanic Soil, 2 from any plot beside a volcano |
| Earth Goddess | From Charming Appeal up, but not in the City Center |
| Tithe, Pilgrimage | 2 a city, and 3 with Theology |
| World Church, Cross-Cultural Dialogue | 1 for every 3 followers in other civilizations' cities. Followers at home pay nothing |
| Work Ethic | +2 Production from a Shrine and +4 from a Temple, whatever the adjacency |
| Religious Community | 5 Gold from a Shrine and 10 from a Temple. Nothing for a Trade Route |
| Zen Meditation | Asks for one specialty district |
| Jesuit Education | The Campus and Theater Square buildings cost 15% less to buy, in Gold too |
| Warrior Monks | Any city of the religion sells them, whoever owns it, and a Shrine is enough |
| Defender of the Faith | +3, for the unit that is attacked |
| Holy Waters | 20 more healing for every unit of the founder on the land of a city of the religion |

That is the mod's database. Its text for Initiation Rites says 30%.

The World Congress is the league's too, 16 of its resolutions
(`tools/civ6_congress.py` reads the mod's database, `data/parameters.json` has ours):

| Resolution | What the league changes |
|---|---|
| Public Relations, World Religion | Never proposed |
| Trade Policy | A: a route sent to the player pays its sender 4 Gold and the player 2. B: 4 Gold less from every route to or from the player, below nothing if need be, and no ban |
| Border Control Treaty | A: tiles cost the player half, and its districts claim no land |
| Urban Development Treaty | B: half the Production toward the district's buildings, and no ban |
| Heritage Organization | B: half the Tourism of the kind of work, not none |
| Mercenary Companies | 50% more or 25% less for soldiers, not double or half |
| Military Advisory | 3 Combat Strength, not 5 |
| When they come up | World Ideology from the Medieval Era; Deforestation, Espionage and Global Energy from the Renaissance; Public Works and Heritage from the Industrial; Arms Control from the Modern. Migration ends with the Renaissance, Border Control and Urban Development with the Industrial. Military Advisory, Patronage, Public Works and Deforestation last to the end |

The computer players' plans name the cards they want, and the names are the stock
game's. In a league game a card the plan does not name keeps its seat while it
measures better than the one that asks for it
(`src/ai/advanced/policies/measured.rs`). On 72 maps, each played from both sides, a
team with this has 4% more Science, 11% more Culture, 5% more Production and 14%
more Gold at turn 180. It wins half of the games, as before.

The mod's options (victory speed, City Center yields, settler capture) are at
their defaults. The computer players still weigh a fight by the game's own die,
whose mean is 29.5 where BBG's blow is 30, and by its two steps of fortifying.

## Remaining tournament-specific gaps

| Layer | Current boundary |
|---|---|
| BBG balance/content | [Its numbers are in, and what about a hundred abilities are worth](#better-balanced-game). Overlay files can change existing data, but many BBG leader, civilization, policy, belief, and wonder changes require the general modifier interpreter in [MODIFIERS.md](MODIFIERS.md). CIVVIS seats 50 civilizations with one leader each, where the game has more than one for several. |
| Balanced starts and maps | The game's own Balanced setting is ported (`--start-position balanced`). It leaves about a 30% spread between the best and worst start of a world. BBM's start scoring and guaranteed yields, remap tokens, and two of the league's nine maps, both BBM's own, remain to be ported. |
| Multiplayer Helper | Lobby validation, dynamic turn timers, ready checks, pause/remap voting, reconnect administration, concede detection, and tournament result reporting are client/server work rather than simulation rules. |
| Turn mode | The authoritative engine is sequential. Simultaneous-turn ordering, dynamic/hybrid turns during war, and network lockstep remain separate protocol work. |
| Event policy | Drafts, civilization bans, disconnect/reload policy, no-quit enforcement, scheduling, and referee decisions belong to a tournament harness, not `Game` state transitions. |

The practical implementation order is therefore: finish the modifier
interpreter and full civilization roster; import the rest of the pinned BBG
release, its abilities;
port the BBM start and map algorithms; then add simultaneous multiplayer and the
lobby/referee workflow. A tournament preset should pin every mod version rather
than silently tracking latest releases, so old matches remain reproducible.

## Sources

- [CPL Premier League rules](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/),
  revised October 2, 2026 — the lobby, the mods with their versions, and the map
  pool.
- [Better Balanced Maps](https://docs.google.com/document/d/1IW7PyGcSt2QLkITqGMa7iuHo8YiwXUAN5RpqAXeHjw0/),
  version 1.39 — its map list, settings and start placement.
- [Better Balanced Game](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/tree/7.5.1),
  tag 7.5.1, MIT licence.
- cpl.gg, the league's site until some time after 2026-07-25, is now an
  advertisement unrelated to it (checked 2026-12-25).
- [Official team overview](https://www.civilopedia.net/en-US/standard-rules/concepts/teams_1/)
  and [team diplomacy](https://www.civilopedia.net/en-US/gathering-storm/concepts/teams_2/).
- Official team victory pages for
  [science](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_3/),
  [culture](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_4/),
  [domination](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_2/),
  [religion](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_5/),
  and [score](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_6/).
