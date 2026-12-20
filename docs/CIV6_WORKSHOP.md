# CIVVIS Rivals for Civilization VI

**Rivals** is the standalone Workshop build. Civ VI runs the strategy scripts,
evaluates the priorities and executes the moves. The subscription contains
everything those opponents need. The desktop Hot Seat controller is separate.

## Playing

The build instructions below create an item for testing. Publication and a
successful subscribed game still need confirmation before linking a public listing.

1. On the **CIVVIS Rivals** Workshop page, choose **Subscribe** while Civ VI is closed.
2. Launch Civ VI. Check **Additional Content → Mods** if Rivals isn't enabled.
3. Start a **new single-player game** or a **local Hot Seat game** with computer
   opponents. A six-player game with all victory types enabled in Gathering
   Storm gives five AI seats room for all five specialties.

Play Now uses mixed rivals. In **Create Game → Advanced Setup**, choose
**CIVVIS Rivals** to practice against one style or pick **JackOfAllTrades** for
a table that adapts to its own strengths. Impossible victory paths drop out.
The normal difficulty setting still applies. Rivals adds no bonuses. It leaves
human, minor and network players alone. Use one major AI overhaul at a time
and keep Rivals enabled while playing a save that uses it.

**Reports → CIVVIS Rivals** opens a comparison with CIVVIS tournament games.
The shaded bars show the middle half of recorded wins of each type, scaled
to the selected speed. The gold mark shows the current turn. Hover for sample
sizes. Use the arrows for strategy guides. To see decisions by opponents you
have met, enable **CIVVIS open playbooks** in Advanced Setup. Each page
explains the most recent decision and lists up to three changes. This is
off by default. A change of local player closes the panel.

## What opponents do

| Playbook | Opening | Later priorities |
| --- | --- | --- |
| HolyRoller | Astrology, Holy Site, Great Prophet | Temples, Apostles and defending a threatened majority |
| TouristTrap | Four-city core, theaters and writers | Museums, Flight, Computers and tourism |
| MoonshotMaven | First Campus, libraries | Industry, Rocketry, Spaceports and launch projects |
| SwingVote | Explore, earn envoys and build influence | Favor, competitions and a coastal Statue of Liberty bid in Gathering Storm |
| SiegeTheDay | Assemble melee and ranged units | Siege support, original capitals and air power |

Rivals adapts the [CIVVIS roster](../src/strategies.rs) and decisions from
[early expansion](../src/ai/advanced/early_settler_floor.rs), the
[ForwardSettle payback test](../src/ai/advanced/no_city_limit.rs), the
[cultural core](../src/ai/advanced/culture_core_ends_expansion.rs),
[religious campaign](../src/ai/advanced/religion_seat_fields_apostles.rs),
[diplomatic wonders](../src/ai/advanced/diplo_wonder_claim.rs) and
[victory defense](../src/ai/advanced/victory_heuristics.rs). These are native
Civ VI preferences. They influence research, construction and force composition.
Civ VI controls exact queues, movement, targeting and votes. The simulator's
ratings describe the source strategies. Rivals needs its own in-game benchmarks.

At build time the compiler reads five [Elo tables](ELO.md) and their recorded
pool games. Two-player games use the Pangaea duel reference, others use
six-player Continents, with separate samples for available combinations of
disabled victories. These are reference distributions. Custom maps and
victory settings may differ. Outcomes with fewer than 30 wins get no timing
estimate. A reference window can increase the weight of a public warning,
such as a Moon landing. It can't trigger a counter by itself.

The planner reads a seat's own assets and public standings for civilizations
it has met. It chooses a long-term objective and at most one support priority.
City defense can temporarily replace the main objective. Once all religion
slots are taken, rivals without a religion leave the Prophet race. After
the opening, a land unit on visible, unclaimed fresh water four to six tiles
from home can trigger an expansion bid. The planner compares the expected
return with the settler's cost and remaining turns. Civ VI chooses the site.
Saved player properties hold commitment, defense memory and recent decisions.
Civ VI asks which lists to apply through the same `Call Lua Function` condition used by
`DLC/PolandScenario/Data/PolandScenario_AI.xml:13` and
`DLC/PolandScenario/Scripts/PolandScenario.lua:599-607`.

## Building and checking the item

These commands are for maintainers. Players need only the subscription.

```sh
python3 tools/civ6_control/workshop.py vdf ~/CIVVIS-Rivals --note "Rivals test"
python3 tools/civ6_control/workshop.py verify ~/CIVVIS-Rivals/content
python3 -m unittest discover -s tools -p 'test_civ6_workshop*.py'
lua5.1 tools/civ6_control/mod/workshop_rivals_test.lua
```

`vdf` puts the mod under `content/` and keeps the cover and SteamCMD item
file beside it. `build OUT` produces the content folder alone. Both default
to Rivals. Use `verify OUT --cache PATH_TO_CACHE` with the game's debug
databases to exercise the SQL on in-memory copies. The check substitutes
unique test IDs for Civ VI's hash function. This proves the database
relations, not in-game execution.

1. From the publishing account, use `steamcmd +login STEAM_ACCOUNT +workshop_build_item "$HOME/CIVVIS-Rivals/workshop_item.vdf" +quit`.
   The first item is private. Save the returned ID and pass `--item ID` to
   `vdf` for future updates. Check visibility after each upload.
2. Subscribe to the private item with no local copy or desktop controller.
   Check the default game and a second game with religion and diplomacy off.
   Confirm the setup options, the Reports button, the chart and the absence of
   unknown rivals. Save and reload, then check that playbooks still work.
3. With AI logging enabled, run `verify OUT --logs PATH_TO_LOGS` on the
   subscribed folder. Look for the mod actions in `Modding.log` and
   `CIVVIS_…` strategies marked `Following` in `AI_Victories.csv`. Compare
   seat IDs to the lobby. A mod listed under Additional Content alone proves
   only discovery. Check `Database.log` and `Lua.log` where available.
4. Test a local Hot Seat handoff. The report must close. Compare fresh games
   against the same seeds and difficulty without Rivals before claiming
   changes in win rate. Publish only after the private item passes.

## Desktop Hot Seat companion

The [desktop game](CIV6_HOTSEAT_RELEASE.md) sends individual orders from
`civvis_orders` to human Hot Seat slots. It retains its own mod ID and its
checks for a live controller. The two items cannot substitute for each other.

`workshop.py build OUT --companion` and `workshop.py vdf OUT --companion`
package that bridge. When a manual lobby finds the companion, the controller
publishes per-seat settings to its shared SQLite file. The loader reads the
settings at load. With no live controller it stays quiet. The helper commands
`publish`, `where`, `sideload` and `unsideload` concern the companion alone.
`sideload` writes the DLC directory and needs the game's install permissions.
Rivals never needs these operations.

The companion ID is `97b8710f-3812-446d-b95c-c4dbb8543746`. Its scripts
cover seats 0–5 and use `workshop_loader.lua` to load each seat's rows
from the shared settings database. The build fixes the seat number and
`RequireHarness`. The manual lobby removes an old controller DLC copy
to prevent two versions replacing the same screens. Front-lobby or
see-through modes still use the controller's install path.

For the companion's local Hot Seat probe, the existing
`~/civvis-civ6-runs/hotseat/workshop-tools/run_workshop_probe.sh TAG [TURNS]`
sets up two players with a stand-in in seat 0. Seat 1 takes orders only if
the companion read its settings. That local probe tests the desktop bridge.
Use the native AI log check above for Rivals.
