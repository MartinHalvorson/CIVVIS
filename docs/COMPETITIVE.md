# Competitive Civ VI baseline

The **Civilization Players League (CPL)** is CIVVIS's source of truth for
competitive Civ VI rules, mods and tournament conventions. We are working
towards full alignment. For a match, follow the rules for its event and season,
then the general CPL rules where the event is silent. Use the selected mods
for changes to Gathering Storm and the [game's own rules](MECHANICS.md)
elsewhere.

This comparison uses the [CPL Premier League Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
for **4v4**, revised October 2, 2026 and checked December 27, 2026. The
rulebook points to `#pl-news` and `#pl-information-hub` on the
[CPL Discord](https://discord.com/invite/cpl) for updates. We could not verify a current
free-for-all (FFA) rulebook. Check the rules for FFA and duels separately
before applying any team setting.

**Where we stand.** The 4v4 preset matches seat order, team sizes, Online
speed and several map settings. Watched games plan simultaneously. The
[private RHAI fixture](CIV6_LAB.md#private-cpl-practice-against-rhai) loads
the actual mods and checks the draft in Firaxis Civ VI. The largest remaining differences are the [mod list](#tournament-mods),
[map generation](#the-leagues-maps), turn order and [match rules](#match-rules-and-fair-play).

## Which game are we comparing?

| CIVVIS game | What it runs | Difference from Premier League 4v4 |
|---|---|---|
| [Standard AI self-play](../src/bin/gene_screen.rs) | Six independent players on Small Continents, nine city-states, Online speed, all six victories, Deity barbarians | A fixed FFA benchmark. Changing its rules would break comparisons with past results. |
| [8P League 4v4](../web/assets/app_setup.js) in the simulator | Two teams of four, no difficulty bonuses, CPL practice rules and a random flat map from nine choices | Watched games use simultaneous planning. A human plays sequentially. CPL drafts its map and uses a competitive timer. |
| [Paired scrimmage](CPL_SCRIMMAGE.md) | The same starts with the agents swapped between games | Simulator planning and fixed resolution order. Keep both games together. |
| [Private Firaxis lab](CIV6_LAB.md#private-cpl-practice-against-rhai) | The mod pack, nine draftable maps and bonus-free RHAI. Four seats add the CIVVIS controller in one game. All eight use RHAI alone in the control. | The private host skips Expanded art actions, runs AI turns serially in observed games and has no human timer. Its [conduct checks](CPL_CONDUCT.md) cover selected restrictions. |
| [Simultaneous BBG teams](#trying-the-settings) | Each AI plans before seeing opponents move. The engine applies orders in seat order. | Enables several [competitive AI restrictions](#match-rules-and-fair-play). It cannot reproduce a live race to move first. |
| [CIVVIS AI fix](CIV6_WORKSHOP.md#multiplayer) in Firaxis Civ VI | Computer opponents in the host's game | The subscription does not install the CPL mod list or enforce tournament rules. Premier League rules prohibit third-party scripts and macros. Keep AI testing out of player matches. |

An earlier check started two games with **8P League 4v4** on
[build `d1f9f9e09`](https://civvis.ai/github/tree/d1f9f9e0918a56510a58eed31828c30d862bf64c).
Both reported eight majors, twelve city-states, a flat 84×54 map, the BBG
ruleset, all six victories, Online speed, a 250-turn limit and sequential play.
That build predates the practice profile. Read the current game's
`base_ruleset`, `turn_structure` and `seat_cheat_levels` when comparing games.

## Tournament mods

The *Mods* section of the Season 6 rulebook lists these versions and calls
for stable updates during the season. Record the version actually
used for each match. A Workshop ID can stay the same across releases.

| Workshop item | Season 6 | CIVVIS simulator |
|---|---|---|
| [Better Balanced Game](https://steamcommunity.com/sharedfiles/filedetails/?id=2865001760) | 7.5.1 | **Partial.** The [BBG overlay](#better-balanced-game) includes balance values, policies, governments, beliefs and Congress changes. Some rebuilt abilities remain incomplete. |
| [BBG Expanded](https://steamcommunity.com/sharedfiles/filedetails/?id=3533091092) | 2.1 | **Partial.** The practice profile adds [six luxury resources](../mods/cpl-practice/resources.json). Its leader pool is still smaller. The private host verifies 89 eligible leaders including the two personas. |
| [Better Balanced Maps](https://steamcommunity.com/sharedfiles/filedetails/?id=3179425402) | 1.39.5 | **Partial.** [The wonder pool](CPL_WONDERS.md) uses the host database. Starts and yields still use the simulator generator. The private host verifies BBM 1.40.1 and rejects fallback placement. |
| [Multiplayer Helper](https://steamcommunity.com/sharedfiles/filedetails/?id=3307282026) | 1.8.0 | **Missing.** The simulator has no MPH lobby, version check, competitive timer or remap vote. |
| [Better Spectator Mod](https://steamcommunity.com/sharedfiles/filedetails/?id=1916397407) | 1.2.7 | All players must enable it for a broadcast and disable it otherwise. CIVVIS has its own observer view. |

On December 27, 2026, the [BBM listing](https://steamcommunity.com/sharedfiles/filedetails/?id=3179425402)
said 1.40.1 in the title and 1.40.2 in the description. Neither label
identifies the build used in a particular match. Check the installed files
before comparing results. Season 6 requires removing conflicting versions of
the balance, map and helper mods. Extended Policy Cards is optional. Detailed
Map Tacks is disallowed.

## Implemented competitive behavior

- Official free-for-all and pre-game team relationships and team victory rules,
  including the alliances teammates may sign and the friendships that keep a team
  from war ([FIDELITY.md](FIDELITY.md)).
- Deterministic seeded games, stock map sizes/speeds, selectable maps and
  victories, full save/restore, fog-filtered observations, and an omniscient
  spectator view.
- Headless agent tournaments, paired-seat evaluation, and replayable action
  logs.
- Ruleset overlays through `--mods`, with reference validation before play.
  The [BBG overlay](#better-balanced-game) changes gameplay independently
  of team selection and turn order.
- Gathering Storm world systems, including Ages, Dedications, climate change,
  sea level rise and disasters (`--disasters 0..4`). Season 6 uses level 0.
  Stock rules still allow milder disasters at that level. In the
  [BBG overlay](../mods/better-balanced-game/disasters.json) the only
  remaining events at level 0 are eruptions of Eyjafjallajökull, Kilimanjaro
  and Vesuvius.

## The CPL lobby, setting by setting

These are the 4v4 settings from the [rulebook](#sources). The website's
[`startLeagueGame`](../web/assets/app_setup.js) sets only part of the lobby.
It clears a typed seed and selects the regular Future Era, Civ VI leader pool
and standard poles. The ordinary two-team option still groups teammates together.

| Setting | Premier League Season 6 | CIVVIS |
|---|---|---|
| Game | Gathering Storm, Ancient era, Online, speed-based limit | The preset selects CPL practice, Ancient and Online. Online gives [250 turns](../data/speeds.json). |
| Map and cities | Standard, 12 city-states, full city-state pool | Eight players default to Standard and 12 city-states. The same count does not verify the modded roster. |
| Teams | Shared visibility. Playing slots `1 2 2 1 2 1 1 2`, preceded by two spectators if cast | Shared visibility. The [CPL seat order](../web/assets/app_setup.js) option uses the eight playing slots in that order. There are no caster slots. |
| Turns | Simultaneous, competitive smart timer, turn synchronization off | [Simultaneous planning](../src/simultaneous.rs) with seat-order execution when watched. Human seats use sequential turns. No competitive clock. |
| End conditions | All victories except Territorial, BBG requirements | Preset enables Science, Culture, Religion, Diplomacy, Domination and Score. Any one wins. Matching the list does not verify every threshold. |
| Optional rules | No game modes, no barbarians, tribal villages on, disaster level 0 | Same choices from a fresh league preset. Level 0 on stock rules still permits disasters. |
| Starts | Balanced, New world age, standard team placement unless East-West drafted | Preset sets Balanced and New. East-West also enforces team bands on eligible boards and restricts the automatic leader draw. |
| Terrain | Standard resources, strategics, wonder density, temperature, rainfall and sea level. Default wrap, no extra hills | The simulator uses [its own generation](CPL_MAPS.md) with selected BBM settings. |
| BBM options | Classic ridges, at most eight floodplain tiles per cluster, split mountain clumps only, no luxury floor, five or more attempts | No equivalent set of generator controls. |
| Natural wonders | Custom pool of 51, excluding Bermuda Triangle, Matterhorn and Namib Sand Sea | The full preset applies all three exclusions to the 54-entry practice pool. |
| Capitals and settlers | Balanced City Center yields for capitals only, captured Settlers stay Settlers | [Captured Settlers change owners](../src/game/actions.rs) and retain their type. CPL practice teams and simultaneous BBG teams get [Balanced yields](../src/game/city/league_capital.rs) in original capitals only. |
| Leaders | Duplicate leaders and civilizations allowed by the lobby, subject to the draft | `--civs` can repeat a choice and accepts [77 base-game and expansion leaders](FIDELITY.md#a-seat-may-be-given-any-of-the-77-leaders-2026-12-27). The preset uses automatic selection. |
| Seeds | Keep the generated game and map seeds | The simulator supports explicit seeds for repeatable comparisons. The preset asks for a fresh draw. |

Starts are spaced by the game's own rule. BBM has its own, map by map: 12 tiles
between players on Pangaea, 15 on Lakes.

| Civ VI | CIVVIS |
|---|---|
| Starts clear of Natural Wonders | `START_DISTANCE_MAJOR_NATURAL_WONDER` 2 and `START_DISTANCE_MINOR_NATURAL_WONDER` 3 |
| City-States placed at the shipped distance | `add_minor_spawns` aims `START_DISTANCE_MINOR_MAJOR_CIVILIZATION` 6 from the nearest major and `START_DISTANCE_MINOR_CIVILIZATION_START` 5 from another city-state, both within `START_DISTANCE_RANGE_MINOR` 3 |
| Major civilizations 10–14 tiles apart | `targeted_layout` aims the shipped `START_DISTANCE_MAJOR_CIVILIZATION` 12 ± `START_DISTANCE_RANGE_MAJOR` 2; 96% of nearest-neighbour distances land in band on the Standard 8-player map |

### The league's maps

The preset and paired scrimmages offer all [nine Season 6 maps](CPL_MAPS.md).
The private Firaxis host runs the actual BBM scripts. The simulator uses
its own placement, river and yield algorithms. Compare the resulting
boards separately.

| Map | CIVVIS |
|---|---|
| Lakes | `--map lakes`, by the game's script |
| Pangaea, Classic Ridges | `--map pangaea`, by the game's script; BBM redraws one with too much water in its middle |
| Seven Seas | `--map seven_seas`, by the game's script |
| Continents & Islands | `--map continents_islands`, by the game's script |
| Primordial | `--map primordial`, by the game's script |
| Tilted Axis | `--map tilted_axis`, by the game's script; flat only |
| Rich Highlands | `--map rich_highlands` uses Highlands relief and the richer land and sea distribution |
| Rich Riverlands | `--map rich_riverlands` uses a 74 × 46 Standard grid with denser rivers |
| Pangaea Ultima East-West | `--map east_west` separates the front and rear starts of each team and excludes Mali from the 4v4 draw |

### How start position and world age affect the map

Outside the preset, select disaster level 0, Balanced starts and New world age.
The latter two change the map.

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

  Balanced starts improve access to strategic resources and reduce the
  spread in starting quality. Full BBM yield balancing remains a difference
  between the simulator and the private Firaxis game.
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

## Playing without difficulty bonuses

In CIVVIS, choose **No difficulty bonuses** on the difficulty screen for
a duel or a larger game. **8P League 4v4** selects it automatically.
The human plays Prince and the simulator sets every AI to cheat level
zero before dealing starting units. Ordinary Prince against a person
still gives the AI extra yields and experience. Picking a strategy and
choosing a difficulty are separate decisions.

For a two-player practice game against the simulator, run
`civvis play --players 2 --difficulty prince --cheat-levels 0`.
These are practice settings. We have not verified a current CPL duel format.

For **[CIVVIS AI fix](CIV6_WORKSHOP.md)** in Firaxis Single Player, choose
Prince and **Lv 4 (Prince) - No bonuses** in Advanced Setup. Leave strategy
names and open playbooks off for a blind challenge. The mod has its own
difficulty picker. The [isolated trial](CIV6_PLANNER.md#isolated-game-check-on-macos)
checks actual grants and the saved settings. Those checks cover handicaps
only. Assess visibility, legal moves, timing and match results separately.

## Trying the settings

For a watched game with the **4v4 preset**, select AI simulation and
**8P League 4v4**. To play a seat, select single player first. The watched
preset uses simultaneous planning only while the full settings match.
A generic turn-structure field in a browser request has no effect.

For a reproducible AI comparison, use [paired practice](CPL_SCRIMMAGE.md).
For a private comparison in the Firaxis host, use the [lab command](CIV6_LAB.md#private-cpl-practice-against-rhai).

To **study the competitive AI restrictions**, keep the same seats and
opt into [simultaneous planning](SIMULTANEOUS_TURNS.md). CIVVIS
numbers the teams from zero here. Substitute the map and add `--civs` in
playing order for a specific draft.

```sh
civvis play --spectate --players 8 --teams 0,1,1,0,1,0,0,1 \
  --difficulty prince --cheat-levels 0 \
  --shape flat --map lakes --speed online --city-states 12 --ruleset cpl_practice \
  --start-position balanced --world-age new --disasters 0 --barbarians off \
  --turn-structure simultaneous
```

An earlier seat can occupy a tile that a later seat planned to take.
The [driver](../src/simultaneous.rs) counts stale orders it drops. Keep these
results separate from sequential games.

In a separate comparison on December 25, 2026, the stock computer players
finished 84 games across the seven maps then available (12 each). Science won 74,
Diplomacy 9 and Religion 1. Median finishing turns ranged from 205 to 216
by map. With the default settings in place of the
league's (Standard starts and World Age, disasters at 2, Barbarians), 24 of the
same 4v4 games on Lakes and on Continents & Islands ended about 30 turns later,
and Science won 7 of them where it had won 20.

## Better Balanced Game

`--ruleset bbg` loads the [CIVVIS overlay](../mods/better-balanced-game/mod.json)
for BBG 7.5.1. The save records the selection. The setup page offers it under
Mods. **8P League 4v4** adds the practice overlay on top. The [Workshop item](https://steamcommunity.com/sharedfiles/filedetails/?id=2865001760)
is a separate installation for Firaxis Civ VI.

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
Commercial Hubs and Harbors, and the Culture of Cyrus's Trade Routes. Selecting a leader
does not guarantee all of that leader's BBG changes are present.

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

The overlay does not expose the mod's lobby controls for victory speed, City
Center yields and Settler capture. The computer players still weigh a fight by the game's own die,
whose mean is 29.5 where BBG's blow is 30, and by its two steps of fortifying.

## Match rules and fair play

The rulebook's *Map Pool, Bans, Draft*, *Technical remap*, *Remaps* and
*Banned Exploits* sections matter even when every lobby setting matches.

| Season 6 convention | What CIVVIS does |
|---|---|
| Teams alternate map bans until one remains. After round one the two most played maps and eight most played leaders sit out the next round. The leader draft goes through 10 bans, 4 picks, 6 bans and 4 picks. | The [private Firaxis runner](CIV6_LAB.md#private-cpl-practice-against-rhai) checks [drafts](CPL_DRAFT.md), including round history when provided, then verifies the map and all eight assignments. The website preset uses automatic selection. |
| Each team gets a remap token. The host calls a vote on turn 10 if tokens remain. Technical requests must precede that vote and come by turn 10. An approved technical remap costs no token. | The [private verifier](CPL_REMAP.md) tracks tokens and rulings. The AI fixture declines discretionary remaps on both sides. No human votes or staff rulings are inferred. |
| Technical grounds include two starts at most nine tiles apart, a city-state within six tiles, inadequate housing or insufficient expansion room. Highlands, Lakes, both Pangaea variants, Riverlands and Seven Seas require space for four cities including the capital. Other maps require three. Test seven turns of travel and access before Shipbuilding. | The private Firaxis observer checks opening distances, housing, continents, map edges and a conservative set of reachable sites. Early population losses require review. [Paired scrimmages](CPL_SCRIMMAGE.md) check the generated board before playing when `--require-clear-start` is set. |
| A player may keep one conquered city-state in the match. Losing it does not restore the allowance. Further captures must be razed. Liberating a dead civilization is forbidden. | The [team AI](../src/game/city_capture/league.rs) tracks this allowance and avoids another capture after using it. It restricts liberation to living owners after enemy occupation. Avoidance is more conservative than capture followed by razing. |
| City trades and [spy trades](https://cpl.gg/rules/exploits/) are banned throughout. Relic trades are banned before turn 20. Gold per turn is allowed under solvency restrictions. | [AI trade checks](../src/game/city_capture/league/cash_tests.rs) exclude cities, captured spies and early relics from trades and peace terms. They exclude gold per turn entirely because future solvency cannot be guaranteed. |
| No aid or emergency missions. Aircraft cannot exploit priority targeting to destroy anti-air support without taking damage. | [AI tests](../src/game/city_capture/league/tests.rs) cover special sessions and a stricter ban on targeting anti-air support directly. Ordinary attacks on the escort remain possible. |
| CPL bans exploits by default. It allows queued moves but prohibits detaching an escort to bypass zone of control on the same turn. | The engine checks action legality. It does not adjudicate every sequence of actions against the league’s exceptions. |
| A player who desyncs at war gets a pause. Players must repeat their actions after a reload. A team can concede. The winner reports the draft, players, map, result and turn. | Logs and saves help review a match. CIVVIS has no CPL referee, procedure for reassembling a lobby or league reporting system. |

**Scope of the AI checks.** The city-state, liberation, trade, special session
and air targeting checks apply to AI planning in simultaneous BBG team
simulations and CPL practice teams. The [eligibility check](../src/game/city_capture/league.rs)
keeps ordinary single-player games separate. Human orders still follow
the game’s rules. The Firaxis host has a separate [review](CPL_CONDUCT.md).

## Remaining tournament-specific gaps

For the next alignment review, compare the following in order.

1. **Rules and content.** Record the format, season, rulebook revision and
   installed mod versions alongside the game. Check the [BBG exceptions](#better-balanced-game),
   BBG Expanded content, capital yields and victory requirements.
2. **Map fairness.** Compare BBM placement, yields, wonder exclusions and
   technical remap cases on all nine maps. Check rear and front placement
   on East-West and river density on Rich Riverlands.
3. **Match procedure.** Test seat order, bans, simultaneous actions, timer,
   allowed and prohibited moves, remaps and result reporting separately.
   Preserve the event's draft, seeds and turn saves to reproduce disputes.

When CPL changes a rule, update this comparison and the affected tests
together. The [lobby test](../src/game/victory_conditions.rs) checks core
settings, and the [team AI tests](../src/game/city_capture/league/tests.rs)
exercise selected restrictions. Check the actual game state after pressing
**8P League 4v4** as well. A working setup button can still start a different
game from the one the rules describe.

## Sources

- [CPL Premier League rules](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/),
  revised October 2, 2026. See *Mods*, *Game settings*, *Joining the lobby*,
  *Map Pool, Bans, Draft*, *Remaps*, *Game Reporting* and *Banned Exploits*.
- [Better Balanced Maps](https://docs.google.com/document/d/1IW7PyGcSt2QLkITqGMa7iuHo8YiwXUAN5RpqAXeHjw0/),
  version 1.39 — its map list, settings and start placement.
- [Better Balanced Game](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/tree/7.5.1),
  tag 7.5.1, MIT licence.
- [Official team overview](https://www.civilopedia.net/en-US/standard-rules/concepts/teams_1/)
  and [team diplomacy](https://www.civilopedia.net/en-US/gathering-storm/concepts/teams_2/).
- Official team victory pages for
  [science](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_3/),
  [culture](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_4/),
  [domination](https://www.civilopedia.net/en-US/standard-rules/concepts/victory_2/),
  [religion](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_5/),
  and [score](https://www.civilopedia.net/en-US/gathering-storm/concepts/victory_6/).
