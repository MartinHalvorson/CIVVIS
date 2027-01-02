# The settings of each CIVVIS v RHAI series

> **Plain-English overview:** This log records the exact Civilization VI lobby
> settings, mod versions, seeds, and outcomes of the filmed **CIVVIS vs. RHAI**
> (RomanHoliday's AI Rework) exhibition series so every match setup is
> reproducible. CIVVIS always plays at fair **Prince (zero AI bonuses)** while
> RHAI scales from Prince through Emperor and Immortal (plus RHAI's own AI-only
> bonuses). Want to play against CIVVIS AI in Civilization VI yourself? Get the
> free Steam Workshop mod at
> [Steam Mod: CIVVIS AI fix](https://civvis.ai/steam-mod-civvis-ai-fix/) or
> browse live results on
> [ELO Rankings](https://civvis.ai/charts/elo-rankings/).

Every series plays the real Civilization VI in Hot Seat. CIVVIS holds the human
slots and RHAI ([RomanHoliday's AI Rework](https://steamcommunity.com/sharedfiles/filedetails/?id=3840533557))
the computer slots. This file holds what is needed to set the same game up
again. The values come from what each running game reported and from the setup
screens filmed before it started.

**When you start a series or change one, change this file in the same pull
request.** After each game, add its row.

**Every series game gets a video** (operator, 2026-12-29). A film cannot be made
afterwards, so start the table through `tools/recording/film_table.py`
([how](../tools/recording/README.md#a-series-game)). `tools/recording/series_video.py`
turns the film and the run's folder into the finished video on the same computer.

**Civ VI's top bar names the game** (operator, 2026-12-30): **S6 G2** is Series 6
Game 2, at the right end where RHAI writes "RHAI V5". Start every series game with
`tools/civ6_hotseat.py --series 6 --game 2`; `tools/ops/series5.sh` does it by itself,
and `--resume` keeps it. RHAI's files are not changed: CIVVIS Control loads a later row
for the same text. A press of the button still shows RHAI's name and release. Games
before this have "RHAI V5" there.

**Each new game plays RHAI's newest release** (operator, 2026-12-29: "we should use
the latest version always"). Name it in the game's row and in the video's title. A
game under way keeps the release it started with.

**CIVVIS base releases** give the nearest release tags for the first and latest
builds in each series. For the exact development revisions, see each game's
Build column. When adding a game, check its base with
`git describe --tags --match 'v[0-9]*' --abbrev=0 BUILD` and update the range
if it changed. The dates are when the games were played.

| | [Series 1](#series-1) | [Series 2](#series-2) | [Series 3](#series-3) | [Series 4](#series-4) | [Series 5](#series-5) | [Series 6](#series-6) |
|---|---|---|---|---|---|---|
| Dates | Dec 16–22, 2026 | Dec 23–26, 2026 | Dec 26–28, 2026 | Dec 28, 2026 | since Dec 28, 2026 | Dec 30–31, 2026 |
| CIVVIS base releases | v0.7.4–v0.7.10 | v0.7.10–v0.7.14 | v0.7.15–v0.7.16 | v0.7.16–v0.7.17 | v0.7.17–v0.7.21 | v0.7.19–v0.7.20 |
| Players | 3 CIVVIS, 3 RHAI | 3 CIVVIS, 3 RHAI | 3 CIVVIS, 3 RHAI | 5 CIVVIS, 5 RHAI | 5 CIVVIS, 5 RHAI | 5 CIVVIS, 5 RHAI |
| Sides | CIVVIS seats play as a team from Game 5 | each for itself | each for itself | each for itself | each for itself | each for itself |
| CIVVIS level | 4, Prince | 4, Prince | 4, Prince | 4, Prince | 4, Prince | 4, Prince |
| RHAI level | 4, Prince | 4, Prince | 6, Emperor | 7, Immortal | 6, Emperor | 4, Prince |
| RHAI release | v5.222 Beta | v5.222 Beta | v5.222 Beta | v5.224 Beta | v5.224 Beta (Games 1 to 6), v5.227 Beta (from Game 7) | v5.227 Beta |
| Map | Small Continents | Small Continents | Small Continents | Large Pangaea | Large Pangaea | Large Pangaea |
| Speed, last turn | Online, 250 | Online, 250 | Quick, 330 | Online, 250 | Online, 250 | Online, 250 |
| City-states | 9 | 9 | 9 | 15 | 15 | 15 |
| Barbarians | yes | yes | yes | no | no | no |
| Victories off | none | none | none | Diplomatic | Diplomatic | Diplomatic |
| League mods | none | none | none | BBG, BBM, MPH | BBG, BBM, MPH | BBG, BBM, MPH |
| Seats | CIVVIS first | CIVVIS first | drawn | drawn | drawn | drawn |
| Result, CIVVIS first | 13 to 4 | 11 to 0 | 9 to 1 | 0 to 3 | see below | 3 to 0 |

Prince gives neither side a difficulty bonus. Above it, RHAI's seats get the
computer's usual ones. RHAI also gives its seats discounts of its own at every
level.

## Set a game up again

1. **Game.** Civilization VI 1.0.12.54 with Gathering Storm and every official
   pack. No mods beyond the ones named here and CIVVIS Control, which the
   launcher installs.
2. **CIVVIS.** Check out the game's build and use its own `deploy/` lists.
   `tools/civ6_hotseat.py` starts the table.
3. **Mods.** Take the exact releases below.
4. **Lobby.** Set the values of the [first lobby](#the-lobby-of-series-1-to-3) or
   the [league lobby](#the-lobby-of-series-4-and-5).
   Civ VI draws a 16:9 picture, as the film is one, and its interface size lets the
   staging room show ten rows where the launcher reads them. On a 3456 × 2234 screen
   that is `RenderWidth 3456`, `RenderHeight 1944` and `UIUpscale 0.35` in
   `AppOptions.txt` (at 1 only seven rows fit, at 0 the rows lie outside the band the
   launcher reads).
5. **Seeds.** The last two fields of the setup screen are *Game Random Seed* and
   *Map Random Seed*. The tables give the map seed. The game seed is always one
   lower.
6. **Seats.** Give each seat the leader and the strategy of the table.

Expect the same map and starts. The turns will differ, because players answer
what happens. The seeds were read back from the games, and nobody has yet
started one again from them. The launcher has no seed option.

| Mod | Release | Pin |
|---|---|---|
| RHAI v5.222 Beta | Workshop 3840533557, 2026-11-29 | `rhai-5` in `tools/civ6_control/rival_mods.py` |
| RHAI v5.224 Beta | Workshop 3840533557, 2026-12-23, manifest 1527149517826749320 | digest `8dc96db0005b745768b85d0c59c4543f1af972f779728829e8ea123833f07da7` |
| RHAI v5.227 Beta | Workshop 3840533557, 2026-12-30 (UTC) | `rhai-5-227` in `tools/civ6_control/rival_mods.py` |
| Better Balanced Game (BBG) | 7.5.1 | `tools/civ6_control/cpl.py` |
| Better Balanced Map (BBM) | 1.40.1 | `tools/civ6_control/cpl.py` |
| Multiplayer Helper (MPH) | 1.8.0 | `tools/civ6_control/cpl.py` |

The Workshop only serves the newest RHAI. A computer without a copy of an older
release plays another opponent, so name the release in the game's row.

RHAI's own options stay at their defaults in every series: Diplomacy Offset
*Standard Offset*, Fewer AI Starting Warriors *None*, Reduce Early AI Aggression
*None*, Multiplayer Mode *Automatic*, Late Strategics Tiny Boost on, AI Siege
Units Move and Shoot on, Experimental City Assault Improvements off. v5.224 adds
Additional AI Late Game Uranium, on.

## The lobby of Series 1 to 3

The game's own defaults, apart from what the first table says.

| Setting | Value |
|---|---|
| Ruleset, start era | Gathering Storm, Ancient |
| Turn timer | none |
| Disaster intensity | 2 |
| Resources, world age, temperature, rainfall, sea level | Standard |
| Start position | Balanced |
| Game modes | all off |
| No Duplicate Civilizations, No Duplicate Leaders | on |
| No Teams, No Tribal Villages | off |

## The lobby of Series 4 and 5

The free-for-all preset of Multiplayer Helper, plus the values marked *CIVVIS*. The
mod only offers its presets in network games, so in Hot Seat each value has to be
set.

| Setting | Value | Configuration key |
|---|---|---|
| Ruleset, start era | Gathering Storm, Ancient | `GAME_START_ERA` |
| City-states | 15 (CIVVIS) | `CITY_STATE_COUNT` |
| Disaster intensity | 1 (CIVVIS, the game's default is 2) | `GAME_REALISM` |
| Resources | Abundant | `resources` = 3 |
| Strategic resources | Abundant | `BBSStratRes` = 1 |
| World age | New | `world_age` = 1 |
| Ridges | Classic | `BBSRidge` = 1 |
| Start position | Balanced (CIVVIS) | `start` = 1 |
| Temperature, rainfall, sea level, natural wonders | Standard | |
| Break Mountain Clumps | on | `BBMBreakClumps` |
| Maximum floodplains, minimum BBM attempts | 8, 5 | |
| City Center yields (BCY) | Capitals Only, Maximum | `BBCC_SETTING` = 1, `BBCC_SETTING_YIELD` = 2 |
| Barbarians | none | `GAME_NO_BARBARIANS` = 1, `BARBS_SETTING` = -1 |
| Game modes | all off | |
| Victory requirements | Custom (CIVVIS) | `BBGVictorySpeedSlider` = 3 |
| Culture | Earliest: a quarter less Tourism needed, Great Works give more | `VictoryCulturalSetting` = 2 |
| Science, Religious, Conquest, Score | Standard | 0 each |
| Diplomatic | Off (CIVVIS) | `VictoryDiploSetting` = 3, `VICTORY_DIPLOMATIC` = 0 |
| Territorial | Off | `VictoryDominationSetting` = 3 |
| Settler capture | Capture | |
| Not to be traded | Gold, Diplomatic Favor, strategic resources, cities, spies | `NO_TRADING_…` = 1 |
| May be traded | luxuries, Great Works, agreements | |
| Military Alliance | off, the other four on | `ALLIANCE_MILITARY` = 0 |
| Smart timer | CivLan / CWC 2025, the mod's default | `CPL_SMARTTIMER` = 3 |
| No Map Pins, Teams Share Visibility | on | `CPL_NO_PINS` = 1 |
| No Duplicate Civilizations, No Duplicate Leaders | off | `NO_DUPLICATE_…` = 0 |

A simulated table plays the rows that move the map, the Culture Victory and the
disasters with `gene_screen --lobby
world-age=new,start=balanced,resources=abundant,culture=earliest,disasters=1,ground=league`
(`src/bin/gene_screen/lobby.rs`). `ground=league` lays Better Balanced Maps' own
Pangaea (`crates/civvis-mapgen/src/mapgen/league_ground.rs`): more land, a third of
the mountains, no Desert near a start and its promised tiles. No screen before 2027-01-01 did: they played the
single-player game's own rows, which make a poorer map and ask for 200 Tourism a
visitor instead of 150.

- **The victory values are BBG's own defaults**, except that Diplomatic is off.
- **Trade limits bind people.** The computer's own deals may still move Gold.
  A CIVVIS seat plays as a person, so they bind it too. This applies to ordinary
  trades (#13474) and to the terms added to a peace treaty (#13494). CIVVIS
  can accept a computer's offer as it stands. If it makes a new offer, even
  on the same terms, the lobby limits apply.
  Before that, in the ten games of Series 5 recorded on the first computer, the
  CIVVIS seats closed 22 to 58 deals a game with one another in Gold or strategic
  resources. They also sold RHAI Diplomatic Favor eleven times in all, eight of them
  in Games 11 and 12, for 33 to 89 Gold a turn over thirty turns. Civ VI does not
  stop a deal made by script. In Games 1–6 and 9–12 CIVVIS also included Gold
  in 237 of its 289 original peace proposals to major rivals. Separately, it
  offered the computer's terms back 29 times, 24 with Gold. A proposal alone
  does not tell us whether the rival accepted it.
- **The preset allows a civilization twice.** Series 4 Game 1 had two Chinas and
  Series 5 Game 4 two Ottomans. From Series 5 Game 6 on the ten civilizations are
  all different, because the draft is drawn again until they are. A table that
  leaves the leaders to the game has to switch *No Duplicate Civilizations* on.

**New games with the nine-strategy rotation.** The ten-player launcher ranks
the strategies by the share of games each wins at this table, from
`data/strategy_ten_players.json` in the game's build, and leaves out SwingVote
because Diplomatic victory is off. It always seats the top three eligible
strategies. Two more cycle through the other five in rank order, wrapping at the
end. Each gets two games in five when the ranking holds. Run
`python3 tools/strategy_roster.py GAME_NUMBER` on the recorded build for the five
names in seat order. A resumed game uses the saved lineup. Games 13 to 17 took
the ranking from the general Elo in `data/strategy_elo.json`, which comes from
four-player tables where Diplomacy is open and a Culture player has three rivals
to draw visitors from instead of nine.

SiegeTheDay's record was measured again on 2027-01-02, because since #13723 it
conquers to the last turn instead of turning to Science. On 360 maps, each
played both ways, its seat won 2 games where it had won 18, and a CIVVIS seat won
160 games where one had won 175. It took 0.7 cities a game from others. It keeps
its turn in the rotation.

**The original draft of Series 4 and 5.** Fifty of the 76 leaders are drawn, five for each
seat, and each seat plays one of its five at random. The five CIVVIS seats and who
sits in which are drawn too. Each of the five strategies plays once: JackOfAllTrades,
HolyRoller (now LeapOfFaith), TouristTrap (now CultureShock), MoonshotMaven (now MoonshotFactory) and SiegeTheDay. SwingVote sits out, because
the Diplomatic Victory is off.

**From Series 5 Game 7 on**, `tools/civ6_hotseat.py --league ffa` installs
the three league mods and sets up the lobby. Games 7 and 8 ran on a second
computer with [`tools/ops/series5.sh`](../tools/ops/series5.sh). Game 9 returned
to the first computer with the same settings. The lobby has changed in
these ways since Game 6.

- RHAI is v5.227, because the Workshop no longer serves v5.224.
- The game draws the leaders, with *No Duplicate Civilizations* on. There is no draft.
- Seat 0 is always a CIVVIS seat: Multiplayer Helper never lets the host's seat be
  the computer's. The other four CIVVIS seats and the strategies are still drawn.
- *Victory requirements* stays at BBG's own default (`BBGVictorySpeedSlider` = 5).
  It gives the same victories, and Diplomatic is off as before.
- `CPL_SMARTTIMER` is 0, the preset's value. No turn timer runs in Hot Seat.

**What a CIVVIS seat knows.** What a person in that seat could see. It gets no
extra information on RHAI, no rule of its own against RHAI, no sight of other
ballots and no help from another CIVVIS seat. The statistics in the videos are for
the viewer.

## The games

Leaders are the game's own names without `LEADER_`. A bold word marks a CIVVIS seat
and its strategy: **Jack** is JackOfAllTrades, **Holy** HolyRoller (now LeapOfFaith), **Tourist**
TouristTrap (now CultureShock), **Moonshot** MoonshotMaven (now MoonshotFactory), **Siege** SiegeTheDay, **Swing** SwingVote,
**Foundry** HammerTime, **Forward** ForwardSettle, **Tally** RunUpTheScore.

### Series 1

The builds are the commits the games started from. Fixes were added on top while
the series ran. The largest came in Game 5: CIVVIS accepts RHAI's peace offers, and
from turn 148 its three seats play as a team, at peace with each other. These games
cannot be built again exactly.

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `d7a210db` | 1741008769 | 0 GENGHIS_KHAN **Holy** · 1 TOMYRIS **Tourist** · 2 MENELIK **Moonshot** · 3 POUNDMAKER · 4 GANDHI · 5 HARDRADA | RHAI, seat 4, Science, turn 208 |
| 2 | `d7a210db` | 471989889 | 0 WILHELMINA **Holy** · 1 DIDO **Tourist** · 2 ROBERT_THE_BRUCE **Moonshot** · 3 ABRAHAM_LINCOLN · 4 LAURIER · 5 JAYAVARMAN | CIVVIS MoonshotMaven, Science, turn 212 |
| 3 | `d7a210db` | -1601669247 | 0 PETER_GREAT **Holy** · 1 AMANITORE **Tourist** · 2 BARBAROSSA **Moonshot** · 3 ROBERT_THE_BRUCE · 4 SALADIN · 5 SULEIMAN_ALT | RHAI, seat 5, Science, turn 236 |
| 4 | `d7a210db` | -235393791 | 0 GITARJA **Holy** · 1 KRISTINA **Tourist** · 2 JADWIGA **Moonshot** · 3 SULEIMAN · 4 GANDHI · 5 JOHN_CURTIN | RHAI, seat 4, Science, turn 203 |
| 5 | `d7a210db` | -894151039 | 0 GENGHIS_KHAN **Holy** · 1 LADY_SIX_SKY **Tourist** · 2 LADY_TRIEU **Moonshot** · 3 MONTEZUMA · 4 JAYAVARMAN · 5 ALEXANDER | CIVVIS HolyRoller, Religious, turn 207 |
| 6 | `d7a210db` | 78269057 | 0 SHAKA **Holy** · 1 GORGO **Tourist** · 2 PACHACUTI **Moonshot** · 3 JAYAVARMAN · 4 LAURIER · 5 DIDO | CIVVIS TouristTrap, Culture, turn 190 |
| 7 | `d7a210db` | -300684415 | 0 HAMMURABI **Holy** · 1 LAUTARO **Tourist** · 2 SHAKA **Moonshot** · 3 KUPE · 4 PACHACUTI · 5 CATHERINE_DE_MEDICI_ALT | CIVVIS HolyRoller, Religious, turn 149 |
| 8 | `d7a210db` | 1976379649 | 0 PERICLES **Holy** · 1 LADY_SIX_SKY **Tourist** · 2 LAUTARO **Moonshot** · 3 SEJONG · 4 NADER_SHAH · 5 JOAO_III | CIVVIS HolyRoller, Religious, turn 168 |
| 9 | `d7a210db` | -972770047 | 0 SULEIMAN **Holy** · 1 JAYAVARMAN **Tourist** · 2 PERICLES **Moonshot** · 3 PEDRO · 4 JADWIGA · 5 BASIL | CIVVIS TouristTrap, Culture, turn 168 |
| 10 | `d7a210db` | 408018561 | 0 TOMYRIS **Holy** · 1 LAUTARO **Tourist** · 2 AMBIORIX **Moonshot** · 3 JOAO_III · 4 JAYAVARMAN · 5 PETER_GREAT | CIVVIS HolyRoller, Religious, turn 168 |
| 11 | `d7a210db` | 1473901569 | 0 SEJONG **Holy** · 1 LADY_TRIEU **Tourist** · 2 SULEIMAN_ALT **Moonshot** · 3 THEODORA · 4 RAMSES · 5 SALADIN | CIVVIS HolyRoller, Religious, turn 169 |
| 12 | `d7a210db` | 629849985 | 0 ROBERT_THE_BRUCE **Holy** · 1 KUPE **Tourist** · 2 KRISTINA **Moonshot** · 3 PEDRO · 4 VICTORIA · 5 KUBLAI_KHAN_MONGOLIA | CIVVIS TouristTrap, Culture, turn 151 |
| 13 | `d7a210db` | -899430527 | 0 GORGO **Holy** · 1 GITARJA **Tourist** · 2 AMBIORIX **Moonshot** · 3 SIMON_BOLIVAR · 4 BASIL · 5 JAYAVARMAN | CIVVIS HolyRoller, Religious, turn 128 |
| 14 | `d7a210db` | 1551092737 | 0 GANDHI **Holy** · 1 WILHELMINA **Tourist** · 2 KRISTINA **Moonshot** · 3 JOAO_III · 4 SIMON_BOLIVAR · 5 KUPE | CIVVIS HolyRoller, Religious, turn 161 |
| 15 | `d7a210db` | 856844929 | 0 ELEANOR_ENGLAND **Holy** · 1 TAMAR **Tourist** · 2 TOMYRIS **Moonshot** · 3 NADER_SHAH · 4 PETER_GREAT · 5 PERICLES | RHAI, seat 4, Score, turn 251 |
| 16 | `5caf5008` | 1201558017 | 0 LAURIER **Holy** · 1 LAUTARO **Tourist** · 2 VICTORIA **Moonshot** · 3 KRISTINA · 4 HARALD_ALT · 5 PACHACUTI | CIVVIS HolyRoller, Religious, turn 146 |
| 17 | `d90cd285` | -612820607 | 0 SUNDIATA_KEITA **Holy** · 1 CLEOPATRA **Tourist** · 2 KRISTINA **Moonshot** · 3 ALEXANDER · 4 BARBAROSSA · 5 PEDRO | CIVVIS HolyRoller, Religious, turn 176 |

### Series 2

Ten games were planned and an eleventh was finished. From Game 6 to 11 CIVVIS used
a forecast of RHAI's World Congress votes. No later series has it. Game 11 also ran
one rule that was not on `main` yet.

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `c9531c648e` | -1132355327 | 0 AMBIORIX **Holy** · 1 CYRUS **Tourist** · 2 WILHELMINA **Moonshot** · 3 CATHERINE_DE_MEDICI · 4 MONTEZUMA · 5 PEDRO | CIVVIS TouristTrap, Culture, turn 198 |
| 2 | `c9531c648e` | -151047167 | 0 LAURIER **Holy** · 1 HAMMURABI **Tourist** · 2 PACHACUTI **Moonshot** · 3 LAUTARO · 4 LADY_TRIEU · 5 KUPE | CIVVIS MoonshotMaven, Science, turn 194 |
| 3 | `c9531c648e` | 650326401 | 0 DIDO **Holy** · 1 MANSA_MUSA **Tourist** · 2 TRAJAN **Moonshot** · 3 SALADIN_ALT · 4 GILGAMESH · 5 CYRUS | CIVVIS HolyRoller, Religious, turn 203 |
| 4 | `cb22605b78` | 1917517569 | 0 CYRUS **Jack** · 1 JOHN_CURTIN **Siege** · 2 DIDO **Swing** · 3 SUNDIATA_KEITA · 4 PHILIP_II · 5 CLEOPATRA | CIVVIS SiegeTheDay, Science, turn 178 |
| 5 | `b8ad7e0ca3` | 384447105 | 0 WILHELMINA **Holy** · 1 JAYAVARMAN **Tourist** · 2 LADY_SIX_SKY **Moonshot** · 3 SUNDIATA_KEITA · 4 SIMON_BOLIVAR · 5 MONTEZUMA | CIVVIS MoonshotMaven, Science, turn 180 |
| 6 | `f64bdcd244` | 1150591745 | 0 ALEXANDER **Jack** · 1 TOMYRIS **Siege** · 2 AMANITORE **Swing** · 3 JAYAVARMAN · 4 JOHN_CURTIN · 5 TRAJAN | CIVVIS JackOfAllTrades, Culture, turn 184 |
| 7 | `5ae9ac4eb0` | -1478492543 | 0 MONTEZUMA **Holy** · 1 BASIL **Tourist** · 2 LADY_SIX_SKY **Moonshot** · 3 SIMON_BOLIVAR · 4 PACHACUTI · 5 GITARJA | CIVVIS MoonshotMaven, Science, turn 185 |
| 8 | `434a47650f` | 1008371585 | 0 LADY_TRIEU **Jack** · 1 DIDO **Siege** · 2 SEJONG **Swing** · 3 ALEXANDER · 4 PEDRO · 5 NADER_SHAH | CIVVIS JackOfAllTrades, Culture, turn 144 |
| 9 | `c595432b17` | -494960511 | 0 WU_ZETIAN **Holy** · 1 POUNDMAKER **Tourist** · 2 ELIZABETH **Moonshot** · 3 PEDRO · 4 WILHELMINA · 5 GORGO | CIVVIS TouristTrap, Culture, turn 167 |
| 10 | `06c84d1a97` | -238423423 | 0 SEONDEOK **Jack** · 1 TAMAR **Siege** · 2 HOJO **Swing** · 3 THEODORA · 4 PEDRO · 5 T_ROOSEVELT_ROUGHRIDER | CIVVIS SiegeTheDay, Science, turn 182 |
| 11 | `ba68ab4adc` | -2126853631 | 0 KUBLAI_KHAN_CHINA **Holy** · 1 TRAJAN **Tourist** · 2 CHANDRAGUPTA **Moonshot** · 3 GENGHIS_KHAN · 4 LADY_TRIEU · 5 ALEXANDER | CIVVIS HolyRoller, Religious, turn 160 |

### Series 3

Game 1 also ran the three trial rules of
[`deploy/experiments/quick-expansion.txt`](../deploy/experiments/quick-expansion.txt).

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `546afd8b9c` | -864760575 | 0 POUNDMAKER · 1 HAMMURABI **Tourist** · 2 MANSA_MUSA · 3 ALEXANDER **Moonshot** · 4 PEDRO **Holy** · 5 WILHELMINA | CIVVIS HolyRoller, Religious, turn 159 |
| 2 | `08c9848803` | 2135958913 | 0 THEODORA **Swing** · 1 TRAJAN **Jack** · 2 T_ROOSEVELT **Siege** · 3 SHAKA · 4 KRISTINA · 5 GILGAMESH | CIVVIS SiegeTheDay, Science, turn 239 |
| 3 | `d4ab3d982a` | 767005441 | 0 HAMMURABI · 1 MANSA_MUSA **Moonshot** · 2 SALADIN **Holy** · 3 THEODORA · 4 SIMON_BOLIVAR **Tourist** · 5 JAYAVARMAN | RHAI, Khmer, Science, turn 241 |
| 4 | `0e673cf287` | -1016915327 | 0 MATTHIAS_CORVINUS · 1 SEONDEOK · 2 WILHELMINA **Swing** · 3 WU_ZETIAN **Siege** · 4 JOAO_III · 5 THEODORA **Jack** | CIVVIS SwingVote, Diplomatic, turn 277 |
| 5 | `966263a778` | -494756863 | 0 TOMYRIS · 1 ROBERT_THE_BRUCE · 2 TRAJAN · 3 AMBIORIX **Holy** · 4 QIN **Tourist** · 5 JAYAVARMAN **Moonshot** | CIVVIS MoonshotMaven, Diplomatic, turn 230 |
| 6 | `1a754efbba` | 1261387777 | 0 PHILIP_II **Swing** · 1 NADER_SHAH · 2 JAYAVARMAN **Siege** · 3 ELEANOR_FRANCE · 4 DIDO **Jack** · 5 MENELIK | CIVVIS SwingVote, Diplomatic, turn 206 |
| 7 | `2335aa27c2` | -587827327 | 0 PEDRO · 1 MENELIK **Tourist** · 2 HARALD_ALT **Moonshot** · 3 SULEIMAN_ALT **Holy** · 4 ALEXANDER · 5 LADY_TRIEU | CIVVIS MoonshotMaven, Diplomatic, turn 244 |
| 8 | `c4b8a89296` | 1708317313 | 0 HAMMURABI · 1 POUNDMAKER · 2 ALEXANDER · 3 SIMON_BOLIVAR **Swing** · 4 PEDRO **Siege** · 5 MENELIK **Jack** | CIVVIS JackOfAllTrades, Religious, turn 193 |
| 9 | `8c3ce51b03` | -1425668863 | 0 NZINGA_MBANDE · 1 CHANDRAGUPTA **Holy** · 2 GENGHIS_KHAN · 3 MANSA_MUSA · 4 LAUTARO **Tourist** · 5 WILHELMINA **Moonshot** | CIVVIS HolyRoller, Religious, turn 187 |
| 10 | `8c3ce51b03` | 994985217 | 0 TOKUGAWA **Siege** · 1 CYRUS · 2 KUPE · 3 MONTEZUMA · 4 WILHELMINA **Swing** · 5 SHAKA **Jack** | CIVVIS SwingVote, Diplomatic, turn 251 |

### Series 4

Three games.

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `8c3ce51b03` | -699197183 | 0 SULEIMAN **Holy** · 1 MONTEZUMA **Jack** · 2 QIN_ALT · 3 LUDWIG **Moonshot** · 4 KUBLAI_KHAN_CHINA · 5 BASIL · 6 WILHELMINA · 7 AMBIORIX · 8 CLEOPATRA **Siege** · 9 SALADIN_ALT **Tourist** | RHAI, China, Culture, turn 145 |
| 2 | `8c3ce51b03` | -1133052543 | 0 POUNDMAKER **Jack** · 1 LAURIER · 2 SUNDIATA_KEITA · 3 ELIZABETH **Tourist** · 4 MONTEZUMA · 5 LAUTARO **Siege** · 6 QIN **Moonshot** · 7 GANDHI · 8 T_ROOSEVELT · 9 HARALD_ALT **Holy** | RHAI, India, Science, turn 137 |
| 3 | `e11b71df56` | -1031417343 | 0 JAYAVARMAN · 1 LAURIER · 2 MVEMBA **Moonshot** · 3 PERICLES **Siege** · 4 JOAO_III · 5 SALADIN_ALT **Jack** · 6 BASIL **Holy** · 7 SULEIMAN **Tourist** · 8 PEDRO · 9 CHANDRAGUPTA | RHAI, Khmer, Science, turn 150 |

### Series 5

It has no last game. Each game plays the newest `main` available at the start.

Game 9 kept its drawn seats and strategies through two setup failures. The
first attempt ended before play. A save check during the second attempt
found six extra Workshop mods. That game was excluded on turn 6. The clean
restart drew a new map and leaders. The camera was intermittent on turns
109–111 of the completed game. The video shows issued orders during the gaps,
including any the game declined.

Game 10 ran from the opening to turn 151 without a reload. When Congress
returned control to India on turn 98, the game refused all four move
orders issued during that handover. On turn 143, Civ VI ignored Mongolia's
end of turn while the game was paused. The runner pressed Next Turn
after voting had finished.
Neither handover gave a player an extra move. The video shows the orders
during gaps in the recording between turns 102 and 124.

Brazil won Game 11 by Culture on turn 135, putting RHAI ahead 6–5.
The game ran without a reload. The camera froze on Ottawa from turns
2 to 15 and missed some orders on turns 54 and 76. During those gaps,
the video uses the order log to show what players tried to do. Civ VI
can decline an order.

Macedon won Game 12 by Science on turn 173, extending RHAI's lead to 7–5.
The game ran without a reload. The camera froze for 11 seconds on turn 1.
The video identifies the two Warrior orders from Japan and Inca in that gap.
On turn 111, it also marks two Scottish Builder moves during a
1.43-second gap between frames.

On turn 151, Congress returned control to Sumeria and Rome after they had
played. Civ VI refused four unit orders and two city strikes. It reported
two other orders as applied. The next reports still showed Victor unassigned
and Cumae building the same Modern Armor.

Hungary won Game 13 by Religion on turn 130, cutting RHAI's lead to 7–6.
Canada then had 150 of the 173 visiting tourists it needed to win by
Culture. This is the first game with the nine-strategy rotation. It ran
without a reload. On turns 119–121 another full-screen app hid the game for
about eight minutes, and the camera received six pictures a second instead
of 28.

Poland won Game 14 by Religion on turn 137, tying the series 7–7. Norway,
also CIVVIS, had landed three space projects and started the last one. Mali
had 160 of the 258 visiting tourists it needed to win by Culture, and took
six Dutch cities between turns 129 and 134. The game ran without a reload.
Another full-screen app hid it throughout, so the camera received about
seven pictures a second until about turn 117 and 18 after that, instead of 28.

Sweden won Game 15 by Culture on turn 133, putting RHAI ahead 8–7. Brazil,
the CIVVIS Religion player, led four of the ten civilizations on turn 101
and lost six cities to Sweden between turns 99 and 119. Babylon, also
CIVVIS, had landed two space projects. The game ran without a reload. Other
full-screen windows hid it on turns 1–21 and 63–85, and the camera received
about 7 to 20 pictures a second there instead of 29.

America won Game 16 by Culture on turn 135, putting RHAI ahead 9–7. It
changed to Digital Democracy on turn 130, and its Tourism went from 1,236 to
2,367 a turn by turn 132. Mali, the CIVVIS Religion player, led eight of the
ten civilizations by then and missed only America and Arabia. Mapuche, also
CIVVIS, made the most science, 668 a turn. The game ran without a reload.
Another full-screen window hid it except on turns 99–104, and the camera
received about 5 to 8 pictures a second instead of 28.

Portugal won Game 17 by Science on turn 152, cutting RHAI's lead to 9–8. It
played CultureShock, which in this build still raced for Science. Norway, also
CIVVIS, had launched the last space project too, and Australia had landed three
of the four on 1,476 science a turn to Portugal's 769. Four RHAI rivals were at
war with Portugal from turn 139, after its alliance with Mali had run out on turn
121 and its own rules refused to renew it. Mapuche, also CIVVIS, fell from ten
cities to two after turn 138. The game ran without a reload. Another full-screen
window hid it, and the camera received about 5 to 15 pictures a second instead
of 28.

Japan won Game 18 by Science on turn 148, tying the series 9–9. Rome had 262 of
the 275 visiting tourists it needed to win by Culture, and had gained 69 since
turn 143. India had launched the last space project too. Japan played HammerTime:
all four launches between turns 122 and 136, Offworld Mission on turn 144, then
laser stations that took its expedition from 1 to 14 light-years a turn. Scotland,
the CIVVIS Religion player, fell from nine cities to one after turn 100. The game
ran without a reload. Another full-screen window hid it until about turn 86, and
the camera received about 7 to 15 pictures a second there instead of 28.

France won Game 19 by Culture on turn 112, the earliest finish of the series, and RHAI
leads 10–9. It built a Theater Square first in almost every city, eight of them by turn
56, and no Campus before turn 100. So it took 34 of the 37 Great Writers, Artists and
Musicians of the game, 15 of them by turn 80, and made 888 Culture a turn on turn 100;
the best CIVVIS player made 191. It needed only 120 visiting tourists, one more than
the next best player had at home. CIVVIS LeapOfFaith's religion then led in four of
its nine rivals' civilizations. The game ran without a reload and the camera received
about 28 pictures a second.

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `828725c25b` | 699629185 | 0 PERICLES · 1 TOKUGAWA **Holy** · 2 RAMSES **Tourist** · 3 MVEMBA **Jack** · 4 POUNDMAKER · 5 MATTHIAS_CORVINUS **Moonshot** · 6 SEJONG **Siege** · 7 LUDWIG · 8 TRAJAN · 9 AMBIORIX | RHAI, Greece, Culture, turn 132 |
| 2 | `ef03626697` | -2124095359 | 0 LADY_TRIEU · 1 SIMON_BOLIVAR · 2 T_ROOSEVELT_ROUGHRIDER **Tourist** · 3 HOJO · 4 PEDRO **Moonshot** · 5 QIN **Siege** · 6 WILHELMINA **Holy** · 7 ALEXANDER · 8 DIDO · 9 PACHACUTI **Jack** | RHAI, Vietnam, Science, turn 159 |
| 3 | `3f91f21b64` | -652460159 | 0 SULEIMAN_ALT · 1 KUPE **Holy** · 2 GENGHIS_KHAN · 3 LADY_TRIEU · 4 PHILIP_II **Moonshot** · 5 VICTORIA · 6 SALADIN · 7 JADWIGA **Tourist** · 8 KRISTINA **Siege** · 9 PERICLES **Jack** | CIVVIS HolyRoller, Religious, turn 132 |
| 4 | `024cadd639` | -2096250111 | 0 TAMAR · 1 THEODORA · 2 SULEIMAN **Tourist** · 3 SALADIN_ALT **Jack** · 4 SULEIMAN_ALT · 5 MATTHIAS_CORVINUS **Moonshot** · 6 DIDO **Holy** · 7 GITARJA **Siege** · 8 TOMYRIS · 9 LAUTARO | RHAI, Mapuche, Culture, turn 126 |
| 5 | `e093f19d2a` | 844796417 | 0 SEONDEOK · 1 MVEMBA **Holy** · 2 POUNDMAKER · 3 DIDO · 4 AMANITORE **Jack** · 5 ELIZABETH **Moonshot** · 6 PETER_GREAT · 7 MANSA_MUSA · 8 GANDHI **Siege** · 9 PEDRO **Tourist** | CIVVIS TouristTrap, Science, turn 140 |
| 6 | `3aa85ed114` | 1975973761 | 0 CATHERINE_DE_MEDICI_ALT · 1 SHAKA **Holy** · 2 AMANITORE **Tourist** · 3 GITARJA **Jack** · 4 TAMAR **Moonshot** · 5 ELIZABETH · 6 KUBLAI_KHAN_CHINA · 7 LUDWIG · 8 MENELIK **Siege** · 9 BASIL | CIVVIS MoonshotMaven, Science, turn 149 |
| 7 | `11ccfb71e` | -1967619967 | 0 KUBLAI_KHAN_CHINA **Holy** · 1 LADY_TRIEU **Tourist** · 2 BARBAROSSA · 3 ROBERT_THE_BRUCE · 4 SEONDEOK · 5 AMANITORE **Jack** · 6 POUNDMAKER · 7 MANSA_MUSA **Siege** · 8 JOAO_III · 9 GILGAMESH **Moonshot** | RHAI v5.227, Korea, Science, turn 165 (no film) |
| 8 | `d91735927` | 1303034113 | 0 QIN_ALT **Moonshot** · 1 AMBIORIX · 2 GILGAMESH **Holy** · 3 CHANDRAGUPTA · 4 TAMAR · 5 ELEANOR_ENGLAND · 6 SALADIN **Jack** · 7 HARALD_ALT **Tourist** · 8 JAYAVARMAN **Siege** · 9 HOJO | RHAI v5.227, Georgia, Culture, turn 157 |
| 9 | `867af36cc2` | -1809643903 | 0 ELEANOR_FRANCE **Moonshot** · 1 AMBIORIX **Tourist** · 2 JADWIGA · 3 SIMON_BOLIVAR **Holy** · 4 HAMMURABI · 5 MONTEZUMA · 6 T_ROOSEVELT · 7 MANSA_MUSA **Jack** · 8 KRISTINA · 9 PACHACUTI **Siege** | CIVVIS JackOfAllTrades, Science, turn 141 (vs RHAI v5.227) |
| 10 | `3e7965f191` | -1946765951 | 0 KUBLAI_KHAN_MONGOLIA **Siege** · 1 PACHACUTI · 2 CHANDRAGUPTA **Jack** · 3 SALADIN · 4 SHAKA **Holy** · 5 SIMON_BOLIVAR · 6 TRAJAN **Moonshot** · 7 HARALD_ALT · 8 GILGAMESH · 9 LADY_TRIEU **Tourist** | CIVVIS LeapOfFaith, Religious, turn 151 (vs RHAI v5.227) |
| 11 | `ce18221321` | -649836415 | 0 TOMYRIS **Jack** · 1 JADWIGA · 2 PEDRO · 3 LAURIER **Holy** · 4 T_ROOSEVELT_ROUGHRIDER · 5 HOJO · 6 ELEANOR_FRANCE **Moonshot** · 7 GANDHI · 8 NADER_SHAH **Tourist** · 9 JAYAVARMAN **Siege** | RHAI v5.227, Brazil, Culture, turn 135 |
| 12 | `cf8996dfa3` | 411471745 | 0 GILGAMESH **Siege** · 1 ROBERT_THE_BRUCE **Moonshot** · 2 HOJO **Jack** · 3 ALEXANDER · 4 PACHACUTI **Holy** · 5 TRAJAN **Tourist** · 6 SHAKA · 7 JADWIGA · 8 JOHN_CURTIN · 9 LADY_TRIEU | RHAI v5.227, Macedon, Science, turn 173 |
| 13 | `235ab9c2b7` | -584734591 | 0 GITARJA **Siege** · 1 KRISTINA **Forward** · 2 JADWIGA · 3 LAURIER · 4 QIN **Jack** · 5 SHAKA · 6 GILGAMESH **Foundry** · 7 LADY_TRIEU · 8 WILHELMINA · 9 MATTHIAS_CORVINUS **Holy** | CIVVIS LeapOfFaith, Religious, turn 130 (vs RHAI v5.227) |
| 14 | `bf9cd3a256` | -1373295615 | 0 MVEMBA **Tourist** · 1 SUNDIATA_KEITA · 2 HARALD_ALT **Jack** · 3 JOAO_III · 4 WILHELMINA **Tally** · 5 TAMAR · 6 LADY_TRIEU **Forward** · 7 GILGAMESH · 8 JADWIGA **Holy** · 9 GENGHIS_KHAN | CIVVIS LeapOfFaith, Religious, turn 137 (vs RHAI v5.227) |
| 15 | `de3b9c1680` | 1453045249 | 0 HAMMURABI **Jack** · 1 BASIL · 2 KRISTINA · 3 PEDRO **Holy** · 4 GILGAMESH · 5 DIDO · 6 PHILIP_II **Forward** · 7 MONTEZUMA · 8 TRAJAN **Siege** · 9 BARBAROSSA **Moonshot** | RHAI v5.227, Sweden, Culture, turn 133 |
| 16 | `8b38a2f2a6` | -105777407 | 0 SUNDIATA_KEITA **Holy** · 1 JAYAVARMAN **Forward** · 2 KRISTINA · 3 LADY_TRIEU · 4 ABRAHAM_LINCOLN · 5 LAUTARO **Jack** · 6 SALADIN · 7 PACHACUTI · 8 AMANITORE **Tally** · 9 TOKUGAWA **Foundry** | RHAI v5.227, America, Culture, turn 135 |
| 17 | `6400c3852c` | -54403839 | 0 LAUTARO **Jack** · 1 KUBLAI_KHAN_MONGOLIA **Moonshot** · 2 JOAO_III **Tourist** · 3 JADWIGA · 4 HARALD_ALT **Forward** · 5 MVEMBA · 6 SHAKA · 7 JOHN_CURTIN · 8 CLEOPATRA_ALT **Holy** · 9 MANSA_MUSA | CIVVIS CultureShock, Science, turn 152 (vs RHAI v5.227) |
| 18 | `2075fea040` | 667035137 | 0 TOKUGAWA **Foundry** · 1 TOMYRIS **Moonshot** · 2 SALADIN_ALT · 3 TRAJAN · 4 POUNDMAKER **Tally** · 5 GANDHI · 6 LADY_SIX_SKY **Tourist** · 7 ROBERT_THE_BRUCE **Holy** · 8 HARDRADA · 9 PHILIP_II | CIVVIS HammerTime, Science, turn 148 (vs RHAI v5.227) |
| 19 | `d9465a9901` | -26427775 | 0 TAMAR **Jack** · 1 CHANDRAGUPTA **Tourist** · 2 KUPE **Forward** · 3 PACHACUTI · 4 SEONDEOK · 5 JOHN_CURTIN **Moonshot** · 6 LADY_SIX_SKY **Holy** · 7 MVEMBA · 8 ELEANOR_FRANCE · 9 NADER_SHAH | RHAI v5.227, France, Culture, turn 112 |

### Series 6

Three games, asked for by the operator on 2026-12-30: Series 5's table with RHAI at
level 4, Prince, the same as CIVVIS. So neither side has a difficulty bonus, and RHAI
keeps the discounts it gives its own seats at every level. Everything else is Series 5
as it is from Game 7 on, its [lobby](#the-lobby-of-series-4-and-5) included:
`SERIES=6 LAST_GAME=3 tools/ops/series5.sh 1`. Each game plays the newest `main` at
its start. The games run on `mbp-m5-max-128`.

| Game | Build | Map seed | Seats (0 first) | Winner |
|---:|---|---:|---|---|
| 1 | `c5c96a8a` | 1917743489 | 0 PETER_GREAT **Jack** · 1 JAYAVARMAN · 2 VICTORIA **Holy** · 3 PHILIP_II · 4 PACHACUTI **Moonshot** · 5 DIDO · 6 MENELIK · 7 CHANDRAGUPTA **Siege** · 8 JOHN_CURTIN · 9 WILHELMINA **Tourist** | CIVVIS MoonshotFactory, Science, turn 149 |
| 2 | `8122d43a` | -1075719423 | 0 AMANITORE **Moonshot** · 1 POUNDMAKER · 2 SHAKA **Holy** · 3 ROBERT_THE_BRUCE **Tourist** · 4 WILHELMINA **Siege** · 5 LAUTARO · 6 PHILIP_II · 7 GITARJA **Jack** · 8 CYRUS · 9 SALADIN | CIVVIS MoonshotFactory, Science, turn 153 (Civ VI crashed on turn 117; played on from the save of turn 110) |
| 3 | `3f93c651` | 955981185 | 0 HAMMURABI **Holy** · 1 DIDO **Siege** · 2 TAMAR · 3 MATTHIAS_CORVINUS · 4 LAUTARO **Jack** · 5 ALEXANDER · 6 WU_ZETIAN **Tourist** · 7 CATHERINE_DE_MEDICI · 8 KRISTINA · 9 TRAJAN **Moonshot** | CIVVIS LeapOfFaith, Religious, turn 132 (Civ VI crashed on turn 104; played on from the save of turn 100) |
