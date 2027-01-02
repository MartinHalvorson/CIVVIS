# AI bonus levels for real CIVVIS Hot Seat games

> **Playing in Civilization VI with the Steam Workshop mod?** You do **not**
> need any command below. Subscribe to **CIVVIS AI fix** (normal Civ VI rules —
> no modded units or balance changes, 100% offline, not an LLM), pick your
> opponent lineup under **Choose AI**, and set the opponent bonus tier in
> **Advanced Setup → CIVVIS bonuses** (try **Lv 4 (Prince) - No bonuses** first
> — CIVVIS is proven beating Lv 8 Deity with zero AI bonuses — or scale up to
> Deity Lv 8 and beyond to Lv 10). See the
> [Steam Mod: CIVVIS AI fix bonus guide](https://civvis.ai/steam-mod-civvis-ai-fix/#bonus-levels)
> or [CIV6_WORKSHOP.md](CIV6_WORKSHOP.md#choosing-an-ai-difficulty). The
> sections below document the command-line flags used by maintainers and
> automated test harnesses.

CIVVIS plays its agent through a human slot in the real Civilization VI
engine. Choosing Deity in the lobby does not make that agent a Deity AI:
the shipped high-difficulty modifiers require a computer-controlled player.
Use the agent bonus setting to give an agent the advantage without turning
that seat over to Firaxis or changing your own settings.

```sh
python3 tools/civ6_hotseat.py --duel --agents holy --agent-cheat-level 4
python3 tools/civ6_hotseat.py --players 4 --agents holy,jack,tourist --agent-cheat-level 4,0,2
```

Levels run 0 to 6 on the scale of cheating ([CHEAT_SCALE.md](CHEAT_SCALE.md)):
4 is Deity, and 5 and 6 are Lv 9 and Lv 10, the two steps past Deity that the
game has no difficulty for.

A single level applies to all CIVVIS seats. A list follows CIVVIS seat order:
the second example gives LeapOfFaith Deity bonuses, JackOfAllTrades none, and
the third agent Emperor bonuses. Human and Firaxis AI rows are skipped. The
lobby's `--difficulty` stays independent, including for Firaxis AI. Levels
are fixed at game creation. A CIVVIS-recorded save restores them and doesn't
reattach the opening grants. Off is the default.

## In a Single Player game

A game played through CIVVIS's own seat (`civ6_play.py`, the ranked-game harness) and a
game whose computer players are CIVVIS (`civ6_solo.py`) can each use AI bonuses.
For new games, use the normal difficulty numbers from **1 (Settler)** through
**8 (Deity)**. `--civvis-difficulty` sets the original human controller.
`--ai-fix-difficulty` sets the Workshop opponents or the full engine seats
in an automated Single Player game. Either works on its own.

```sh
# Play the human seat through the CIVVIS engine with Deity bonuses.
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY --civvis-difficulty 8
# Play both CIVVIS sides on King, next to regular Deity opponents.
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY \
    --rival-mods civvis-ai-fix --ai-fix-lineup split --ai-fix-difficulty 5 --civvis-difficulty 5
# Match the estimated level of RHAI opponents on Deity.
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY --rival-mods rhai-5 --cheat-level match
# Match the level selected for all CIVVIS AI fix opponents.
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY --rival-mods civvis-ai-fix --ai-fix-difficulty 6 --cheat-level match
# Let the full engine play seats 2 and 4 on Settler, seat 0 on King, and leave the other rivals on Deity.
python3 tools/civ6_solo.py --seat0-engine --seats 2,4 --difficulty DIFFICULTY_DEITY \
    --ai-fix-difficulty 1 -- --civvis-difficulty 5
# Every computer player a step past Deity, two of them played by CIVVIS.
python3 tools/civ6_solo.py --seats 1,3 -- --rival-cheat-level 5
```

- `--cheat-level match` follows the highest opposing level, including the
  Firaxis seats in a split game. When matching a standard AI or using
  `--civvis-difficulty`, the controller gives up the normal human difficulty
  adjustments to combat, experience, garrison loyalty and camp gold.
- With `civ6_solo.py`, `--seats` chooses exactly which rivals the full
  engine plays. Omit `--rival-mods civvis-ai-fix` in this mode. Use
  **Advanced Setup → CIVVIS bonuses** for a game you start yourself with
  `--person`. Pick the level before starting the game and keep the same
  settings when loading that save. Version 9 requires an Ancient Era start.
  An idle Workshop install can stay in place. After an automated game with
  an explicit level, `solo-readback.json`
  records each engine seat's level and first turn with an applied CIVVIS
  order. Exit code 2 means a bonus or seat could not be verified, including
  a seat that never moved during a short continuation.
- The original step numbers still work. `--cheat-level 0` leaves the CIVVIS seat alone,
  1 means King, 4 means Deity and 5 or 6 extend beyond Deity. The original
  `--ai-fix-bonuses` accepts raises only. Use the new flags to select a lower level.
- For `rhai` and `rhai-5`, `match` adds one estimated step on the
  [CIVVIS scale](CHEAT_SCALE.md#ai-mods-on-the-scale). On Deity this gives
  CIVVIS the level 5 package. RHAI uses different effects such as cheaper
  upkeep and upgrades. Use `--cheat-level 4` for just the Deity bonuses, or
  `--rival-mods rhai-5-fair` to play the variant without AI-only bonuses.
- `--rival-cheat-level N[,N...]` raises the computer players, whoever plays them. They
  have their difficulty's bonuses from the game, a CIVVIS one too, so only the steps
  past them are given, and a level at or below them is refused.
- In a direct bonus game the original controller uses the live ocean opening
  for an embarked Settler that cannot find land. This lets Kupe sail with an
  escort before founding the capital. The summary records the added strategy
  in `forced`. An explicit selection, exclusion or screen of the voyage
  family takes precedence.
- The ranked-game loop reads `CIVVIS_CHEAT_LEVEL` from the policy file at each game.

Such a game is off the record: its folder is marked before it starts, and neither the
ladder nor a page read from it counts it. The ranked-game loop names it `civvis-bonus-…`. The bonuses are given as the new game is made,
before anybody moves. The state export carries the chosen `bonus_difficulty` (1–8) and any nonnegative
`cheat_level` steps, and the engine's board plays by it. The run says what each seat was given
(`[bonuses]` lines), and its summary keeps what was asked for beside what the game took
(`ai_bonuses`). The game exports the board automatically for these checks.
An incomplete placement, a script failure or a missing civilian grant for a city
observed in the new game makes `took` false. A loaded game keeps its existing
bonuses. If nearby tiles are full, the game remembers which Settlers and
Builders still need space and retries on the founder's following turns.
The check skips grants completed before the save and still flags an
outstanding placement until it succeeds.

If Steam still supplies [version 8](CIV6_WORKSHOP.md) (build `a9829bfa8524`),
the controller supplies the missing bonus scripts for a game launched with
`--ai-fix-difficulty` or `--ai-fix-bonuses`. It leaves Steam's files and
the old strategy scripts alone. Use the same flags to resume a saved game.
The old report has no bonus badge, so check `ai_bonuses` in the run summary.
A newer copy with the picker uses its own files. If the download is incomplete,
let Steam finish the update before trying again.

For ordinary Single Player, start the companion before Civ VI. Alongside
the seven-file version 8 it adds the visible picker to **CIVVIS Single
Player**. This uses the same saved choice and scripts as the newer AI fix.
Leave the helper enabled when loading the game. The app checks the level
the game reports applying or loading for each rival. It reports
a mismatch in the window and clears the previous game's confirmation on
load. On a later launch with the updated Workshop item the companion
removes its own helper and uses the item's scripts.

## In the Steam mod

In a new game choose a CIVVIS lineup and **Advanced Setup → CIVVIS bonuses**.
Recent Workshop releases (v10 and later) support Ancient through Information
starts in Single Player and Hot Seat. In network games the host can opt in
under **Choose AI** in game options. Network play is experimental. See
[Choosing an AI difficulty](CIV6_WORKSHOP.md#choosing-an-ai-difficulty).

Choose **Lv 4 (Prince) - No bonuses** for the base CIVVIS AI. It stores
the difficulty in the save without attaching any AI bonuses. **Prince with
Firaxis bonuses** keeps the old Prince choice, including on older saves.
**Match game difficulty** gives CIVVIS opponents nothing up to Prince and the
game difficulty's own amounts from King on. Single Player overwrites
individual Computer difficulty rows when launching. For that choice and for
an explicit level from Settler through Deity, `CivvisOpening.sql` checks the three AI-only
starting-unit rows for each regular era and the seven core difficulty
effects before moving them to the gameplay script.
If a rules mod removed one, the original rows stay in place. Otherwise
Firaxis opponents receive the original modifiers and their own starting
units. CIVVIS opponents get the selected amounts. The common starting units,
minor civilizations and human settings are outside this override.

Standard Rules adds one random technology and civic boost per step from
assisted Prince (one of each) to Deity (five of each). Both expansions remove those
boosts. Use `--ruleset RULESET_STANDARD` or `--ruleset RULESET_EXPANSION_1`
for a Single Player run with Standard Rules or Rise and Fall. The default
is Gathering Storm. Older `lv5` to `lv8` saves use their
original increases. The `ai1` to `ai8` choices set an exact native level.
The separate `fair4` choice is the unassisted Prince game.
The companion app and the mod use the same assignment of computer seats.

## What the engine gets

The table uses the original step numbers and Ancient Era units. Selecting
**Prince with Firaxis bonuses** or matching a Prince AI gives the first
step of yields and XP. The legacy step 0 for a Hot Seat agent still means off.

| Level | Preset | Science, culture, faith | Production, gold | XP | Combat strength | Extra warriors | Extra settlers, builders with the first cities |
| --- | --- | --- | --- | --- | --- | --- | --- |
| — | Settler, Chieftain, Warlord | — | — | — | — | — | — |
| — | Lv 4 Prince, no bonuses | — | — | — | — | — | — |
| 0 | Prince AI | +8% | +20% | +10% | — | — | — |
| 1 | King | +16% | +40% | +20% | +1 | 1 | 0, 1 |
| 2 | Emperor | +24% | +60% | +30% | +2 | 2 | 1, 1 |
| 3 | Immortal | +32% | +80% | +40% | +3 | 3 | 1, 2 |
| 4 | Deity | +40% | +100% | +50% | +4 | 4 | 2, 2 |
| 5 | Lv 9 | +48% | +120% | +60% | +5 | 5 | 2, 3 |
| 6 | Lv 10 | +56% | +140% | +70% | +6 | 6 | 3, 3 |

The yields are what the game pays its own AI at that level, read from real games
([the readings](fidelity/native-difficulty-yields-2026-12-24.json)). Until
2026-12-24 each was one step (8% and 20%) lower, so a CIVVIS seat given "Deity"
made less than Civ VI's own Deity AI. See the [combat XP measurements](fidelity/native-difficulty-xp-2026-12-25.json)
for the additional 10% at each AI difficulty from Prince up.

The four combat values come from the game's own previews, preserved in the
native readbacks for [Deity](fidelity/native-deity-combat-2026-11-05.json) and
for [every rung](fidelity/native-difficulty-combat-2026-12-23.json). Lv 9 and
Lv 10 are not in the game: each shipped per-step amount is carried one and two
steps past Deity (`data/cheat_scale.json`, the same numbers the simulator
plays by). The engine
grants random Eurekas and Inspirations only in rulesets that leave the
corresponding AI modifiers linked to the major-civ trait. In particular,
Gathering Storm removes that link. No extra map vision, smarter policy,
city-state walls, changes to barbarians, or human difficulty penalties are
part of this agent package.

In Hot Seat, the agent bonus actions load only for a nonzero agent level. The SQL clones
the native effect types and fixes each amount to its selected level instead
of reading the lobby difficulty. In a scripted Hot Seat game, Lua attaches them to the selected agent on its first turn. Opening warriors use
the engine's valid-hex placement, with unplaced warriors deferred to a turn when
the seat has a capital. The extra Settlers and Builders come as the game gives
them to its own AI (`OnDistrictCreated`): one of each beside every city the seat
founds, until it has had its level's number. A row raised past its difficulty
has the first ones from the game, so CIVVIS's come with the cities after those. A
persisted level, city count and pending count prevent duplicate grants.

Until 2026-12-24 the Settlers and Builders were clones of the first-city units of
Fertility Rites and Religious Settlements. A clone attached before the seat has a
city gives nothing: the CIVVIS Lv 9 seat of `solo-20261225T062443Z` founded its city on
turn 1 and got neither. Results from games before that date are of seats without
them.

## The quick game: fair play by default

The CIVVIS window's quick game (`civ6_hotseat.py --manual-lobby --front-lobby
--quick-game`) sets CIVVIS's single-player table (`QUICK_TABLE`: Small Continents,
six players, Online, Deity, no game modes) and stamps `CIVVIS_QUICK_TABLE`,
but attaches **no AI cheats or difficulty bonuses** to CIVVIS seats by default
(neither `CivvisHotseatHandicap.lua` nor `CivvisHotseatHandicap.sql` is
installed unless `--agent-cheat-level` is explicitly requested). At Prince
through Deity, every participating row is set to the table's Difficulty so
CIVVIS and the human player share identical human-slot rules (`+0` combat
strength, `+0%` yield bonuses, `+0` extra starting units; any Firaxis AI row
still plays at the selected Difficulty). At Settler, Chieftain, or Warlord,
`CivvisFrontLobby.lua` clamps CIVVIS Human rows (`SS_TAKEN`, `id ~= 0`) to
`DIFFICULTY_PRINCE` so Civ VI's `PLAYER_IS_LOW_DIFFICULTY_HUMAN` modifiers
(`Base/Assets/Gameplay/Data/Leaders.xml:1468-1481, 5950-5955`) never grant
CIVVIS low-difficulty combat or XP bonuses. Explicit `--agent-cheat-level`
(and the `"row"` sentinel in `CivvisHotseatHandicap.lua` /
`install.without_unseated_row_bonuses`) remains available for opt-in handicap
experiments.

The initial, experimental control is for scripted Hot Seat launches with an
Ancient Era start. The desktop app and the manual lobby do not expose this option yet;
the Steam mod has [its own](#in-the-steam-mod). The desktop control should sit on each CIVVIS row near the
agent picker (display `AI bonuses · 4 Deity`), with an optional apply-to-all.
Do not make this a hidden change to the game's difficulty box or to LeapOfFaith
itself.

## Raising Civ VI's own AI past Deity

`--firaxis-cheat-level` is for the rows Civ VI's own AI plays (an unattended
table's seats after `--civvis-seats`, a person's table's `--firaxis-seats`).
Such a row already has the bonuses of its difficulty from the game itself, so
only the steps past them are attached:

```sh
# Two CIVVIS seats against four Lv 9 Firaxis AIs.
python3 tools/civ6_hotseat.py --players 6 --civvis-seats 2 \
    --difficulty DIFFICULTY_DEITY --firaxis-cheat-level 5
# One Lv 9 and one Lv 10 Firaxis AI, in row order.
python3 tools/civ6_hotseat.py --players 4 --civvis-seats 2 \
    --difficulty DIFFICULTY_DEITY --firaxis-cheat-level 5,6
```

At `DIFFICULTY_DEITY` the game gives the row level 4, so 5 adds one step
(+8% Science, Culture and Faith, +20% Production and Gold, +10% XP, +1 Combat
Strength, one Warrior, one Builder) and 6 adds two (twice those, two Warriors,
a Builder and a Settler). A row can only be raised: a level at or below its
difficulty's own is refused, and 0 leaves a row as it is. One level applies to
every Firaxis row; a list follows row order.

The SQL makes one set of clones per raise (`CIVVIS_HANDICAP_RAISE_4_TO_5_…`),
each amount the difference of the two levels. A Prince row takes
`RAISE_0_TO_…`: the game already pays it Prince's yields. The gameplay script reads the
row's own difficulty from the game (the harness's `--difficulty` is its
fallback), attaches the raise on the row's first turn and stamps the level in
the save, as for a CIVVIS seat. The read-back names the row as Civ VI's AI:

```text
Civ VI's AI (row 3): AI bonuses raised from level 4 (Deity) to level 5 (7 effects over the game's own), Lv 9: +48% Science, Culture and Faith, +120% Production and Gold, +60% unit XP, +5 Combat Strength; 5 extra Warriors, 3 Builders and 2 Settlers with its first cities
```

The summary after the level is the whole Lv 9 package: the game's own Deity
bonuses and the raise together. Seen in Single Player games
([below](#seen-in-the-real-game-2026-12-24)); in Hot Seat it has offline coverage
(`hotseat_handicap_lv9_test.lua`, `HandicapSQLTest`).

## Stock references and verification

- `Base/Assets/Gameplay/Data/Leaders.xml:1029–1040,1433–1490,3485–3610`
  defines the major-civ difficulty effects and amounts, and
  `:5942–5947` requires both high difficulty and an AI player.
- `Base/Assets/Gameplay/Data/Eras.xml:42–46` gives the Ancient Era opening
  units, including `AiOnly="true"` and `OnDistrictCreated="true"` for the
  settlers and builders.
- `DLC/Expansion2/Data/Expansion1_Leaders.xml:136–137` removes the free
  boost trait links (Rise & Fall has the matching deletes).
- `DLC/BlackDeathScenario/Scripts/BlackDeathScenario.lua:1204` shows the
  player modifier attachment. `DLC/AlexanderScenario/Scripts/AlexanderScenario.lua:193,247`
  shows valid-hex spawning and the gameplay-side turn callback.

## Read back in the game

The harness says what became of each seat's bonuses, so a person never has
to assume they are on:

```text
CIVVIS JackOfAllTrades (seat 2): AI bonuses on (7 effects), Deity: +40% Science, Culture and Faith, +100% Production and Gold, +50% unit XP, +4 Combat Strength; 4 extra Warriors, 2 Builders and 2 Settlers with its first cities
CIVVIS JackOfAllTrades (seat 2): 4 extra Warriors placed
```

A loaded save says `carried by the save`. A seat whose bonuses were refused
(not an Ancient Era start, a save with none, a row Civ VI's AI plays, a
missing modifier) or whose saved level differs from the one asked for gets a
⚠ line with the reason. If a bonus seat has said nothing by the end of the
first whole round, the harness warns that the bonuses may not be on; that
counts a quick game's rows too, which no flag names. Before any seat speaks,
the script says once that it loaded and hooked the turn (`the AI bonus script
is running in the game`), so a silent seat is the hook's fault, not the load's.

**The first live game (2026-12-08, `hotseat-20261208T111728Z`, the CIVVIS
window's quick game with a stand-in at seat 0, 8 turns).** Every row was at
Deity, the script was registered and its SQL loaded (Modding.log), and no
CIVVIS row got anything: no report in eight turns, and 1 to 3 units each, the
same as the stand-in's, where a Deity row gets 4 Warriors, 2 Builders and 2
Settlers more. The harness said nothing about it, as it read the flags only.
The script's first top-level line was `GameConfiguration.IsHotseat()`, which
none of the game's own gameplay scripts calls (only its `UI/` scripts do; the
gameplay ones use `GetStartTurn`, `GetMaxTurns`, `GetStartEra` and
`GetValue`). Called where it is missing, it stops the script at load, and on
this build that leaves no trace. The installer adds the script to Hot Seat
games only, so the check is now a probe that cannot raise, the turn hook's
registration is guarded too, and `hotseat_handicap_test.lua` loads the script
with no `IsHotseat` (the old line fails there exactly so: "attempt to call
field 'IsHotseat' (a nil value)").

**Seen live after the change (2026-12-08, `hotseat-20261208T132457Z`, the
same check from a checkout of `fc1a208c`, #6841).** The harness said "the AI
bonus script is running in the game" before turn 1, then for each of the five
CIVVIS rows "AI bonuses on (9 effects), Deity: +32% Science, Culture and
Faith, +80% Production and Gold, +40% unit XP, +4 Combat Strength; 4 extra
Warriors, 2 Builders and 2 Settlers in its first city" and "4 extra Warriors
placed". Each CIVVIS row had 6 units at the end of turn 1 (the stand-in 2) and
6 to 8 at turn 8 (the stand-in 3); no ⚠ line about the bonuses.

The gameplay script's `print` reaches no file on this build and it may have
no `Automation`, so `CivvisHotseatHandicap.lua` leaves each entry in
`ExposedMembers.CivvisHandicapReports`. The hand-over screen's context
(`CivvisControlAutoClose.lua`, `CivvisHotseatScreen.relayHandicap`) passes
each new entry on once as a `hotseat_handicap` event, before the
`hotseat_turn` it is announced with. `hotseat_handicap_relay_test.lua` runs
both scripts on one shared table.

The read-back above says what the script did, not what the engine made of it.

## Seen in the real game (2026-12-24)

Single Player, Deity, Online, Small Continents, 14 turns each, Gathering Storm:

| Seat | Yields in the city breakdown | "Combat Strength bonus due to difficulty" | Warriors on turn 1 | Extra units with its cities |
| --- | --- | --- | ---: | --- |
| CIVVIS at Lv 9 | +48, +120 | +5 | 6 | Settler and Builder, Settler and Builder, Builder |
| Computer player raised to Lv 9 | +48, +120 | +4 and +1 | 6 | the game's own, then a Builder with the third |
| Computer player raised to Lv 10 | +56, +140 | +4 and +2 | 7 | the game's own, then a Settler and a Builder with the third |

Runs `solo-20261225T062443Z` and `solo-20261225T063211Z` (computer players played by the
CIVVIS engine) and `bonus-rhai-20261225T062755Z` (against RHAI v5.222, `match` = Lv 9).
`bonus-item-20261225T063431Z` had the Steam mod's own setting at Lv 9: all five computer
players were raised, and four of them had founded the third city that brings the extra
Builder by turn 14.
Its turn-4 autosave, reloaded (`bonus-reload-20261225T063803Z`), gave nothing twice and kept
counting cities from the save.

The base is one Warrior and one Settler. The CIVVIS seat had 5 cities on turn 14 with the units
that come with cities, and 2 in the run before they came.
