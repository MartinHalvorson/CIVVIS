# CIVVIS AI fix for Civilization VI

**CIVVIS AI fix** replaces Civilization VI's built-in computer opponents in
Single Player with a full custom, open-source AI engine built and tested across
millions of simulated games at [civvis.ai](https://civvis.ai).

Unlike ordinary AI mods that only adjust Firaxis's priority tables, CIVVIS
actually plays each rival's Single Player turn: using only what that rival can
see (full fog of war), it chooses research and civics, manages cities and
districts, negotiates fair deals (with optional Quick Deals support), and moves
and fights with every unit individually. Civ VI validates every order under
standard rules. It is a fast, deterministic game AI (not an LLM — no API key or
internet needed, and base game files are never modified). The
[planner](CIV6_PLANNER.md) runs offline on your computer — you only need the
Steam Workshop subscription, with no external app required.

> **New to CIVVIS?** Jump straight to the player guide below, or visit
> [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/)
> for visual setup steps, a comparison against Firaxis and weight-tweak mods,
> and the optional desktop app.

**Quick navigation**
* **For players:** [Playing & quick start](#playing) ·
  [Choosing an AI difficulty (`CIVVIS bonuses`)](#choosing-an-ai-difficulty) ·
  [Multiplayer & Hot Seat](#multiplayer) ·
  [Victory warnings](#when-a-rival-is-close-to-winning) ·
  [Checking status & troubleshooting](#checking-a-civvis-opponent) ·
  [Offline `Your Elo` estimate](#your-elo) ·
  [How opponents choose strategies](#what-opponents-do)
* **For maintainers & contributors:**
  [Building & verifying the Workshop item](#building-and-checking-the-item) ·
  [Steam Workshop visual gallery](workshop_gallery/README.md) ·
  [Full Single Player engine architecture](#the-full-engine-in-single-player) ·
  [Desktop Hot Seat companion](#desktop-hot-seat-companion)

### At a glance

| How CIVVIS works vs. Firaxis & weight-tweak mods | Start in 3 steps inside Civ VI |
| --- | --- |
| ![How CIVVIS AI fix works](workshop_gallery/01-how-civvis-works.jpg) | ![Start your first game in 3 steps](workshop_gallery/02-three-step-setup.jpg) |
| **Nine AI strategies** | **Tested in the CIVVIS simulator, verified in real Civ VI** |
| ![Nine strategies](workshop_gallery/03-eight-strategies.jpg) | ![Real Civ VI and live browser simulator](workshop_gallery/04-real-civ6-and-simulator.jpg) |
| **Built-in tools, victory threat alerts & offline Your Elo** | **Independent AI bonuses (zero-bonus Prince to Deity+2)** |
| ![Built-in tools, victory threat alerts, and offline Your Elo](workshop_gallery/05-in-game-tools-and-alerts.jpg) | ![Independent AI bonuses from zero-bonus Prince to Deity+2](workshop_gallery/06-independent-ai-bonuses.jpg) |

### Version 21 in Single Player

* Opponents use less memory. In one Large game on Windows with nine
  opponents, total Lua memory at turn 100 fell from about 1,670 to 1,280 MB.
  Results vary by game.
* Loading a save releases old planners and skips defeated opponents.
  Liberated opponents get their strategy back. Autosaves keep computer
  players in their own seats.
* Opponents defend exposed cities, repair Spaceports and try to disrupt
  rival launches. Idle soldiers patrol less often. Opponents recheck plans
  made during your turn before acting on them.
* Opponents can choose a new government after a World Ideology vote.
  Heroes stick to their assignments. Builders avoid unusable traps and
  towers in Zombie Defense.
* Your Elo uses the opponents in your game and updated ratings based on
  recorded games. Existing saves keep their opponents and settings.

### Version 20 in Single Player

* Opponents can start planning while you play. They wait until their turn to
  act and check whether changes such as a declaration of war invalidate the plan.
* **RunUpTheScore** is the ninth strategy. It collects early points from
  districts and wonders, then looks for a victory it can still reach. Choose
  it under **Choose AI** in a new game. The Science strategy has a new name,
  **MoonshotFactory** (formerly MoonshotMaven).
* In **Quick Deals → Purchase**, each item has its own row and shows the
  lowest price both the opponent and Civ VI will accept. Prices beyond your
  budget appear in red.
* **Your Elo** now accounts for the strength of CIVVIS opponents and for a
  space expedition nearing its destination. The estimate during a game can
  change. The rating for a finished game follows the same rules as before.
* Existing saves keep their opponents. The Spy repair introduced in version
  19 also applies when loading a save from an earlier version directly.

### Version 19 in Single Player

* Fixed a crash when Civ VI and CIVVIS both tried to move an opponent's Spies.
  In saves from version 18 or earlier, CIVVIS replaces affected opponents'
  Spies with ones that keep their promotions and experience. This interrupts
  active missions. During the first 40 turns after the upgrade, a Spy that
  returns from a journey can be replaced again if Civ VI gives it a new ID.
  Three saves that crashed in version 18 resumed in testing.
* A rival whose last units are still ready no longer parks them hundreds of
  times as its turn ends. In one long game with nine rivals that had cost about
  10 seconds a round from turn 136 on.
* Between the rivals' turns the mod asks Civ VI about open talks and deals only
  while its game core rests. A look at the wrong moment stopped the game once
  while a save was loading.
* On Windows, rivals decide in Civ VI what the same planner decides everywhere
  else. The game's own Lua there gets comparisons with a NaN wrong, so a tile
  that was not valued yet counted as worth nothing, and rivals could stop
  building Settlers. In one real game played on from the same turn 40 save,
  five rivals had 14 cities at turn 65, against 9 with version 18. The Mac game
  does not have this fault: 678 decisions recorded there with older versions
  are all the same in standard Lua.
* Rivals count the policy slots Civ VI shows for their government. When a mod
  gives a known government other slots, they fill those and no others.
* Rivals use their policy cards under a government that a mod added.
* A mod that replaces the trade windows, such as Better Deal Window, no longer
  lets a trade past the rivals' own price check.
* When two of a rival's cities work on a project that is done once and one of
  them finishes it, the other keeps its work instead of losing it.
* In a late start, rivals spend their Governor titles in one turn, so more of
  them end their turn without the short switch to their seat: 25 of 42 rival
  turns in one recorded start, 12 of 42 in version 18.
* Saves carry over.

### Version 18 in Single Player

* Rivals think faster. Over 100 rounds on a Standard map a rival's turn took
  1.0 s on average, 13% less than in version 17. On the same late saves,
  Standard and Huge, it took about 7% less. The slowest turns gain the most:
  a rival no longer plays out a war that no luck could win.
* A rival ends its turn as soon as Civ VI has carried out its last orders. It
  used to wait 0.16 s first at the median, and now waits half as long.
* The End Turn button no longer names the rival whose turn it is.
* In a duel, or against the last rival left, that rival's turn also ends
  without the short switch to its seat, so the map does not flicker there.
* Rivals choose their victory by the number of players. In a duel without
  Religious Victory the rival plays for Culture. With three or four players
  the Diplomacy rival does. With eight or more the Culture rival plays for
  Science.
* Saves carry over.

### Version 17 in Single Player

* A rival's turn ends without the short switch to that rival's seat. The map
  no longer flickers or drops frames there, and the sounds of rivals' units
  no longer play while you wait.
* Late in a long game, a rival's trade routes and build menus are read over
  several draws, so the interface no longer stops for them.
* The End Turn button no longer names the rival whose turn it is.
* The strategies are those of version 16. Saves carry over.

### Version 16 in Single Player

* The interface, map view and sound stay steady as each rival ends its turn.
  You can pan, zoom, inspect a city or select a unit while rivals plan.
  **Hide HUD between turns** in Advanced Setup hides the interface once for
  the whole wait instead.
* Rivals check more of their orders against what Civ VI did. They try
  another way after a refused move, build, promotion or policy card, and
  wait for a walk, attack or new city to finish before they plan on.
* In games without teams and with at least three players, rivals stop making
  friendships and alliances with a person who runs away with the game. They
  can go to war over that person's Culture lead. While another rival can
  still win by Religion, they leave this to the crusade.
* New local games show the strategy names of the rivals you have met.
  HolyRoller is now **LeapOfFaith**, TouristTrap is **CultureShock** and
  ProdMaxxer is **HammerTime**. Saves keep the strategies they started with.
* **Strongest** gives one of three, five or seven rivals the Religious race.
* The pause menu shows an early Elo estimate from Online turn 10 or Standard
  turn 20.

### Version 15 in Single Player

* Rivals wait for a Friendly opinion and eight turns of contact at Standard
  speed before asking for friendship. Different rivals space requests out.
* The trade screen drops one-sided gifts from rivals. Peace deals, alliances
  and Gold for active aid requests can still reach you.
* Rivals can pursue the Manhattan Project, Operation Ivy and both types of
  nuclear device. They weigh the value of the target, whether a launcher
  can reach it and how many weapons they already have.
* The camera follows visible rival movements and combat. It respects your
  off-turn combat camera setting, Quick Movement and Quick Combat. Move the
  map while rivals play and it stops following until you have left the map
  alone for eight seconds. If you open a city during a rival's turn, the
  camera waits until you close it. Attacks on your own units are still
  shown, as in Civ VI. You can keep looking around the map as each rival
  finishes. The mod filters rival notifications during the brief switch.
* In Barbarian Clans, anti-cavalry camp defenders stay on guard. The change
  leaves scouts and raiding parties in the field alone.

## Playing

The [CIVVIS AI fix public beta](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
installs through Steam. Check the version in **Additional Content → Mods**. The mod
supports Standard Rules, Rise and Fall and Gathering Storm.

1. Close Civ VI and choose **Subscribe** on the Workshop page. Let Steam finish the download.
2. Launch Civ VI and open **Single Player → Create Game**.
3. Leave **Choose AI** on **CIVVIS - civvis.ai lineup**, choose your
   difficulty and start. Leave opponents set to **Computer**.
4. After a computer rival plays, open **Reports → Global**. Look for
   **CIVVIS active** on the report button. Before the first rival turn it
   reads **CIVVIS ready**.

In Gathering Storm, look for **Choose AI** below **Game Modes** on
the regular Create Game screen or above difficulty in Advanced Setup.
If it is missing, check **Additional Content → Mods** and make sure
CIVVIS AI fix is enabled. For all five specialties, choose **Mixed AI Strategies**
in Gathering Storm with five computer opponents and all victories enabled. If a leader
cannot recruit a Great Prophet, an eligible opponent can take the
religion opening instead.

If Steam shows **Subscribed** but the version is older than the
[Workshop change notes](https://steamcommunity.com/sharedfiles/filedetails/changelog/3859997201),
close Civ VI and check that Steam is online and signed in on this computer.
Steam can show an older installed copy while signed out. Let **Downloads**
finish, then reopen Civ VI and check the version in **Additional Content → Mods**.
Keep a single copy. Copying another version into Mods can load two controllers.

If Civ VI reports a startup script error, keep the save and its required mods.
Try a separate new game with just AI fix enabled among your community mods.
If it starts, restore the other mods in small groups to identify which
combination needs attention. Restore the original selection before loading
the save.

The tutorial, the scenarios and the rulesets of other mods keep their own
opponents. Their screens show none of these choices and the CIVVIS report stays
away, whatever a saved game says. Up to version 12 CIVVIS played there too: in a
scenario choose **Firaxis (original AI)**, and for the tutorial switch the mod
off under **Additional Content → Mods**.

New Single Player games use **CIVVIS competition tactics**. Rivals
keep their victory goals and use the [competition settings](CIV6_PLANNER.md)
for economic and military decisions. A domination rival with a strong
army can go to war earlier. Uncheck **CIVVIS competition tactics**
in **Single Player → Advanced Setup** for the civvis.ai settings.
**Faster CIVVIS turns** works independently.

**Turns getting slower in a long game?** Save, close Civ VI, start it again and
load the save. On a computer with little memory Windows moves more and more of
a long game to the disk, and a fresh start brings it back. On a laptop with
4 GB, a Small map and five rivals, turns around turn 150 took 49 to 154 seconds.
After the restart the next 13 took 29 to 43 seconds.

If the interface flashing between rivals bothers you, check **Hide HUD
between turns** in **Single Player → Advanced Setup** before starting a game.
The main interface and yield icons disappear once when the first CIVVIS
opponent starts. They stay off until your next turn. You can still watch
the map, answer leaders and press Esc to open the pause menu. The option
starts off and older saves keep their usual interface.

**Want shorter waits late in a big game?** Set **Opponent animations** in the
same place. Civ VI plays every march and battle you can see before a turn
ends. **Fast** shows them all at three times the speed. **Skip** leaves the
marches out, and the camera does not follow them. Battles are then as short as
with Quick Combat. Both are only for those you are at peace with. You see
anyone you are at war with, and barbarians, as your own **Quick Movement** and
**Quick Combat** options say, and your own turn does not change. The option
starts at **Normal**, and a game has to be started with it.

New Single Player and Hot Seat games have **Show CIVVIS strategies** on
by default. After you meet a CIVVIS opponent, hover over their leader portrait
at the top right. Below the usual name you’ll see a line like
**Lv 8 (Deity) CIVVIS LeapOfFaith 20261224**. The date identifies the mod
build. The name identifies the assigned strategy even if the opponent
changes their immediate goal.

To hide the names, uncheck **Show CIVVIS strategies** below **Choose AI**
before starting. On older builds you may need to check the box to see them.
Existing saves keep their setting. **CIVVIS open playbooks** controls recent
decisions separately and starts off.

In Single Player, **CIVVIS active** under **Reports → Global** confirms that the game received the
built-in planner's orders for a rival. Civ VI can decline individual orders.
**Connected** confirms only that the mod answered a request for priorities.
The mod plans units, cities and deals on your computer. Large empires
can take longer to play. You can look around your empire while a rival plans.
While you pan or zoom, the built-in planner can pause more often so the
map updates sooner. It resumes its usual pace when the camera stops or
the game is running slowly.

Most rivals can end their turn while you keep control of the map. A rival
who can spend a Governor title or place an idle Governor may still need a
brief switch. You can also see a pause after a denouncement or if the game
refuses to advance. For faster planning in
Gathering Storm, the [optional desktop app](#the-full-engine-in-single-player) runs the same
deployment strategies natively. Start a new game to change your lineup.

| Choose AI | What happens |
| --- | --- |
| **CIVVIS - civvis.ai lineup** (local default) | Draw from the site's published ranking. Keep each rival's strategy on reload and when switching between the app and standalone play. |
| **CIVVIS - Mixed AI Strategies** | Computer opponents start with different specialties, taking the highest-rated eligible openings first at smaller tables. |
| **Firaxis (original AI)** | All computer opponents keep the original AI. CIVVIS strategies and the report stay off for this game. |
| **CIVVIS + Firaxis** | Computer opponents alternate in slot order, beginning with CIVVIS. Use at least two to face both. |
| **Strongest** | Rivals aim for Science and Culture when both are available. In Single Player with three, five, seven or nine computer opponents and all five specialist victories enabled, one eligible rival pursues Religion. |
| **JackOfAllTrades** or **ForwardSettle** | Both names use the same adaptive plan, including expansion when another city can pay for itself. |
| **HammerTime** | Build industry before choosing a victory. |
| **RunUpTheScore** | Collect early points from districts and wonders, then turn to an open victory. |
| **A named specialist** | Pursue the selected victory while it remains possible. |

### Choosing an AI difficulty

In a new game, select a CIVVIS lineup under **Choose AI** and open
**Advanced Setup → CIVVIS bonuses**. Pick **Lv 4 (Prince) - No bonuses**
for the base AI or **Lv 8 (Deity)** for full Deity bonuses. You can go up
or down independently of your own difficulty. **Match game difficulty**
is the default: no AI bonuses for CIVVIS opponents up to Lv 4 (Prince), and
those of your chosen game difficulty from Lv 5 (King) to Lv 8 (Deity).

**The conditions of the explicit levels are fixed.** Steam updates the item on
its own, and a desktop app that is already installed compares
`CivvisBonusesPicked` and `CivvisExactOpening` with exactly the values it knows
(`civ6_solo._needs_helper`). With one more value it refuses the whole item and
asks the player to finish updating it. A new choice gets a condition of its own
and the same files under new names, as `CivvisMatchDifficulty` does
(`rivals.MATCH_FILES`).

| CIVVIS setting | Science, Culture, Faith | Production, Gold | Unit XP | Combat Strength | Extra military units | Builders | Extra Settlers |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Lv 1 Settler, Lv 2 Chieftain, Lv 3 Warlord | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| **Lv 4 Prince, no bonuses** | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Prince with Firaxis bonuses | +8% | +20% | +10% | 0 | 0 | 0 | 0 |
| Lv 5 King | +16% | +40% | +20% | +1 | 1 | 1 | 0 |
| Lv 6 Emperor | +24% | +60% | +30% | +2 | 2 | 1 | 1 |
| Lv 7 Immortal | +32% | +80% | +40% | +3 | 3 | 2 | 1 |
| **Lv 8 Deity** | +40% | +100% | +50% | +4 | 4 | 2 | 2 |
| **Lv 9 (Deity+1)** | +48% | +120% | +60% | +5 | 5 | 3 | 2 |
| **Lv 10 (Deity+2)** | +56% | +140% | +70% | +6 | 6 | 3 | 3 |

**First-game tip:** Because CIVVIS commits to real victory paths instead of
relying purely on huge handicaps, try **Lv 4 (Prince) - No bonuses** for your
first match (even if you normally beat stock Emperor–Deity), then step up
through King, Emperor, Immortal, Deity, or Deity+2 as you want more pressure.

These are bonuses on top of a civilization's ordinary abilities and start.
The first three levels differ in the help Civ VI gives **people**. Set your
own difficulty to Settler, Chieftain or Warlord to get that help. In Standard
Rules, assisted Prince through Deity also give one through five technology
and civic boosts each. Rise and Fall and Gathering Storm omit those boosts.
**Lv 9 (Deity+1)** and **Lv 10 (Deity+2)** extend the [bonus scale](CHEAT_SCALE.md) past Deity.

Try **CIVVIS + Firaxis** with the game on Deity and CIVVIS on **Lv 4**.
In an Ancient start, a CIVVIS opponent gets its ordinary Warrior and Settler.
Its Firaxis neighbour starts with five Warriors and gets a Builder and a
Settler at each of its first two cities. Later starts through Information
use the military units for that era. Unique replacements still apply.
Human players and city-states keep their normal rules.

After a turn, hover over the confirmed level in **Reports → Global →
CIVVIS active** (reads **CIVVIS ready** on turn 1 before the first opponent
plays). The display reads what opponents received. A version 9
Prince save still shows **Prince / Firaxis bonuses**. Keep the mod enabled
on reload. Start a new game to change levels. The picker stays hidden for
**Firaxis (original AI)**, WorldBuilder, scenarios and other rulesets.
Single Player works with or without the companion app.

**Still on the original Steam version 8?** Open **Single Player** in the
companion before starting Civ VI. If the game is already open, quit to
desktop and restart it once when prompted. The companion adds this picker
beside that version in **CIVVIS Single Player**. Keep both mods enabled when
loading the save. The original version's report has no level indicator.
Check the companion window after each CIVVIS rival has played a turn.
It confirms the level from the rivals' own game data. If Steam updates AI
fix while the companion is closed, the helper steps aside when the game
loads. The companion removes its own helper on its next launch once it has
checked the download. It never edits your subscription.

### Playing with other mods

AI fix is made to share a game with other mods. Keep it enabled while continuing a
save that uses it. What to expect:

* **One AI overhaul at a time.** The built-in planner does not read Civ VI's own AI
  lists, so another AI mod shapes city-states and **Firaxis (original AI)** opponents
  only. RomanHoliday's AI Rework 5 can also give orders from its own scripts, to
  CIVVIS opponents too.
* **New units, buildings, districts, Wonders and policies.** The planner knows Gathering
  Storm and Better Balanced Game. It leaves other additions alone and plays on. You and
  city-states can use them.
* **Changed technology and civic trees**, Tech and Civic Shuffle included. The planner
  asks your game what each opponent can research. It finds its way around technologies
  and civics it does not know, and passes over those a mod has removed.
* **Changed game speeds.** A speed from another mod is planned as the standard one
  whose costs are nearest.
* **AI difficulty.** Lv 1 to Lv 8 take the place of Civ VI's own bonuses. If another mod
  has replaced those, or the units computer players start with, its rules stay.
* **Giant maps.** The first eleven opponents get the built-in planner, the others the
  mod's simpler scripts. Turns take longer on a larger map.
* **Better Balanced Game** needs Gathering Storm.

For a comparison with RomanHoliday's AI Rework 5, see the
[Series 2 games](https://www.youtube.com/watch?v=RYNqz1fOMP4&list=PLFgHzFIVy5gw&index=17).
These were Hot Seat games with desktop CIVVIS in fixed seats and RHAI
5.222 Beta. The series did not test Single Player Workshop turn times.

If a game with other mods goes wrong, switch the others off under **Additional
Content → Mods**, add them back a few at a time, and report it on the Workshop page
which one clashes.

### Multiplayer

For **Multiplayer → Hot Seat**, leave at least one slot set to **Computer**.
The same **Choose AI** and **CIVVIS bonuses** settings apply to computer
opponents. The [local scripts](#strategy-priorities-and-fallback-behavior)
set priorities and give selected orders, such as choosing research and
moving Settlers. Civ VI handles combat. The mod runs its full battle
planner only in Single Player. Pass the game between human players as usual.

**Network play is experimental.** In a new LAN, Internet, cross-play or
Play by Cloud game, the host opens game options and changes **Choose AI**
from **Firaxis (original AI)** to a CIVVIS lineup. Then set **CIVVIS bonuses**.
Everyone needs the same version of the mod. To host without that requirement,
disable the mod before creating the game. Older network saves with no lineup
keep their original AI.

In network games CIVVIS sets the computer opponents' strategy priorities
and bonuses. Civ VI issues the orders. Local UI orders, rival playbooks,
extra warnings and the desktop engine stay off. A computer slot keeps its
original place in the rotation across disconnects and reloads. Leave the
same slots to the AI throughout the game. Changing who plays a seat cannot
undo its starting units or bonuses.

### When a rival is close to winning

Civ VI warns you when another civilization nears a Culture Victory, but has
no such warning for the other victories. In a game with CIVVIS opponents you
get a notification when:

- a foreign religion leads in a third of the civilizations, then in two thirds
- a foreign religion leads in your civilization, or is one city short of it
- a foreign religion leads in every civilization but one
- a rival needs two more launches for a Science Victory, then one, and when
  its expedition has left
- a rival is four points or less from a Diplomatic Victory

Click one to see the place: the city of yours that decides, or the rival's
capital if you have explored it. Each notification comes once in a game, and
a newer one takes the place of the last about the same kind of victory.

World Rankings shows the same facts. A civilization you have not met is never
named. Teammates and victory types that are switched off cause no warning.
Network games have none.

### Checking a CIVVIS opponent

After playing a turn, open **Reports** (the scroll icon at the top right)
and click the CIVVIS button under **Global** (it reads **CIVVIS active** once
the built-in planner is running, or **CIVVIS ready**, **CIVVIS app**, or
**CIVVIS AI fix** depending on status). The top line shows
your lineup. **Connected** means the game has asked AI fix for a strategy
and received an answer in this session. Hover for the turn or a setup hint.
No logs or additional downloads are needed.

| If the report shows | What to do |
| --- | --- |
| CIVVIS ready | The planner is waiting for its first turn. |
| CIVVIS active | The built-in planner has sent orders this session. |
| CIVVIS partial | One opponent's turn went by without the planner. Civ VI plays that opponent with the Workshop priorities until the planner comes back for it, and the others keep theirs. Nothing to do. |
| CIVVIS app | A desktop controller was already running when the game loaded. |
| CIVVIS stopped | Hover for details. Civ VI is giving orders with the Workshop priorities. Reload your save to retry. If it stops during play, a line at the top of the screen says so once. |
| AI level unconfirmed | The game has no record of the chosen level. Check for a mod that changes starting units or difficulty and start a new game. |
| Mixed AI bonuses | The save has different bonuses among the CIVVIS seats. This can happen with an older save. |
| Units pending | A CIVVIS opponent needs room for a bonus unit. Placement retries each turn, including after a reload. |
| Waiting | Let the computer opponents play a turn and reopen the report. This can also happen right after loading a save. |
| No computer opponents | Set rival slots to **Computer** in a new game. AI fix leaves the human slots to you. |
| Check setup | The planner encountered an error. Try a new game with only AI fix changing the AI. |
| Unconfirmed | The report could not reach the gameplay script. Check that AI fix is enabled, then try a fresh game. |
| No CIVVIS opponents | In a combined game, only Firaxis opponents remain. |
| No CIVVIS AI fix entry under Reports | If you chose Firaxis, this is expected. Otherwise close Civ VI, let Steam finish downloading, then check **Additional Content → Mods** and start a new game. |

The **Victory pace** page compares your turn to CIVVIS tournament games.
The shaded bars show the middle half of recorded wins of each type, scaled
to the selected speed. The gold mark shows the current turn. Hover for sample
sizes. Use **Next** and **Previous** for strategy guides. Press **Escape**
or choose **Close** to return to the map. To see decisions by opponents you
have met, enable **CIVVIS open playbooks** in Advanced Setup. Each page
explains the most recent decision and lists up to three changes. This is
off by default. A change of local player closes the panel.

### Your Elo

**Pause before saving or quitting** to see your estimated Elo below the
game icons. You can stop there without recording a win or a loss. In a
local game with an Ancient Era start, the first reading depends on speed.

| Speed | Online | Quick | Standard | Epic | Marathon |
| --- | ---: | ---: | ---: | ---: | ---: |
| First turn with Early Elo | 10 | 14 | 20 | 30 | 60 |
| First turn with Est. Elo | 20 | 27 | 40 | 60 | 120 |

Your Elo says how strongly you are playing **this game**, on the scale of the
Firaxis AI's difficulties: Prince is 1000, King 1386, Emperor 1662, Immortal
1866 and Deity 1944. It starts from the empire you have built, then moves up
or down with your chance of winning and how many rivals you are ahead of. A
win always ends above where you started, and at least level with the strongest
opponent you beat. A loss never does. **Early Elo** uses a small sample and can
be hundreds of points off.

For a breakdown, open **Reports → Global**, click **CIVVIS active**
(or **CIVVIS AI fix**), and select **Your Elo**.
It names the closest difficulty, and says what a win would make your Elo and what
a loss from here would leave.
It compares your score, Science and Culture with Prince and Deity AI at
the same stage and highlights your strongest measure. You can check before
meeting anyone, though until then only your own empire counts. Reopening
either screen recalculates the estimate, including after loading a save.

This is a rough estimate for **one game**. It reads of your rivals only what
the World Rankings show of those you have met. At the end of a game against
individual AI opponents the actual result takes the place of the chances.
Look for **Est. Elo** beside the tabs on the end screen. Hover for the
breakdown. The estimate stays local. It adds nothing to the public leaderboard
or your save.

Team games, games with other people and games with unconfirmed difficulties
rate your empire alone, without the result. Later-era starts have only a
result estimate. In Hot Seat
each person sees their own figures. Switching players hides the report.

## What opponents do

**CIVVIS - civvis.ai lineup** uses the ranking packaged with this
version. For one opponent you face the highest-rated available plan.
With two to four opponents one seat rotates. With five through nine, two
seats rotate. The highest-rated available strategies take the other seats.
The game seed selects the remaining names without replacement and shuffles
the seats. Larger tables start over after all nine. Disabled victories remove
their specialists. A rival who cannot recruit a Prophet can swap with an
eligible rival.

JackOfAllTrades and ForwardSettle have separate entries and share a planner.
In Single Player it hears which strategies the other rivals
drew. It leaves Religion to LeapOfFaith and then plays for Culture, and no
rival but LeapOfFaith founds a religion
([details](#the-full-engine-in-single-player)). The priority scripts,
which play in multiplayer and after a fault, go by the computer slot
instead: on a normal six-player start the last one opens for Diplomacy, the
preceding one can compete for a Prophet, and earlier slots favor Culture.
Table size, later starts, short clocks and disabled victories can change
that opening.

The save keeps the draw by slot. A returning civilization gets the same
strategy even if a Workshop update changes the ratings. **Mixed AI
Strategies** and earlier saves with their own assignments keep those choices.

Version 10 added **ForwardSettle** and **HammerTime** to the six
names in the original version 9 picker. The three comparison players
ByTheBook, OldGuard and TrainingWheels stay out of the picker.

In Single Player the built-in engine uses the same [named planners](../src/strategies.rs)
and tactical decisions as the current desktop build from the same revision. The
host controls what a rival can observe and which orders are legal.

### Strategy priorities and fallback behavior

The following sections describe the lightweight gameplay scripts used outside
the full planner, including multiplayer and recovery after a controller failure.

With the priority scripts, a named specialist keeps its goal even when another
plan scores higher. An expedition already in flight or an available
Statue of Liberty worth the last four points can still take priority.
A leader who cannot found a religion can change course. Mixed and
Strongest still adapt to the position.

In a local game, the expansion plan counts every Settler on the road and
in production. An empire with at least two cities and a land soldier for
each can support one Settler plus one per two cities, up to six. Other
empires plan for one at a time. The planner asks at most one additional
city per turn, and only when it knows of a reachable site for the new
Settler. HammerTime can first train a Builder when the estimated return
covers its cost in 40 Standard-speed turns.

HammerTime favors production, Workshops, Factories and Industrial Zones.
Its research targets Construction, Apprenticeship, Education and
Industrialization. After 48% of the game clock it takes the first open
race in order of Science, Culture and Diplomacy, with a balanced Score
plan as the fallback. Shorter turn limits shorten the opening.

| Playbook | Opening | Later priorities |
| --- | --- | --- |
| LeapOfFaith | Astrology, Holy Site, Great Prophet | Temples, Apostles and defending a threatened majority |
| CultureShock | Theaters and writers | Museums, Flight, Computers and tourism |
| MoonshotFactory | First Campus, libraries | Industry, a Spaceport, launch technologies and projects, then lasers in Gathering Storm |
| SwingVote | Explore, earn envoys and build influence | Favor, competitions and a coastal Statue of Liberty bid in Gathering Storm |
| SiegeTheDay | Assemble melee and ranged units | Siege support, original capitals and air power |

AI fix adapts the [CIVVIS roster](../src/strategies.rs) and decisions from
[early expansion](../src/ai/advanced/early_settler_floor.rs), the
[ForwardSettle payback test](../src/ai/advanced/no_city_limit.rs), the
[cultural core](../src/ai/advanced/culture_core_ends_expansion.rs),
[religious campaign](../src/ai/advanced/religion_seat_fields_apostles.rs),
[diplomatic wonders](../src/ai/advanced/diplo_wonder_claim.rs),
[the first Spaceport](../src/ai/advanced/launch_pad_holds_its_queue.rs),
[Spy training](../src/ai/advanced/science_denial_trains_spies.rs) and
[victory defense](../src/ai/advanced/victory_heuristics.rs). The opening
rankings and victory pace chart use tournament results at build time.
Those ratings describe the source strategies. AI fix needs its own in-game
benchmarks.

Alongside native AI priorities, CIVVIS can issue specific orders for its
computer opponents. It can put a Library or University ahead of other
construction, choose an available district site or use a faster city for
a space project. A founder can pursue Theology and build a Temple so it
can buy Apostles. It also leads some units (see below).

A rival can choose an unlocked government when the switch would cause
no anarchy. While a switch is pending it leaves policy cards alone.
In Single Player, a rival with a full deck chooses its cards as its
turn opens in the interface. This keeps a free swap from undoing a choice
the game just made in another slot. A rival can fill vacancies immediately.
A free policy change needs a complete set of legal cards. The rival can
weigh its districts, buildings, population and city-state bonuses. With
paid units and at most eight turns of gold left at the current deficit,
it can take Conscription or Levée en Masse. It can give up Limes for
the discount when it sees no siege or wall construction. A wall already
queued counts even before production starts. During a siege it keeps
Bastions and can add it in a vacant military or wildcard slot.
If a yield bonus would take the last vacancy, urgent upkeep comes first,
then Bastions.

After 60 turns at Standard speed, a rival with less than eight turns of
gold left can favor gold in cities of four or more citizens. It keeps
saving until it has a positive income and at least 150 gold. From turn
90 it can favor production in cities with at least five citizens and
less than 20 production per turn. That preference ends at 25 production
or when gold takes priority. The start turns scale with game speed.
Both settings move citizens between jobs. Cities pay the usual costs.

In Gathering Storm, the mod changes how computer opponents weigh the
World Congress votes on Diplomatic Victory and World Religion. For
example, they can favor taking victory points away. Civ VI casts the
votes. The change applies only to all-CIVVIS lineups. **CIVVIS + Firaxis**
and **Firaxis (original AI)** keep the usual voting preferences.

When a civilization approaches victory, a rival can develop a negative
opinion of its leader. Look for the fear of a winning civilization in
diplomacy. A rival with a strong enough army can declare war if the game
allows it. Friendships, alliances and peace treaties still apply. The
opinion is skipped when two living players share the same leader.

At build time the compiler reads ten [Elo tables](ELO.md) and their recorded
pool games. Two-player games use the Pangaea duel reference. Other games use
six-player Continents. Enabling just one specialist victory selects that
victory's own tournament, even when Score is also on. The other samples
cover full and restricted victory sets. Custom maps and
victory settings may differ. Outcomes with fewer than 30 wins get no timing
estimate. A reference window can increase the weight of a public warning,
such as a Moon landing. It can't trigger a counter by itself.

At setup the mix checks leader and civilization traits for Prophet exclusions.
During play the planner reads a seat's own assets, threats it can see and public standings
for civilizations it has met. A teammate's space projects and diplomatic points
do not trigger countermeasures. A teammate's religion can count toward the
shared religious victory. In a culture race, each rival needs more visitors
than the highest domestic tourist count outside its team. AI fix compares
progress toward each target, including in games without teams.

The planner chooses a long-term objective and at most
one support priority. A distant war can prompt extra defenses while the main
plan continues. A city under attack can temporarily replace that plan with
emergency defense. Even a strong army can be away from home. A ranged or
siege unit within two tiles of a city can trigger a short emergency when
walls are damaged or a major enemy is nearby. Only units detected on
visible tiles count. At peace, a clear report and intact garrisons let
the empire resume its plan early. If the game cannot supply unit
visibility, the original army-strength rule applies.

Opponents count Traders and Spies in production. When an opponent reaches
the Moon, a rival can train a Spy to slow it down. If every city rules
out training this turn, the rival can address another threat or keep
working on its main plan. If a city cannot report its options, the
usual checks on Spy capacity and current production still apply.

Opponents check the recruitment list before chasing a Prophet and city
production options before pursuing the Statue of Liberty. A science
rival can favor research while the next project is locked, then work
on launches or lasers as the technology becomes available.

With **CIVVIS - Mixed AI Strategies** and Science Victory enabled,
most rivals work toward Shipbuilding, Education, Machinery, Chemistry
and Rocketry. A rival racing for a Prophet may take Astrology first.
An opponent focused on conquest leaves research to Civ VI. Picking a
specialist in **Choose AI** gives opponents goals for that specialty.

After Rocketry, many rivals switch to science. A rival near a religious,
cultural or diplomatic win can keep pursuing it. A science rival looks
for Satellites and Nanotechnology. In the base game and Rise and Fall,
it also needs Robotics and Nuclear Fusion for the Mars projects. In
Gathering Storm, a rival uses the part of the Future Era tree it can
see. It can research an available technology to reveal the next step.

A rival can interrupt expensive research for an available prerequisite.
It still pays the normal science cost. After Ideology, a rival can
prioritize Class Struggle and, in a space race, Synthetic Technocracy.
Civ VI chooses whether to adopt a government. Tech and Civic Shuffle
leaves both research choices to the game.

In Gathering Storm, Seasteads and Global Warming Mitigation each
award one diplomatic victory point. When an adaptable rival or
SwingVote is one point short of victory, it can prioritize either
choice as soon as the game offers it. This requires Diplomatic
Victory to be enabled.

While one city handles a launch, others can run Campus or Industrial
Zone projects to earn Great Scientists and Engineers. In Gathering
Storm, a coastal city can build a Flood Barrier between launches to
protect a Spaceport. A rival can order repairs to a pillaged
Spaceport when the city can finish the program more than three turns
sooner than the other available sites, or when it has no alternative.

A specialist you picked builds for its own plan first. Its idle cities
can build Holy Sites from the second city during a Prophet race. After
the opening, their specialty can put a Theater Square, an Industrial
Zone, a Diplomatic Quarter, an Encampment or an Aerodrome ahead of a
Campus. The game must offer a legal site. A conqueror keeps military
training ahead of a school even at peace. With Mixed and Strongest only
the culture plan puts its own district ahead of a Campus, because a win
of nearly any kind waits for Science. SwingVote can start a Statue bid
while leading with at most twelve points left to earn.

After the opening, a rival can keep settling if the expected return
covers the Settler's cost in the time left. In local play it checks good
sites within twelve steps of its cities, across known land and water it
can cross. It sets aside places for existing Settlers. Without that
report, the planner keeps the single queue and relies on a land unit
standing on visible, unclaimed fresh water four to six tiles from home.

Saved player properties hold commitment, defense memory and recent decisions.
Civ VI asks which lists to apply through the same `Call Lua Function` condition used by
`DLC/PolandScenario/Data/PolandScenario_AI.xml:13` and
`DLC/PolandScenario/Scripts/PolandScenario.lua:599-607`.

### Units the mod leads

From version 11 the mod also leads some of a rival's units. They walk tile
by tile, with the moves they have and at the price of the land, and only
over land the rival has seen. All fighting stays with Civ VI.

- **Builders** go to the tile that is worth most: a luxury the rival lacks,
  then a tile its citizens already work. They keep away from enemies.
- **Settlers** choose good free land with fresh water near home, go there
  without delay and found the city. When someone is faster or stands in the
  way they look for another place. A rival with no land left trains no more
  of them.
- **A soldier** goes along with the Settlers of a rival that is behind in
  Science, as nearly all are on Prince and few on Deity. Its Settlers and
  Builders in danger go to safety.

### Cities and trade

A city stays with what it was told until it is done. Civ VI would often give
it other work the turn after. A district that was put aside half done is
finished first. A city with nothing better to do works for the boost of a
technology that comes next, if it can be there in time. The space race has
the last word of the turn: Civ VI used to call a launch city away for a
soldier, sometimes for ten turns. One city puts its Factory where it serves
most of the others. The rival that leads in Science builds the Great Library
and Oxford University. Theater Squares are built only on the way to a
Culture victory. The site of the next district is laid out as soon as the
city has the people for it, because its price is settled on that turn and
only grows later.

**When you offer a rival a deal**, Civ VI's own AI answers first, as before.
What it would take, the rival also holds against its own price: what a luxury
does for its cities, whether the copy is a spare one, what Gold, Diplomatic
Favor or a Great Work is worth to its plan. This is the price the full engine
uses. A deal below it is turned down with the game's usual words. Ask what it
would take and the rival names its terms. It looks at its own cities and
stock, and of yours only at your Gold and your military strength, which the
game shows it too. A rival lends up to 50 Gold or a fifth of its treasury; a
friend or an ally gets any loan that pays.

What Civ VI's AI refuses stays refused. Gifts, peace deals and the offers a
rival makes you stay as the game has them. A war, an alliance, a city, a captured
Spy or a Corporation's Product has no price here, so the game decides, as long as the
rest of the deal costs the rival little and does not disguise underpriced goods.
When the optional mod Quick Deals is installed, the same two answers decide
there: an offer of a CIVVIS rival is listed only when Civ VI's AI takes it and
it meets the rival's own price, in Sale, Purchase and Exchange. Its row opens
the trade screen with those terms for you to accept. In Sale and Exchange the
other rivals keep Quick Deals' own behavior.

Purchase lists everything a rival can sell you, one row for each good. Quick
Deals itself puts all that a rival has to spare, and you lack, into one offer
at one price, and shows nothing when that is more than you have. With this mod
the last copy of a luxury, one you own already and a stockpile below Quick
Deals' limit have their rows too, and the list of kinds also has Open Borders,
cities and captured Spies. Each row shows the least Gold for which both the
rival and Civ VI's AI let the good go, to the coin. This holds for every AI
rival, also one that Civ VI's AI plays.

A price above your means stays in the list in red, and its tooltip says what
you have. A rival's own price is known however high it is. What has no such
price, a city for example, shows `>` and your Gold: Civ VI's AI was offered all
of it and refused. That is not the same as "for no sum", so the list never says
priceless. What the trade screen greys out, as a capital, is left out. "View
deal" on a row you cannot pay opens the trade screen with the good alone, for
you to offer something else.

### Research, cards and envoys

A rival that is behind in Science picks its first technologies by its land:
Animal Husbandry for pastures, Mining for hills, Writing for the first
Campus. With three forests it also goes for Construction and its Lumber
Mills early. It chooses its pantheon by its land as soon as it has the
Faith. At the start of an era it picks the dedication that suits its plan.
Rivals swap spare luxuries with each other, or buy them for Gold a turn. The
price is fair to both: halfway between the least the one would sell for and the
most the other would pay, each by its own need. A rival whose cities want for
Amenities pays more than one that has plenty, and one with no use for a luxury
buys none. A swap that brings one of them more is evened out with Gold. A rival
that Civ VI plays itself is offered two Gold a turn first, and more when it
refuses. Civ VI's own AI has the last word on every such deal. A person is never
sent such an offer.

### War and peace

With enough soldiers and no strong neighbor it puts its Production into
cities instead of a larger army. On the defensive it raises soldiers without
giving up everything else.

A rival makes no new friendship or alliance with a player who runs away with
the game: one who knows at least 40 technologies and civics, and clearly more
than anybody else. If that player also leads the race to a Culture Victory and
has run a quarter of it, the rival goes to war, which ends their trade and Open
Borders. Where one of your rivals plays for a Religious Victory, they leave the
answer to that rival for as long as it can still win: until you are the only
one it has not converted.

Every order is one a player could give in the same position, at the same
price: a rival pays for what it buys, moves no further than its units can,
and does not see through the fog.

---

> **Maintainer & contributor reference below.** Everything from here down covers
> building, verifying, benchmarking, and publishing the Workshop item. If you
> just want to play the mod, you already have everything you need above.

## Building and checking the item

These commands are for maintainers. Players need only the subscription.
Follow the [planner prerequisites and parity checks](CIV6_PLANNER.md) first.
The build and VDF steps generate and test the planner on a cache miss.
The live item uses an explicit ID and `--public-beta`. This combination
preserves the subscription and public visibility. The command only stages
files. Check the proposed change note and description before submitting.

```sh
python3 tools/civ6_control/workshop.py vdf ~/AI-fix-stage --item 3859997201 --public-beta --note "Version 21. Opponents use less memory in large games. Loading a save releases old planners and skips defeated opponents. Autosaves keep computer players in their own seats. Opponents defend exposed cities, repair Spaceports and try to delay other space programs. Your Elo accounts for the opponents in your game. Saves carry over."
python3 tools/civ6_control/workshop.py verify ~/AI-fix-stage/content --play
python3 -m unittest discover -s tools -p 'test_civ6_workshop*.py'
lua5.1 tools/civ6_control/mod/workshop_rivals_test.lua
lua5.1 tools/civ6_control/mod/workshop_bonuses_test.lua
lua5.1 tools/civ6_control/mod/solo_seat_test.lua --handoff ~/AI-fix-stage/content
```

`vdf` puts the mod under `content/` and keeps the SteamCMD item file beside
it. Public updates omit the optional cover unless `--preview PATH` is given.
The public option rejects new IDs and the desktop companion. Private staging
without an item ID would prepare a **new** listing. Use the existing public
item for releases. `build OUT` produces the content folder alone. Both default
to AI fix. Use `verify OUT --cache PATH_TO_CACHE` with the game's debug
databases to exercise the SQL on in-memory copies. The check derives each
full bonus and each increase from the game's difficulty scale. It checks
189 fixed amounts in either expansion and 243 under Standard Rules. The
report's `bonus_database` field says whether the game had already loaded
the effects or the check ran the SQL in memory. The check substitutes
unique test IDs for Civ VI's hash function. Verify in-game execution separately.

For a game run by the test controller, pass `--logs PATH_TO_LOGS` and
`--cache PATH_TO_CACHE` from the same game. Add `--expect-ai split` for a
split lineup. When the controller set the defaults for that game, the report
shows the loaded lineup and level in `bench_setup`. They must match the
configuration database. A cache alone still checks the shipping defaults.

`verify OUT --play` needs the game installed and `pip install lupa`. It plays
more than 900 simulated games outside Civ VI. It covers
every civilization in the three rulesets, with and without the civilization
packs, and each of the eight game modes alone and together. For each distinct
rules database it also plays the nine exact settings in eight start eras
in Single Player, Hot Seat and a simulated LAN game. It reloads after the first
city to check that extra units and bonuses arrive just once. Half of the games
are saved and loaded again on the way. A script error, a name a ruleset lacks,
an order its rules refuse or a rival that forgets its opening stops the release.
The check requires CIVVIS strategies on the selected slots and rejects orders
or strategy changes for Firaxis slots. It includes network hosts who opt in,
older network games with no choice and the Firaxis default. The network checks
reject all direct orders. They simulate peers locally and cannot establish
whether two machines stay in sync. In every other game a city needs as long as
its work costs. There, two rules that disagree show as a city sent back to what it was
just taken off. In every third game the rival's own AI takes a city back the turn after
an order, as Civ VI's does, and a district that was placed keeps its tile. The pace is
invented, so it says nothing about strength.

Steam updates the mod in the middle of a campaign. Add `--after BUILD` with the
published build's `content` folder to start saves on that build and continue
them with OUT. Lineups missing from the older picker start and reload on OUT.
`older_saves` counts games started on the older build. `restored_strategies`
counts rivals that read their saved strategy when choosing again and kept their
opening. `older_build` names the build the saves came from. On the publishing
Mac, BUILD can be the item folder Steam keeps up to date. Elsewhere, step 3 below
names the revision to check out in a worktree of its own. Run
`workshop.py build BUILD` there.

Keep this report as `~/AI-fix-stage/games.json`. An upload needs it:

```sh
python3 tools/civ6_control/workshop.py verify ~/AI-fix-stage/content --play --after BUILD > ~/AI-fix-stage/games.json
```

`verify OUT --same BUILD` is for an edit that should change nothing, such as a cleanup or a
merge. It plays every one of those games with both builds and stops at the first order they
do not share: which technology, civic, government, cards, war, city focus or production, and
on which tile. It reads the scripts only. `not_compared` names the other files that differ.

### Compare the three builds before publishing

Use Node.js, Python, Git and Lua 5.1 in the release checkout. Supply the website's
[`civvis.wasm`](https://www.civvis.ai/civvis.wasm) and the staged `content`
directory. Use trusted local copies. The first command checks the built-in
planner without a desktop program. The second includes `civvis_orders` from
the companion download. Neither command launches Civ VI or logs into Steam.

```sh
node tools/workshop_parity.mjs --release civvis.wasm ~/AI-fix-stage/content
node tools/workshop_parity.mjs --release civvis.wasm CIVVIS.app/Contents/Frameworks/civvis_orders ~/AI-fix-stage/content
```

The check compares the picker with the website's named players, reads
the enabled settings from every packaged planner and deals the same
seeds through the website and the Workshop script. For version 15 onward
it also rejects a named planner that blocks all nuclear projects, even
if the browser has the same restriction. The browser module's
own commit identifies the original source files in the local clone.
Compare their contents with the shared source ID in the Lua loader. A
change to tactics, production, common rules or data can leave every
enabled setting unchanged. A change only to the real-game adapter or the
website's presentation can leave the shared ID unchanged.

When you provide a companion with `--release`, the check also runs that
executable and the staged Lua pages on every qualification recording,
including the two battles. Each strategy starts fresh on each recording.
The check compares every ordered action and replan, including unit IDs,
city IDs and destinations. The report’s `app_replay` section gives counts
by strategy and recording. This can take several minutes. It covers
these recorded decisions only. The browser-only command omits this step.

Matching orders alone could let a broken planner pass if every build
stopped attacking. The [planner build](CIV6_PLANNER.md#what-the-build-checks)
also checks the `battle_actions` in both `replay` and `live_replay`.
Every strategy must fire from a city and a ranged unit at visible enemies
on the turn 101 recording and its Rise and Fall and Standard Rules variants.
SiegeTheDay and the experimental Domination profile must also declare war
on the rival who becomes an enemy between observations, using an available
form of declaration. In the second battle every strategy must order both
bombardment and a melee attack on the last enemy city. These checks apply
to those recordings only. They cannot confirm that an attack landed.

Use `--release` before publishing. It requires both source identities
and stops on a missing revision, a different fingerprint, a missing
strategy or a different deal. Keep the JSON with the release checksums.
For local experiments with an unstamped browser, omit `--release`.
A null `shared_source_match` means that the sources are unverified.
A match identifies the common source before browser optimizations.
It cannot establish identical outcomes in two different games. Also
check the actual [Single Player handoffs](CIV6_PLANNER.md#isolated-game-check-on-macos).
After a release, [compare the installed item with the live site](#check-the-installed-item-after-a-website-update).

### Compare a longer game

Use a trusted local stage and an uninterrupted recording of one seat to
test decisions that depend on earlier turns. This runs the native program
and the actual staged Lua pages. It works without Steam or a running game.

```sh
python3 tools/workshop_campaign.py ~/AI-fix-stage/content target/release/civvis_orders RUN/events.jsonl
```

By default this tests the entire picker and each distinct experimental
profile offered by the package. For a quicker check, add
`--plan workshop:siege --plan domination` to compare SiegeTheDay and
its experimental settings with their respective native decisions. Add
`--wasm OUT.wasm` if you kept the decision module used to generate the
Lua. The check verifies its ID and compares every reply byte as well.

The input may be gzip compressed (`events.jsonl.gz`). Some older runs
logged the seat setup after the first board. For those use `--late-seat`.
The replay moves only that setup row in a temporary copy, requires the
same run ID and reports `seat_moved`. Keep the JSON alongside the
release evidence. It includes the recording digest, the tested files'
digests and each strategy's settings and order digests. Later boards
still reflect the recorded game, so this cannot measure a win rate.

### Check the installed item after a website update

Keep a trusted copy of the approved release. After a later deployment,
compare that copy with both Steam's installed files and the public browser
module. This reads the download in place. It never opens Steam or Civ VI,
changes the subscription or executes scripts from the installed folder.

```sh
python3 tools/workshop_status.py STAGE/content --public-steam
python3 tools/workshop_status.py STAGE --installed ITEM_FOLDER --site-wasm civvis.wasm
python3 tools/workshop_status.py STAGE/upload-BUILD.json
```

The default folder is Steam's macOS copy of item 3859997201. Pass
`--installed` for another library. The default site is the current
public `civvis.wasm`. With `--site-wasm` the result covers only the supplied
artifact. Use trusted inputs. The command runs the approved planner on a
temporary copy with Lua 5.1 and reads the browser module with Node.js.
The site's stamped commit must be available in the local Git clone.

Use `--public-steam` after publishing. It compares Steam's public manifest
ID and item size with the installed entry in `appworkshop_289070.acf`
and checks the size on disk. It reads the entry for this library's
installed files even if Steam already lists a newer download. A stale
or unconfirmed installation fails this check. Omit the option to compare
the local files without contacting Steam.

With Civ VI closed, the following command asks the signed-in Steam client
to download the item without changing subscriptions. It exits with an error
if any requested item fails. Check delivery again with `--public-steam`
afterwards, especially on older Steam libraries that can only poll local state.

```sh
python3 tools/civ6_control/steam_workshop.py download 3859997201
```

`installed.exact` compares every filename and SHA-256. A completed upload
receipt suffices for this check, including version 12. To compare the
planner, supply the release directory or its `content` folder.
`approved_vs_site` separates the picker, enabled settings, tested deals
and shared source fingerprint. A null field means unverified. Version 12
and earlier have no built-in planner to compare. Exit zero requires an
exact installation and all four comparisons to pass. Even then
`gameplay` is `not_checked`. Use `workshop.py check-subscription` with
fresh logs to verify what the game loaded, and the isolated game check
above to verify real orders and handoffs.

When the draw comparison finishes, `approved_vs_site.deals` counts every
tested seed and player count. Each entry in `deal_differences` gives the
seed, number of seats and both lineups in seat order. If `same_opponents`
is true, the same strategies took different seats. Otherwise at least one
strategy changed. An empty list means every tested draw matched. If a
request fails before the comparison finishes, the list is absent and
`deals_match` stays null. The release check still stops on the first
mismatch.

### Check the desktop downloads against the same planner

Use the checkout that built the release, with the trusted inputs from the
`archive-parity` job of [the bundle workflow](../.github/workflows/hotseat-bundle.yml).
In `RELEASE/archives` keep each platform ZIP beside its matching JSON receipt.
In `RELEASE/workshop-reports` keep `reference.json`, `parity.json` and
`planner.json` from that release. Keep these inputs separate from public
downloads.

```sh
python3 tools/workshop_status.py STAGE/content --public-steam \
  --companion RELEASE --public-companion
```

`companion.verified` requires the recorded planner pages, picker and rivals
script to match the approved Workshop files. It repeats the archive gate's
checks of the reference replay, each platform's receipts and the actual
files in each ZIP. Omit `--public-companion` to check just the local bundles
alongside Steam and the website.

With `--public-companion`, the GitHub CLI reads the public Hot Seat release
metadata. `companion.matched` also requires GitHub's SHA-256 digests for
the exact set of archives and their checksum file. A replaced, missing or
extra download fails the combined check. Unavailable metadata leaves the
result unverified. This reads no executable from the public release. A
different ZIP alone does not establish which decisions have changed.

### Replay a desktop session in the built-in planner

Use the matching checkout, trusted Workshop content and the exact
`civvis_orders` executable used by the Single Player app. Start one game
with the app, play through a rival turn and close the game and app.
Keep a private copy of that session directory before starting the app
again. The app can remove old databases on startup. A session with
multiple loads cannot establish which orders belonged to the earlier game.

```sh
python3 tools/workshop_relay.py STAGE/content path/to/civvis_orders SESSION
```

The check needs Lua 5.1, the session’s `events.jsonl` and `orders.sqlite`,
and the seat directories containing observations and decisions. It reads
the executable to check its digest. Only the packaged Lua planner runs.
It checks each rival’s recorded inputs, strategy, decision and replan,
then applies the government safeguard and compares the ordered rows and
final ready frame for each turn in the app database. Control messages
are excluded. A mismatch identifies the affected seat and frame where
available. A successful replay measures agreement on those inputs. Civ VI
can still refuse an order or resolve combat differently. Keep the journals
private because they include the rivals’ observations.

### Check what the player sees and hears

Version 13 brought the temporary local player switch to everyone using the
built-in planner. The old checks could pass while a rival's yields or alerts
were visible. They verified orders, saves and the observer, while the game
also draws and plays sounds for the **local player**. A transparent HUD
does not hide map lenses or silence notifications.

Run this on the Mac used for the [isolated game check](CIV6_PLANNER.md#isolated-game-check-on-macos).
Keep the report beside the staged content. A new build needs a new report.

```sh
python3 tools/workshop_trial.py ~/AI-fix-stage/content --map-size MAPSIZE_HUGE --turns 5 --clock 1 --live-rules --reload --check-handoffs > ~/AI-fix-stage/handoffs.json
```

The simulated human samples the HUD, both yield layers, three saved sound
levels and the UI clock at each local player change and during event
processing. Count exactly one ending per rival per round. Check both
`without_switch` and `restored`. A rival can finish without a local player
change. If a switch is necessary, it must return in the same frame with
the full HUD and original yield setting.
Two games use unmodified files, with yields on at first and off after
reload. The lab enables the mixer with master output muted in the disposable
profile. With audio disabled the game reports 100 for all three levels.

Civ VI reads back saved levels even during temporary volume changes. A
third game repeats the requested era and rounds in a separate disposable
copy with the map rendered, Quick Movement off and Quick Combat off.
The trace checks those settings inside the game. It also records every
controller call to change the mixer. Any write fails the check.
The simulated human leaves production closed. A `ProductionPanel_Close`
event during a rival turn also fails the check. The stock panel can play
its closing sound and restart its dismissal animation even while hidden.
On every controller update during a rival's turn, the human must still
be local and observing, with a fully visible HUD and their yield setting
intact. All three reports must cover
the same rivals and identify the same input package. For comparisons on
the same machine and save, `mixer.handoffs.frame_ms` gives the 95th and
99th percentiles, the longest frame and the count above 100 ms.

To check **Hide HUD between turns**, repeat the same trial with
`--hide-hud` and keep its output in a separate file. The trial selects
the option in the new game and reads it back from the save on reload.
The four main interface groups must stay offscreen and both yield layers
must stay off between rivals. The interface and the player's yield setting
must return on the player's active turn. Each report gives the number of
complete waits in `handoffs.hidden_waits`. With the command above, expect
five in the fresh game, two on reload and five in the animated replay.

To check **Opponent animations**, play the same save at all three settings,
with Quick Movement and Quick Combat off in Options. Compare `orders`, `last`
and `closing` in the `CIVVIS_SOLO time` lines, and the whole wait, over ten
late rounds. At **Fast** one line `CIVVIS_SOLO animations` says whether Civ VI
took the speed (`works=true`, `shown` about three times `seconds`). Then let a
rival declare war and attack: the attack must be shown at its usual speed.
After the last rival, and after leaving the game in the middle of a rival's
turn, both options and the speed of the map must be as they were. Listen for
music or speech that changes its pace at **Fast**.

To stress movement and diplomacy, repeat with `--start-era ERA_INFORMATION`
and `--turns 12`. Keep that report separately as `late-handoffs.json`.
The last rival can finish a move just as the local player changes. Civ VI can report
the move complete while the unit is still walking. The controller
waits for movement playback and visible combat to finish, with a
five-second limit if an event goes missing. If the new ID arrives
before the event, the controller protects the map immediately. A longer
delay also triggers the temporary sound guard. Either interruption fails
the release check. If End Turn fails after the interface has seen both
player changes and the person has the map again, the controller can
retry once without fading or muting. A missing return or another refusal
keeps the protective cover. The release trial still flags extra switches.

Watch the End Turn button too. While a rival plays, a marked seat counts as a
person, and Civ VI's own panel would say **WAITING FOR** and that rival's name,
even for a rival the player has not met. The mod puts back **PLEASE WAIT** and
the usual tooltip. Hover over both the label and the button after a long
name is truncated and after the panel redraws. Neither tooltip should name
a rival. In Hot Seat and network games the panel keeps its names.

Judge stutter late in a game, not only in its opening. Reading a board cost
7 ms at turn 8 of a Large game and 135 ms at turn 88, up to three times a
rival's turn, in one update. Two reads made up nearly all of it: every
possible trade route (up to 1,356 pairs of cities, each a search for a path)
and what each city can build and buy. The mod spreads those reads and
the terrain scan across draws, including scans after orders that change
few or no tiles. Check a stationary map and repeat while dragging it.
The target per draw is 16 ms, or 8 ms during a pan or zoom above 30 fps.
After 0.8 seconds a slow read gets 32 ms per draw to catch up. These are
targets checked between batches. A single host call can take longer.
With a Trader ready to leave, a rival asks about routes only from the cities
where its Traders stand, and from all of them if those offer none.
Continue the same save with the original Firaxis AI for comparison: that
stopped for 45 ms or more two or three times a round.

Time whole rounds as well, on that same save with both AIs. At turn 88 of a
Large game with nine rivals a round took 6.4 to 8.8 seconds with Firaxis' AI
and 27 to 33 with version 17. Three rules keep work out of a rival's turn:

- **The map is read once a round for all rivals.** A plot in the fog reads the
  same for every rival, so the first to come by it reads it for the others
  (`CivvisSolo.sharedGround`). What a rival sees or owns it still reads
  itself. A change in the fog can reach the later rivals a round late.
- **Trade offers are searched again only when a Trader stands idle**, or after
  two turns (`CivvisSolo.offers`).
- **A rival plans again within its turn after an attack or for new units and
  cities.** Up to turn 74 newly uncovered ground also counts, but never ground
  that only came back into sight (`CivvisSolo.newcomers`, `GROUND_LOOKS_TO`).
  In 800 simulated tables half the seats kept to this from turn 75 on. They
  won and scored as much as the other half, within chance.

A deal can also advance the turn before the interface
hears about the switch. Check that your tech and civics trees keep their
scroll positions and that city banners and alerts still update.

Compare frame times on the same save over several rounds. After the first
round the built-in planner spreads memory cleanup over idle updates while
it thinks. If that work falls behind, the game still checks for 64 MiB of
growth at the end of each rival's turn and can pause for a full collection.

Also listen during normal play with the current subscription's save.
On a Huge map with 11 opponents, check effects, music and speech across
several rounds. Have a rival meet a city-state and find a tribal village
outside your sight. Listen for either discovery sound and watch resource
icons near the fog boundary for flicker. No yields should appear on
unexplored ground. Repeat with **Hide HUD between turns** enabled in a new
game. Check that the interface hides once across all rivals and returns
once, with the original yield setting. Inspect a city while a rival plays.
Close it and pan the map, then open Options.
Check that the city stays closed and your notifications, camera, volumes
and map controls stay as you left them.

### Review the Workshop page for each release

Before staging, read the [live page](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
and recent player questions. Walk through the three setup steps in the build
being tested. Use the labels players actually see, including the status on the
Reports button. Improve one confusing instruction or remove an obsolete detail
where that helps. Keep the full strategy list and technical explanations here.

Edit [Workshop.txt](../tools/civ6_control/rivals/Workshop.txt). Replace the
previous **What changed in version N** paragraph with the most useful changes
for players, including any action needed for existing saves. Leave the history
in Steam’s Change Notes. Keep a blank line before and after the release block.

When the descriptions differ, the read-only `check` below reports
`live.page_review`. Compare the word counts and check `guide_changed` and
`summary_changed` separately. A new version number alone changes neither.
These are review prompts. Keep wording that already works. If you edit the
page, stage it again before upload. After publishing, open the public listing
and verify the first steps, links, formatting and version against Change Notes.

### Publish the existing item

1. On a Mac whose Steam is signed in to the publishing account, with Civ VI closed:

   ```sh
   python3 tools/civ6_control/workshop_upload.py check ~/AI-fix-stage                  # asks Steam, changes nothing
   python3 tools/civ6_control/workshop_upload.py upload ~/AI-fix-stage --build BUILD   # the build that was tested
   python3 tools/civ6_control/workshop_upload.py fetch ~/AI-fix-stage --build BUILD    # compares Steam's copy, file by file
   ```

   It uses the running Steam client, so it needs no password and no `steamcmd`. It
   refuses other files than BUILD, a version that is not newer, and an item that is
   not public or belongs to another account. The change note must begin with
   "Version N. " and the page must say what changed in that version.
   It requires both handoff runs and the mixer trace and reruns the Lua 5.1
   handoff test on the staged files for both built-in and app play. Missing
   imports, a failed test or changed files stop the upload before submission.
   So does a `games.json` that is missing, is about other files, or went on
   with saves of any build but the one Steam has on this Mac.
   `~/AI-fix-stage/upload-BUILD.json` records the upload. If it ends without an answer,
   run `check` before anything else: a second upload is a second update for every player.

   An upload leaves the page's picture and preview gallery alone. `check` says
   whether there is a cover picture (`"picture"`) and how many additional carousel
   previews exist (`"gallery_count"`). Run `workshop_upload.py cover` to send
   `rivals/preview.jpg` when there is no cover, and `workshop_upload.py gallery`
   to attach the four visual explainer cards in `docs/workshop_gallery/`
   (regenerated via `python3 tools/civ6_control/workshop_gallery.py`) when the
   item has no gallery previews yet. Neither makes a new mod version, so no
   player downloads anything.
   Use the checked uploader for public updates. Submitting the VDF directly
   with SteamCMD bypasses the release checks.
2. Subscribe with no local copy or desktop controller.
   Enable AI logging for this maintainer check. Start Civ VI, create one
   new match with the default civvis.ai lineup, play through a computer turn and open the report.
3. Before reloading or starting a second match, run
   `python3 tools/civ6_control/workshop.py check-subscription --item 3859997201`
   from the revision that built the item.

   Steam published [versions 19 and 20 on January 1, 2027 UTC](https://steamcommunity.com/sharedfiles/filedetails/changelog/3859997201).
   The version 20 download matched all 106 files of build `aa9bae1b324e`,
   totaling 51,587,094 bytes under Steam manifest `3472636519247298355`.
   Use commit `d54a6d6c07` and the planner from qualification run
   `53154353754` for this build. The release includes the Spy repair from
   version 19. The planner was checked again with `workshop_retest.py`
   against the run's source commit `6bcf65b842`.

   To check just the files after the build artifacts expire, run this from
   the subscription directory (`steamapps/workshop/content/289070/3859997201`).
   It compares the same digest of filenames and file hashes as the game trials.
   It cannot tell you which mod Civ VI loaded.

   ```sh
   python3 -B - <<'PYTHON'
   import hashlib, json, pathlib

   files = {}
   for path in pathlib.Path.cwd().iterdir():
       if path.is_symlink() or not path.is_file():
           raise SystemExit(f"Unexpected entry: {path.name}")
       files[path.name] = hashlib.sha256(path.read_bytes()).hexdigest()
   encoded = json.dumps(files, sort_keys=True, separators=(",", ":")).encode()
   if hashlib.sha256(encoded).hexdigest() != "3b80f74ec29829d3f484e61205f5363ca04e764f90d1aeccc292846041018b25":
       raise SystemExit("Files differ from the published version 20")
   print("Verified all 106 files of version 20 (aa9bae1b324e)")
   PYTHON
   ```

   For **version 19** (build `76d78bdcae58`, commit `8dae5e8d46`),
   use digest `d169cf725664b4ea680c56bb1beaba88d339df41bbca082e225854b07b769d5b`.
   All 101 files matched the download under manifest `4939821209510491347`,
   totaling 47,849,324 bytes. The planner came from run `52791450993`.

   For **version 18** (build `5948bb953ecd`, commit `4b7250796d`),
   use digest `694591cb522ffa42b7cca77167906f2e1028f359060459a73724644bebc0551d`.
   Steam published the 99 files on December 30, 2026 UTC under manifest
   `7084886060886372896`, totaling 46,701,623 bytes.

   For **version 17** (build `7c3053fe5903`), use digest
   `9e27d093cbac05fa95eea895c0ea63ad0116fd7313e17097a342d47a3dd91207`.

   For **version 16** (build `26d88ff9b2c8`), use digest
   `215205f3538abcd8ee570cabc1c58baa6409d4e671dbb88cbbdae6e51e872f54`.

   For **version 15** (build `b3e587603b17`), use digest
   `030d84297a21563f737aedcff67f86db3755d3dce35292915a3a996b6737f50f`.

   For **version 14** (build `6c4a905a8b7b`), use digest
   `03db4f25968ceac29a756fc9b37d087cec23c0e6984edc37c09c71e95820951c`.

   For **version 13** (build `6cbb43d68859`), use digest
   `2cb08d8ee966de3e04021eb6470ceedccf87894ea4666e2fa6e08034a63dbeba`.

   For **version 12** (build
   `8a4d82c14c18`, [published December 26, 2026](https://steamcommunity.com/sharedfiles/filedetails/changelog/3859997201)),
   use [`5800c35398`](https://civvis.ai/github/commit/5800c3539863f845c37e4d6a4c592b170f515f79).
   All 38 files in the version 12 subscription matched that revision. The stamp in
   `CivvisRivals.lua` is `43a439302568`. A later research change on the
   development branch kept the same version number and changed that script.

   For a version 12 log check from a newer checkout, paste the following into a
   POSIX shell at the repository root. It needs Git, Python 3.12 and the
   release commit in the local history. It reads the checker and its data
   into a temporary folder and leaves your branch and build alone.

   ```sh
   python3 -B - <<'PY'
   import io, subprocess, sys, tarfile, tempfile

   release = "5800c3539863f845c37e4d6a4c592b170f515f79"
   files = ["tools/civ6_control", "tools/civ6_env.py", "data/strategy_elo.json"]
   archive = subprocess.check_output(["git", "archive", release, *files])
   with tempfile.TemporaryDirectory() as folder:
       with tarfile.open(fileobj=io.BytesIO(archive)) as source:
           source.extractall(folder, filter="data")
       result = subprocess.run([sys.executable, "-B", "tools/civ6_control/workshop.py",
                                "check-subscription", "--item", "3859997201"], cwd=folder)
       sys.exit(result.returncode)
   PY
   ```

   For version 9 (build `621c5f6eea13`, published December 25, 2026), use
   [`3408acf210`](https://civvis.ai/github/commit/3408acf210c7c8fc2bed8f5cfdcc67279e84e793)
   from the branch of [the version 9 release](https://civvis.ai/github/pull/9447).
   Its merge holds later changes under the same number. For version 8 (build
   `a9829bfa8524`), use
   [`2d7b4f6e7a`](https://civvis.ai/github/commit/2d7b4f6e7a5f7f3b0de6631a5ec9113d25b16bad),
   the merge of [the Hot Seat fix](https://civvis.ai/github/pull/9244).
   Build `1a364a4ff708` of the version 8 pull request was never published.
   For version 7 (build
   `4c0ddfffedc8`), use the merged revision of
   [the version 7 release](https://civvis.ai/github/pull/9005).
   For version 6 (build
   `bec9c8c8c981`), use a clean checkout of
   [`1ac99b3108`](https://civvis.ai/github/commit/1ac99b3108b812ec62ae6480129219b54457289c).
   The merge into the development branch already included a later Builder
   change. Checking from that merge reports a file mismatch even if Steam
   installed version 6 correctly. For version 5 (build `928ac38fd9dc`),
   use [`edf7013974`](https://civvis.ai/github/commit/edf7013974535f7767c79426fd95c9b441949a9b).

   The command finds the manifest
   or, on a cached launch, the active gameplay script in `Modding.log`.
   It compares the downloaded files, checks the applied components and
   matches `Following` records in `AI_Victories.csv`
   to the major AI seats in `GameCore.log`. It rejects human and minor
   seats and logs that predate any downloaded file. Steam updates the
   same folder in place. After an update, restart Civ VI and play a new
   match before checking again. Preserve timestamps if copying logs.
   Omit `--item ID` for automatic ID detection. Use `--logs DIR`
   for a custom log location. The separate `verify OUT --logs DIR` check
   can also inspect a local build but cannot establish Steam delivery.
   Start the match by hand: a `civ6_play.py` or bench game loads the measuring
   mod too, and the check refuses it.
4. Confirm the setup options, chart and absence of unknown rivals. Save and
   reload, then check that playbooks still work. Test a fresh launch with
   religion and diplomacy off. Check `Database.log` and `Lua.log` when available.
5. At the same difficulty, try **Firaxis (original AI)** in a fresh game.
   No CIVVIS report or active CIVVIS priorities should appear. Run the
   subscription check with `--expect-ai firaxis`. For **CIVVIS + Firaxis**, use
   at least two computers and `--expect-ai split`. Both checks require a
   logged original strategy on every Firaxis seat and reject any CIVVIS
   activity there. The default check still requires CIVVIS on every computer.
   Compare Prince and Deity. Reload a combined game and check that the same
   opponents keep their roles.
6. Test a local Hot Seat handoff. The report must close. Compare fresh games
   against the same seeds and difficulty without AI fix before claiming
   changes in win rate.

### Put the previous version back

Steam sends an update to every subscriber within minutes. If Civ VI closes, hangs
or refuses a save with the new version, put the previous one back first and look for
the cause afterwards. `workshop_upload.py` cannot do this: it sends only the build of
the checkout it runs from, with a higher number. Steam can, in a browser:

1. Sign in with the publishing account and open the item's
   [Change Notes](https://steamcommunity.com/sharedfiles/filedetails/changelog/3859997201).
2. Find the note of the version that worked. It begins with "Version N. ". Press
   **Revert to this version** and confirm. Workshop authors
   [describe the button](https://teamnexile.github.io/jk-workshop-docs/updating/).
   Nobody has pressed it for this item yet.
3. Steam brings back the files and leaves the page text alone. Choose
   **Edit title & description** and paste the text of that version, or the page
   promises what the files no longer do. For version 12:

   ```sh
   git show 5800c3539863f845c37e4d6a4c592b170f515f79:tools/civ6_control/rivals/Workshop.txt
   ```
4. Close Civ VI on a subscribed computer and let Steam finish. The number under
   **Additional Content → Mods** must be the old one. Load a save that was made
   with the withdrawn version and play one computer turn.
5. Say on the item's page what happened and that players only need to restart Civ VI.
   Give the repaired release a new number, one above the withdrawn one.

Before a release, check that its saves would survive this. In a checkout of the
version on Steam, with the new build in `~/AI-fix-stage` and the old one in `OLD`:

```sh
python3 tools/civ6_control/workshop.py build OLD
python3 tools/civ6_control/workshop.py verify OLD --play --after ~/AI-fix-stage/content
```

It starts games on the new build and continues them with the old one. For version 13
back to version 12 it passed on December 26, 2026, with `a8ec998103` as the new
build: 573 saves went on, and 1,044 rivals read their saved strategy again and kept it.
The new build had a stand-in for the planner's own page, which the old version never
reads. The check runs outside Civ VI, so step 4 is still needed.

### How the player estimate is calculated

The [report](../tools/civ6_control/rivals/PlayerElo.lua) follows the outcome of
the game, as [Game Elo](ELO.md#game-elo) on civvis.ai does, and needs no
connection. `tools/game_elo/civ6.py` fits it to 1,512 recorded games of CIVVIS
against the Firaxis AI from December 2026 and writes the numbers into the
script. It starts no game.

* **Where it starts.** The rating of the AI level that builds an empire like
  yours by this turn, from score, military strength, cities, technologies,
  Production, net Gold, Science, Culture and diplomatic points. Time is scaled
  by the game speed cost multiplier. The standard error is about 180 points
  around Online turn 30, 290 at turn 100 and 350 at turn 170. So the level of your
  opponents counts too, for a fifth at turn 30 and half at turn 170.
* **Your chances.** The same figures of every player you have met, without
  Production, which the game shows nobody, and with two more: how many of the
  tourists for a Culture Victory have come, and the steps of the Science
  Victory. They give the chance of a win and of finishing ahead of each rival.
  CIVVIS stands in for people here. It wins more often than an AI with the same
  board, and the difference grows with the number of rivals. A rival you have
  not met counts as the mean of those you have.
* **Who plays the rivals.** One CIVVIS plays has the same advantage over Civ VI's
  own AI as you. So with only CIVVIS rivals nobody has it, and the boards alone
  decide. In 1,060 finished test games of December 2026 with five such rivals, the
  sixth player was Civ VI's own AI and won twice. Giving the advantage to that
  seat, as if it were a person against ordinary AIs, promised it 45% in the
  opening. That was worse than six even chances (log loss 2.26, even is 1.79).
  With the advantage where CIVVIS plays it is 1.47 in turns 20 to 45, 1.26 to turn
  95, 1.01 to turn 125 and 0.87 after that, each of 120 to 172 starts counting the
  same. The games say nothing about people: that you play as well as CIVVIS is
  still an assumption.
* **An expedition under way.** The rankings show how far it is and how fast it
  goes, and nothing short of another victory stops it. So the first one due takes
  99% of the chances when it arrives this turn, 90% with one turn to go, 60% with
  five and 36% with ten (in Online turns), and the board decides the rest. Two
  that arrive within a turn or two of each other share them. In 118 recorded games
  that ended late, 89 had one under way: the first due won 99% of the time with a
  turn to go, 95% with two to five and 89% with six to twelve. On those boards the
  log loss fell from 0.620 to 0.565 on games left out, and it fell at every
  difficulty. `civ6.py fit` measures it again.
* **The reading.** Your starting rating, plus 220 points for the change in your
  chance of a win since before the game, plus 160 for the change in the share of
  rivals you are ahead of. What your ratings promised beforehand is subtracted,
  so beating Deity is worth more than beating Prince. A win is worth at least
  the rating of the strongest opponent beaten. It is shown to the nearest ten
  and never below 400.
* **The result.** When the game ends, the chances become a win or a loss, and
  the losers are placed by how close to winning each was. The first result
  stays. Each opponent has the rating of their applied bonus level or ordinary
  difficulty, with Prince and Deity as the limits of the measured scale. The
  Firaxis level stands in for the difficulty of an AI fix or app opponent too.

The levels' ratings and the table on the page used ledger `2204c6eb6013987b46f81110217e31954ec43ec3`
and the readers at `146564ed2f`. From `home_rankings.results` take
six-player Continents games from 2026-11-24 UTC onward with at least 15
turns, `tag == game`, a win, rival victory or defeat, Online speed and no
reported rival mods. Pool the victory settings. Applying
`elo_page.fit_verified` to each target's twin against five opponents in
those 824 games gives 1000, 1386, 1662, 1866 and 1944 from Prince through
Deity. These fixed benchmarks differ from the site's rolling categories.

For the pace table take the last 30 Prince and last 30 Deity games in
ledger order. Every ten turns from 20 to 180, use the first `state` on
that turn and take the median of each measure across its recorded rivals
with all three measures available. Round each median to one decimal.
The recorder saw only rivals it had met. For the two earlier checkpoints
use all 64 Prince games and the last 200 Deity games from the same set.
At turn 10 only 6 Prince and 23 Deity rivals were visible. At turn 15
there were 19 and 68 respectively.

Every figure below is for games the fit was not shown, a fifth of them at a
time. "Before" is the pace estimate this replaced. The share of pairs says how
often, of two CIVVIS games at one difficulty, the one it went on to win read
higher (ties count half, and 50% is a coin toss):

| Online turns | Six players, before | now | Duels, before | now |
| --- | ---: | ---: | ---: | ---: |
| 10 to 25 | 56% | 54% | 53% | 53% |
| 25 to 50 | 61% | 62% | 58% | 65% |
| 50 to 75 | 67% | 70% | 59% | 73% |
| 75 to 100 | 69% | 73% | 70% | 82% |
| 100 to 125 | 72% | 76% | 77% | 85% |
| 125 to 150 | 75% | 79% | 77% | 84% |
| 150 and later | 79% | 84% | 80% | 86% |

In six-player games CIVVIS won half. The chance behind its reading averaged 44%
at turns 50 to 75 and 51% to 53% after that, and in duels, of which it won 23%,
21% to 28%. In six-player games the pace estimate averaged 830 to 1,100 all
game, then jumped to 2,229 for beating Deity or 808 for losing to it. Now it
averages 1,500 to 1,600 from turn 75 on, then 2,068 or 1,542.

An AI read the same way in those games averages 965 to 980 at Prince, 1,260 to
1,315 at King, 1,575 to 1,590 at Emperor, 1,760 to 1,810 at Immortal and 1,935 to
1,975 at Deity from turn 25 on.

The weakest spot is the opening: before Online turn 25 the chances foretell
CIVVIS's games worse than its record at the difficulty does. How well any of it
holds for people, or on other maps, speeds and rules, is unknown.

### Measuring strength in the game

`tools/civ6_ai_fix_bench.py` is the test of whether the mod makes the computer
stronger. It plays real games with every seat on the game's own AI, the mod in
some computer seats and the stock AI in the others, so both kinds share one
map. The report compares the two sides inside each game (score, cities,
science, culture and so on at turns 50, 100, 150 and the end, and who won) and
counts only games where the mod planned for exactly the seats it was dealt.
Builds are never pooled. The website draws each finished series against the
stock AI on Unreviewed Gen AI Charts: add its line to `SIDE_BY_SIDE` in
`beta/ai_mods.py`.

```sh
python3 tools/civ6_ai_fix_bench.py run --games 20     # Mixed and Strongest, two games each in turn
python3 tools/civ6_ai_fix_bench.py run --trial        # this checkout's build, not published yet
python3 tools/civ6_ai_fix_bench.py run --trial --rest published   # that build against the published one
python3 tools/civ6_ai_fix_bench.py report
```

It needs a signed-in Steam client and an idle Mac, and it starts nothing while
the operator's halt is on. On a Mac that subscribes to the item the game loads
Steam's copy. `--trial` plays this checkout's build instead, under an ID and
names of its own, beside Steam's copy and without touching the subscription, so
a change is measured before anyone gets it. A trial is never uploaded, and the
next game without `--trial` removes it.

A subscription covers the whole Steam account and the item is on by default,
so it also joins the unattended games on every Mac of that account. From the
first build that reads the seat list, those games keep it out. An older build
plays; the run then prints a warning and `live_status.py` files the game
against `civvis-ai-fix` instead of the stock AI.

**To compare two builds,** use `tools/civ6_lab.py` ([CIV6_LAB.md](CIV6_LAB.md)).
It plays both from the same saved starts, six to eight games at a time, so a gain
of a quarter shows in an evening.

**What to change next** comes from `tools/civ6_ai_fix_screen.py`. Twenty
Deity games of the build published on 2026-12-22 read no gain (10 wins where
equal AIs take 10.0; cities -1% and science -4% at turn 100, both within the
noise), and a test of one new idea takes 20 games. The screen
tests twelve single levers of the game's own AI (`rivals/levers.py`) in the
same games: each computer seat holds a random half of them, and the report fits
all twelve together inside each game. A thirteenth lever is an
order, not a list: it moves a seat's expensive research to what a launch needs.
CIVVIS AI fix sits out. A lever that
stands out there goes into the mod's priorities and then through `--trial`.

```sh
python3 tools/civ6_ai_fix_screen.py run --games 24
python3 tools/civ6_ai_fix_screen.py report
```

**Why Strongest exists.** 260 of the ladder's six-player Deity games since
2026-11-01 that an opponent won were drawn at random and 251 could be read
(2026-12-22). In the 146 with stock opponents and every victory enabled:
science 105 (median turn 185), score 18, culture 17 (173), diplomacy 3, religion
3, conquest none. Mixed gives one opponent in five to science and ranks the
paths by CIVVIS strategies in the simulator. These games show which
victories Firaxis opponents reached. They do not measure the effect of
steering those opponents. Version 12 defaults to the civvis.ai lineup
to match the site's draw. The change makes no claim about win rate.

### Mixed opponents against the original AI

CIVVIS ran 20 private Gathering Storm games on Deity at Online speed with
development build `17dbde890240`. Each game used a Continents map
at Small size with every victory enabled. A test controller put the human
slot on autoplay. One game in each pair had three CIVVIS opponents and two
Firaxis opponents. The next game reversed the assignments. The slots
rotated across pairs. Each side had 50 starts in total. In all 20 games,
every computer opponent started with five land units and the autoplay
slot had one.

CIVVIS opponents won 16 games, all by science. Firaxis opponents won
twice by science, once by diplomacy and once by culture. Of the 16
CIVVIS winners, seven opened with religion, six with culture and three
with science. At turn 125, 46 of the 50 CIVVIS opponents were pursuing
science. There were 20 religious, 20 cultural and 10 science openings. This
comparison did not measure the other two openings or human win rates.

The development games predate the Spaceport repair and policy card
updates. In a separate six-game test with the version 6 subscription,
CIVVIS opponents won all six games by science. That test used different
maps and 15 computer starts per side. These samples cannot show which
build is stronger.

### Version 7 comparison

The sample was set at six games before testing the Steam subscription
(`4c0ddfffedc8`) on 2026-12-24 UTC. Each game used a fresh Small Continents
map, Gathering Storm, Deity, Online speed and all victory types. Slot 0
ran on autoplay and could win. Slots 1 through 5 used **CIVVIS - Mixed
AI Strategies** or the original Firaxis AI. The two sides swapped in
each pair of games. Each side had 15 starts, three in each slot.

| Game | CIVVIS slots | Winning slot | Winner’s opening | Victory | Turn |
| ---: | --- | ---: | --- | --- | ---: |
| 1 | 1, 3, 4 | 1 | Religion | Science | 166 |
| 2 | 2, 5 | 5 | Culture | Diplomatic | 161 |
| 3 | 1, 2, 4 | 1 | Religion | Science | 156 |
| 4 | 3, 5 | 3 | Religion | Science | 143 |
| 5 | 1, 2, 5 | 2 | Science | Science | 149 |
| 6 | 3, 4 | 4 | Culture | Science | 163 |

CIVVIS opponents won all six games. Only one of the five science winners
opened with science. These games tested three of the five openings.
The maps differed from the version 6 tests, and no human played.

### Single Player checks for version 8

Steam updated all seven files in an existing macOS subscription to build
`a9829bfa8524`. It used **Single Player → Create Game** without a test
controller, and the starting units were checked in the game log. These counts
are per computer opponent and exclude Settlers.

| Difficulty | Ruleset | Choose AI | Land units | CIVVIS slots |
| --- | --- | --- | ---: | --- |
| Prince | Gathering Storm | Mixed | 1 | 1 through 5 |
| King | Standard Rules | Mixed | 2 | 1 through 5 |
| Emperor | Rise and Fall | Mixed | 3 | 1 through 5 |
| Immortal | Gathering Storm | Firaxis | 4 | None |
| Deity | Gathering Storm | CIVVIS + Firaxis | 5 | 1, 3, 5 |

On Prince the default mix gave the five opponents five different
openings. On Deity both types of opponent received the same starting
units. A separate Mixed start without religious or diplomatic victory
used only culture, science and domination openings. A version 7 save
continued from turn 4 to turn 8 with the same six civilizations and
new CIVVIS decisions. In a local Hot Seat start with two human slots and four
computer slots, both King opponents had two land units and both Deity
opponents had five. Each pair included one CIVVIS and one Firaxis rival.

### Comparing version 8 with Firaxis

The sample and slot assignments were set before playing on the Steam
subscription. Each game used a fresh Small Continents map, Gathering Storm,
Online speed, a 250-turn limit and all victories. Slot 0 ran on autoplay
and could win. The test controller rotated **CIVVIS - Mixed AI Strategies**
and Firaxis between slots 1 to 5, giving each side 15 starts per difficulty,
three in each slot. The **CIVVIS + Firaxis** menu option always alternates.
Both setups keep the original World Congress voting rules.

The maps and leaders differ across tests. These games measure neither
the effect of changing difficulty nor the chance of beating a person.
The [results chart](https://civvis.ai/charts/unreviewed-gen-ai-charts/#civ-fix)
shows each difficulty separately. Update the results in
`tools/civ6_control/rivals/Workshop.txt` when a newer build finishes its own series.

### Version 8 comparison on Deity

On 2026-12-24 UTC, CIVVIS and Firaxis each won three games. Twelve of the
15 CIVVIS rivals changed strategy. Two of the three CIVVIS winners opened
with religion and won by science. The side with more science per starting
opponent at turn 100 won twice in six games.

| Game | CIVVIS slots | Winning slot | Winner | Winner’s opening | Victory | Turn |
| ---: | --- | ---: | --- | --- | --- | ---: |
| 1 | 1, 3, 5 | 5 | Japan | Religion | Science | 192 |
| 2 | 2, 4 | 1 | France | Firaxis | Culture | 183 |
| 3 | 2, 4, 5 | 1 | Sweden | Firaxis | Science | 181 |
| 4 | 1, 3 | 1 | Māori | Religion | Science | 180 |
| 5 | 1, 2, 5 | 1 | Gran Colombia | Science | Science | 181 |
| 6 | 3, 4 | 2 | Germany | Firaxis | Science | 183 |

### Version 8 comparison on Prince

On 2026-12-24 UTC, CIVVIS and Firaxis each won three games. Twelve of the
15 CIVVIS opponents changed strategy. The Mapuche opened with culture
and Nzinga Mbande’s Kongo opened with religion. Both won by science.
The side with more science per starting opponent at turn 100 won four of
the six games. Canada and Egypt won by score. Civ VI recorded both wins
on turn 251, after 250 turns of play. Canada beat Vietnam by nine points.

| Game | CIVVIS slots | Winning slot | Winner | Winner’s opening | Victory | Turn |
| ---: | --- | ---: | --- | --- | --- | ---: |
| 1 | 1, 3, 5 | 5 | Canada | Culture | Score | 251 |
| 2 | 2, 4 | 5 | Georgia | Firaxis | Diplomacy | 242 |
| 3 | 2, 4, 5 | 1 | Vietnam | Firaxis | Science | 235 |
| 4 | 1, 3 | 5 | Egypt | Firaxis | Score | 251 |
| 5 | 1, 2, 5 | 1 | Mapuche | Culture | Science | 226 |
| 6 | 3, 4 | 3 | Kongo | Religion | Science | 218 |

### Single Player check for version 6

Steam updated all six files in an existing macOS subscription. The test was
a Gathering Storm game on Deity at Online speed with the default
**CIVVIS - Mixed AI Strategies**. A test controller played the human slot.
On turn one, that slot had one land unit and each computer had five.
Civ VI recorded one opening each for religion, culture, science, diplomacy
and domination.

All five opponents reported current priorities at each of the 31 checks,
five turns apart. Each changed priorities during the game. India opened
with diplomacy and prioritized a Spaceport on turn 97. Delhi finished the
Exoplanet Expedition on turn 146 and India won by science on turn 156.
This Mac produced no separate `Lua.log`. CIVVIS still needs a full game with
a human playing the first slot.

### Three private comparisons

Two development builds replayed three turn-four saves. Each game
ended in a science victory. The table shows the turn of the first victory
on each map. The second build included the version 6 strategy changes.
All six games ran before the Steam release.

| Development build | Map A | Map B | Map C |
| --- | ---: | ---: | ---: |
| Earlier (`8bee174a8e8a`) | 165 | 180 | 179 |
| With strategy changes (`724c0e677ea1`) | 163 | 161 | 161 |

On one map the Māori were absent from both endgame counts. The controller
logged errors reading an unused comparison slot. Those reads were
replayed after a fix, and the recorded choices stayed the same.

Games ended 2, 19 and 18 turns earlier on these maps. The two builds
played separate games, so these results cannot show how often CIVVIS
would beat Firaxis or a human player.

### Single Player checks for version 5

The Steam subscription was tested in nine Gathering Storm games on macOS
at Online speed. Each game used the default **CIVVIS - Mixed AI Strategies**
with five computer opponents. In all nine games, Civ VI recorded one opening
each for religion, culture, science, diplomacy and domination.

On turn one, each computer opponent had one land unit in the eight Prince
games and five in the Deity game. The human slot had one in every game.
The game database retained the original starting units and bonus settings
for all eight difficulties.

A separate test controller played the human slot and won all nine games,
four by religion, four by diplomacy and one by science. Two games resumed
from saves after the controller stalled. These runs check setup and opening
variety. They leave full games without the controller and playing strength
against humans untested.

### Version 4 comparison and the religious opening

In 20 automated Gathering Storm games on Deity, the subscribed version 4
and the original AI each won ten games. They used the Continents map,
Small map size and Online speed. Each side had 50 computer slots across
the series. The benchmark
assigned those slots directly and put the human slot on autoplay. The
Create Game screen showed **CIVVIS - Mixed AI Strategies** by default.
The comparison measures computer opponents under those settings.
It does not establish an advantage against human players.

The games also exposed an opening bug. No CIVVIS opponent started on the
religious path, even though the game offered a Great Prophet on turn one.
In two private tests of the version 5 opening fix, Civ VI followed the
founding priority for one eligible rival on each map. Those rivals founded
religions on turns 18 and 34. The unchanged opponents won both games by
science. This checked the starting strategies and left the question of
playing strength open.

### In-game evidence for versions 2 and 3

On macOS with Gathering Storm 1.0.12.54, Steam delivered the six files.
With Mixed rivals on a Small Continents map at Standard speed, the five
computer opponents each followed a different opening. Version 3 loaded
the turn-four save from version 2. The report showed **Waiting** on reload
and **Connected** after the next computer turn.

In a fresh version 3 game with religious and diplomatic victories disabled,
the five computers used only culture, science and military openings. Both
disabled paths appeared as **Disabled** in the report. These short checks
establish installation and activation. They do not measure win rates.

## The full engine in Single Player

The subscription now includes the compiled decision code. The optional
desktop app (**Single Player** in its window, or
`python3 tools/civ6_solo.py --person` from a checkout) runs it natively
for Gathering Storm. Rivals stay Computer opponents with the selected
**CIVVIS bonuses**. Each planner receives its rival's view of the board.
Saves are ordinary Single Player saves.

1. As the game loads, the mod looks for a live app. If one is present,
   it takes precedence. Otherwise, the subscription loads its own Lua
   planner. If a controller stops mid-game, the mod's strategy priorities
   take over. Reload the save with the app closed to start the built-in planner.
2. Just before a rival's turn the mod marks its seat as human. Civ VI
   opens the turn and leaves the orders to the rival. Losing that mark
   while the turn is active can let Civ VI run its own tactics as well.
3. The rival's agent (`CivvisSoloBody.lua`, the same agent as in CIVVIS's own games) sends
   what it sees to its planner. The built-in planner receives this in memory.
   Only the app path needs to exchange events and orders with another process.
4. After marking the next rival, the game core finishes the current rival's
   moves. The turn of a computer's seat ends by itself when a diplomacy
   session it is in closes, so the mod opens one between this rival and
   another, removes the rival's mark and closes the session in the same
   update. The only rival in a duel opens the session with itself. The local
   player never changes, so nothing is redrawn or hidden.
   While the mark is off, Civ VI's own AI has the seat. It spends a spare
   Governor title and places an idle Governor. A rival with either ends its
   turn with the switch described next. So does one with a denouncement for
   another rival (only the local player can send it). Civ VI also moves a
   Governor who was already placed now and then. The Governor stays in the
   new city.
   If the turn is still open after a second, the mod marks the seat again
   and uses the switch, and does so for that rival's next 2 turns, then 4,
   8 and up to 32 if it happens again.
5. The switch makes the rival local and returns both the local player and
   the observer to the person in one operation. Each change makes Civ VI
   send every tile that player knows, which stops the game for about a
   tenth of a second on a Huge map and 1.5 seconds once both sides know
   all of it. An extra observer change
   here would make Civ VI process the map twice, especially costly after
   **Launch Earth Satellite**. Returning control can also change the
   rival's seat back to Computer. If its turn is still active, the mod
   restores the mark after checking for pending deals and conversations.
   It releases that mark when Civ VI confirms the turn has ended and
   checks the seat again when the next turn begins.
   The UI handles the two player changes in order. It sends
   **End Turn** during the first change, when the right rival is local
   and still active. The mod filters rival notifications before the request,
   covers the rival's HUD and yield layers during the switch, and restores
   them on return. Normally this all happens between draws, without a fade
   or a volume change. The game keeps the player's city banners, technology
   tree and position in the civics tree. The mod keeps the camera where
   you left it, even between tiles. It restores the city you were inspecting
   if you still own it and have no newer selection. The city panel refreshes
   without sliding in again. The mod rebuilds the notification list on
   return only if your alerts changed during the switch.
6. If a change spans a draw, the mod keeps the view protected. If the
   callback never comes or the turn stays open, it checks for outstanding
   diplomacy and can retry with the rival held local. In that case the
   game core separately keeps the person as the observer. During a longer
   switch the mod protects the camera, input and map, temporarily lowers
   effects, ambience and speech, then restores the player's settings.
   A waiting strip appears only for switches lasting at least 0.3 seconds.

**The roster with the app.** On the civvis.ai lineup, the Workshop item
tells the app which strategy each original opponent drew. If the list is
incomplete or the app cannot read it, the mod plays all opponents. For
each of those strategies, or one selected by name, Single Player uses
the [civvis.ai planner](../src/strategies.rs) with that name. The same
constructor sets its victory, industrial opening, expansion rule, voting,
fog of war and other deployment settings. If a victory is disabled or a
leader cannot found a religion, a rival assigned that race plays
JackOfAllTrades. Civ VI still supplies the board, enforces its rules
and carries out orders. The controller handles delays in Settler
movement and Governor appointments. Equal plans do not imply equal
win rates.

A strategy from the site also gets eight settings here that only matter in a
real game. For example, a unit waits a turn before it fortifies after a move,
a rival answers the trades other rivals offer it, and Settlers keep away from
your soldiers and Scouts. Games played on civvis.ai never test these, so the
site's players go without them. `RIVAL_GENES` in
[agent.rs](../src/bin/civvis_orders/agent.rs) lists all eight with the reasons.

The worker writes its name and deployment settings to the seat's
`planner.log` when starting in quiet mode. Check for the source
`strategies::planner_named` and the requested ID. The settings that only
apply in Civ VI are listed there as `only_in_civ6`. A binary that cannot
confirm this interface leaves the civvis.ai lineup to the mod. Earlier
choices retain their fallback for older binaries. The standalone scripts
work without the app.

**Mixed, Strongest and CIVVIS + Firaxis.** The app keeps each mode's
assignment rules and honors saved goals when the mod supplies them.
For each CIVVIS opponent it runs the matching site strategy. For example,
a Science opponent gets MoonshotFactory and a Culture opponent gets CultureShock.
An adaptive opponent gets JackOfAllTrades. This also works with version 9,
which sends the game seed and lineup but has no saved-goal handoff.
Firaxis keeps its own seats.

**Strongest in Single Player.** With three, five, seven or nine computer opponents
and all five specialist victories open, the full planner gives one rival Culture and
one Religion. The remaining rivals aim for Science. The seed sets
the Culture seat. The first rival after it in the original computer order who
can recruit a Great Prophet takes Religion. The search wraps back to the start.
If nobody else can found, the original Science and Culture rotation applies.
That rotation also applies to the lighter priority scripts. Saved goals survive
an update and an elimination.

With three rivals, the new lineup won 574 of 600 paired CIVVIS simulations,
up from 335. On 250 maps only the new lineup beat the opponent. On 11 only the
old one did. The increase was 39.8 percentage points (paired bootstrap 95%
interval 35.7 to 44.0). Most of the new wins came from Religion, which accounted
for 400 of 574 victories. The median end turn moved from 155 to 127.

These were fresh Tiny starts with Online speed, all victories enabled, no
difficulty bonuses and the Workshop's named strategies. The same map,
civilizations and opposing AI played both lineups. Each of six opposing
strategies played 50 pairs on Continents and 50 on Pangaea. A separate
600-pair test using Competition switch settings went from 393 to 582 wins.
Both tests improved in each block of 150 maps on each map type. The tests
measure how often a rival beats a simulated opponent. They cannot estimate
the chance of beating a person in Civilization VI.

With five rivals in 360 paired CIVVIS simulations, an equal opponent won 105 times against the
old lineup and 68 times against the new one. In 78 pairs it won only against
the old lineup and in 41 only against the new one. The reduction was 10.3
percentage points (paired bootstrap 95% interval 4.4 to 16.1). Games ended a
median two turns earlier, on turn 172. These were fresh Small Continents starts
with Online speed, randomized civilizations, all victories and no difficulty
bonuses. The opponent played each of the five specialties and the adaptive
strategy on 60 maps. Cases used the same start, civilizations and opponent
strategy in both games. The estimate measures simulator opposition. Difficulty
against people in Civilization VI remains unmeasured.

With seven rivals on Standard maps, the new lineup beat the simulated guest
in 598 of 600 paired games, up from 453. It added 145 wins and lost none of
the previous wins. The increase was 24.2 percentage points (paired bootstrap
95% interval 20.8 to 27.7). Religion accounted for 516 of the 598 wins.
Excluding the 100 games against a religious guest, wins rose from 440 to 498
out of 500. The median end turn moved from 161 to 132.5 across all 600 maps.

These were fresh starts with the named Workshop strategies, Online speed,
all victories and no bonuses. Each of six guest strategies played 50 pairs
on Continents and 50 on Pangaea. A separate 600-pair test with Competition
settings went from 470 to 590 wins. Both tests improved in every block of
150 pairs on each map type.

With nine rivals on Large maps under the same test conditions, wins rose
from 479 to 598 in 600 pairs. The lineup gained 119 wins and lost none,
an increase of 19.8 percentage points (paired bootstrap 95% interval 16.7
to 23.0). Religion accounted for 503 of the 598 wins. Excluding the
religious guest, the rivals won 498 of 500, up from 460. The median end
turn moved from 160 to 141. With Competition settings, wins rose from
528 to 593 in a separate 600 pairs. These results measure simulated games.

**Mixed AI Strategies** (`share_out` in `tools/civ6_solo.py`). Asked to
choose, every engine at a Civ VI table took the others for strangers and opened on
Diplomacy: all twelve engine rivals of CIVVIS's first four Deity games did, and took each
other's votes. Now one plays for Culture, one for Religion, one for Science, one for
Diplomacy, one for conquest, and any others for Science. The game's seed decides who has which, so opponents differ from game
to game and a loaded save goes on with the same ones. The mix skips disabled victories.
With at least two engine rivals and both Culture and Religion open, the mix reserves
the only eligible founder for Religion if just one rival can recruit a Great Prophet.
Kongo can found a religion under Nzinga Mbande. Mvemba a Nzinga cannot.
In **CIVVIS + Firaxis** the engine skips Religion. Choosing a specialty in **Choose AI**
still gives every rival that one. In the simulator, six seats
with Deity's bonuses on a small map with continents, Online speed (150 maps, default
genome with the live lists):

| Every seat's goal | First win, median turn | Won by |
|---|---:|---|
| Diplomacy, as before | 141 | Science 141, Diplomacy 9 |
| Science | 128 | Science |
| Culture | 121 | Culture |
| One Diplomacy, one Religion, the rest Culture | **119** | Culture 90, Religion 54, Diplomacy 6 |

The first row is the real game's too: engine rivals won there on Science at turns 138 and
140. With goals of their own they won real games on Science at turns 129 and 137 and on Culture
at turn 117, and, played on from one save of turn 64, on Religion at turn 102 and on Culture at
turn 111 (Deity, Online, five engine rivals, the person's seat played by a test script).

Only one seat plays for Culture, although the simulator likes several. That victory needs
more visitors than any rival keeps tourists at home, and in the real game a second Culture
seat raised that bar for the first from about 147 to 364 at turn 131
(`single-20261224T214233Z`). In 1,200 further simulated games with goals drawn at random, a
seat alone in its race won 44% of the time on Culture, 32% on Religion, 30% on Science and
8% on Diplomacy. A second Religion seat left almost nothing for either (1% each); Science
bears a second one best (24% each, 48% together).

The conqueror is there for the wars. Without one, five rivals played 129 turns in the
real game and fought none (`single-20261224T225040Z`). In 315 simulated games of six
seats with Deity's bonuses and goals drawn from the same mix:

| Conquerors at the table | Games | First win, median turn | Cities a conqueror took | Cities each other seat lost |
|---:|---:|---:|---:|---:|
| 0 | 65 | 126 | | 0.13 |
| 1 | 118 | **125** | 2.9 | 0.55 |
| 2 | 73 | 129 | 2.9 | 1.00 |
| 3 or more | 59 | 136 or later | 3.2 | 2.2 |

One makes the table no slower, two do. It rarely wins by conquest (3%) and changes over
when another victory is nearer. In the real game (`single-20261225T001615Z`, Deity,
Online) it declared war on two rivals (t84, t91), took two city-states, had the most
cities (14) and won the game on Science at turn 137.

**One rival runs the crusade.** JackOfAllTrades and ForwardSettle are assigned no victory, and
an engine sees only what a player in its seat sees. At first it took the other rivals for
strangers and opened on the race that a single seat wins most often. Above Prince that is
Religion, which LeapOfFaith already plays for, and two crusades stand in each other's way. Set
to JackOfAllTrades, all five rivals ran one. A game loaded after its first tenth lost even that
plan. Now the mod and the app name the table to each engine, in seat order and with its own
seat marked: `tourist,jack:me,holy` (`sit_at` in `src/strategies.rs`). From that every engine
works out the same deal (`src/ai/advanced/a_race_each.rs`):

- An assigned victory stays. An adaptive rival opens as before, unless another plays for
  Religion. Then it plays for Culture, beside one other at most, and otherwise for Science.
  Diplomacy comes last, because Civilization VI casts every rival's votes in the World
  Congress itself.
- If a rival plays for Religion, the others found none and leave it the Great Prophets. They
  answer the person's religion at once: no friendship with its founder and a soldier at home
  for each city while its Missionaries are near. Once a first city or another civilization has
  turned, a rival with those Missionaries at its cities goes to war against them.
- A rival that is alone at the table plays as before. Only a civilization that can recruit a
  Great Prophet plays for Religion.

The list comes from the save, so a loaded game goes on with the same deal. What a person plays
for is not in it.

Simulated games chose this (2026-12-27): six players, Online, Continents and Pangaea, five
rivals by the rules of the mod on the same maps and seats, 320 games a row. The sixth seat
stood in for the person, in half the games with two bonus steps more than Deity's rivals (one
more than Prince's), in half with none. The weak one never won. The turn is the mean of the
rivals' victories against it.

| JackOfAllTrades opens on | Founders | Deity: strong stand-in wins | Rivals win on turn | Prince: strong stand-in wins | Rivals win on turn |
|---|---|---:|---:|---:|---:|
| as before (Religion, on Prince Culture) | everybody | 40 of 80 | 113 | 32 of 80 | 123 |
| Science | everybody | 22 | 96 | 31 | 127 |
| Culture | everybody | 20 | 92 | 32 | 123 |
| Science | one rival | 18 | 85 | 15 | 110 |
| **Culture** | **one rival** | **16** | **84** | **18** | **109** |

Another 1,280 games on 160 new maps a level confirmed it, 320 to a row. By then the simulator
spread religions by the game's own functions (#11334):

| | Deity: strong stand-in wins | Rivals win on turn | Prince: strong stand-in wins | Rivals win on turn |
|---|---:|---:|---:|---:|
| as before | 34 of 80 | 112 | 26 of 80 | 120 |
| Culture, one founder | 16 | 82 | 12 | 105 |
| **and they answer the person's religion** | **3** | **81** | **2** | **106** |
| the same by the rules of civvis.ai | 2 | 83 | 0 | 105 |

A strong stand-in that played for Religion itself won 20 of its 32 games while nobody answered
it, and 1 of 32 since. The last row also lets a strategy leave a lost race, as on civvis.ai. It
was no stronger, so inside Civilization VI a rival keeps its strategy.

All these games were played with the strategies of civvis.ai. **CIVVIS competition tactics**, on
by default for a new Single Player game (#11494), adds about 180 settings to each rival that were
chosen for one CIVVIS seat against other AIs. As a table of five they are weaker with them. Two
rounds of games on other maps, 160 a level and round, counted as above:

| | Deity: strong stand-in wins | Rivals win on turn | Prince: strong stand-in wins | Rivals win on turn |
|---|---:|---:|---:|---:|
| Strategies of civvis.ai | 6 of 160 | 83 | 8 of 160 | 104 |
| Competition tactics | 56 of 160 | 107 | 16 of 160 | 115 |
| The same, SwingVote founding no religion (one round) | 14 of 80 | 93 | | |

SwingVote founded one on Deity for its Mahabodhi Temple. It no longer does beside a rival that
plays for Religion. The stand-in hardly attacks, so these games do not show what the settings do
for a rival's defence.

Three of the settings turned the rivals on their own crusade. Each answers a rival's religion,
and the religion nearest to winning was the one that a rival played for:

- `faith-war-at-match-point-2`: no friendship with its founder, and war once its Missionaries
  are about to turn the seat's cities.
- `world-religion-condemns-the-faith-2`: a vote in the World Congress to condemn it, and a hunt
  for its Missionaries at peace.
- `faith-strike-wipes-the-spreaders`: a surprise war when several of its Missionaries can be
  caught at once.

Since 2026-12-28 rivals that know their table leave its religion out of all three and still
answer the person's (`is_our_tables_faith` in `src/ai/advanced/one_faith_at_the_table.rs`). Where
Civilization VI plays some of the rivals itself, they answer every religion as before. A new
setting that acts against "a rival's religion" has to ask the same question.

Sparing it in the first made the game end 4.1 turns sooner on 160 maps (standard error 1.2). The
other two were found on those maps and confirmed on 160 new ones, half of them on Pangaea, each
played with all three rows, 40 games to a figure:

| | Deity: strong stand-in wins | Rivals win on turn | Prince: strong stand-in wins | Rivals win on turn |
|---|---:|---:|---:|---:|
| Strategies of civvis.ai | 1 of 40 | 82 | 0 of 40 | 106 |
| Competition tactics, the first setting mended | 3 of 40 | 90 | 2 of 40 | 109 |
| **Competition tactics, all three mended** | **1 of 40** | **86** | **2 of 40** | **102** |

Over those maps the game ends 4.7 turns sooner than with the first alone (standard error 0.8), and
1.2 later than with the strategies of civvis.ai (standard error 1.2): 3.9 later on Pangaea and 1.4
sooner on Continents. In Civilization VI the second setting may matter less than here, because the
game casts the rivals' votes itself.

Since 2026-12-29 they leave it out in two more places. `friendship-spares-the-converter` no longer
refuses its founder a friendship, and the reading of how close a rival is to winning
(`rival_victory_pressure`), which trades, alliances and war plans ask, passes over that race. On
480 further maps this made the game end 1.3 turns sooner (standard error 0.4), and the strong
stand-in won 14 of 240 games instead of 19. On the 160 of them that the strategies of civvis.ai
played as well, the two were level: 0.2 turns sooner with competition tactics (standard error 1.2).

With four civilizations or fewer a rival answers every religion once it has met the person's, by a
rule of its own (`table_guards_its_faith.rs`), and that one leaves out the table's religion too. Two
rounds of 160 maps with four players: the game ends 3.7 and 1.5 turns sooner (standard errors 1.0
and 0.7), and the strong stand-in won 6 and 8 of 80 games instead of 8 and 11.

Rivals still went to war with their own crusader: 49 times in 320 six-player games. The first
setting has a second way in, for a religion that is turning the seat's own cities and not yet the world,
and it did not ask. Neither did `faith-war-before-the-flip-2`, `faith-war-at-match-point` and
`religious-match-point-defence`. Since 2026-12-29 all four do. On those 320 maps 13 such wars are
left, the game ends 0.9 turns sooner (standard error 0.25), and the strong stand-in won 1 game with
and without. Of the wars that are left 11 are Siege's, which lives by taking cities.

**With Religious Victory switched off** a strong player still beat this table most of the time. The
rivals are then dealt without LeapOfFaith, whose crusade wins most games otherwise, and they had no
other answer. Most of them were the person's declared friends or allies to the end, so no war over a
Science or Culture race was legal. In 114 of the 147 games that the strong stand-in won below, nobody
was at war with it at the end.

Since 2026-12-29 they answer a person who runs away with the game (`a_person_runs_away` in
`src/ai/advanced/culture_leader_war.rs`): one who knows at least 40 technologies and civics, and 4%
more than anybody else. That person gets no new friendship or alliance, and once they lead the
Culture race and have run a quarter of it, war. The rule that does this on civvis.ai had been left
out of live games. It was chosen on 160 maps and confirmed on 240 new ones, half on Continents and
half on Pangaea, six players, competition tactics, a strong stand-in in every game:

| Religious Victory off | Deity: strong stand-in wins | Prince: strong stand-in wins | Rivals and stand-in, mean last turn |
|---|---:|---:|---:|
| before | 82 of 120 | 65 of 120 | 124 |
| **answering the runaway** | **64 of 120** | **55 of 120** | 128 |

The 40 were added after those games, so that one technology more on turn 15 costs nobody a friend.
With them the same maps gave 119 wins and without them 114, which is within chance. Going to war over
a Science race as well won 5 more of the 160 maps, also within chance, with three or four of the five
rivals at war with the person at the end, so it was left out.

Where one of the table plays for Religion the rule is off while that crusade can win. On 235 maps
with every victory open it won nothing (the stand-in won 3 games instead of 2) and the game ended
1.1 turns later (standard error 0.6).

The stand-in hardly defends itself against a crusade, and a person may well. So the same table was
played against a stand-in whose cities take no foreign religion, with nobody able to win by
Religion. It won almost half the games. Since the end of 2026-12-29 the rivals therefore answer it
once the crusade has failed (`a_crusade_decides_it`): the person is the only one left that a rival's
religion has not converted, or no rival founded one. It was chosen on 235 maps and confirmed on 234
new ones, played like those above:

| A strong stand-in that cannot be converted | Deity: it wins | Prince: it wins |
|---|---:|---:|
| the rule off beside a crusader | 130 of 236 | 97 of 233 |
| **answering once the crusade has failed** | **111 of 236** | **96 of 233** |

All of the gain is on Deity. Against the ordinary stand-in 229 of 235 games came out the same as
before, and it won 2 of them either way. Answering from the start, crusade or not, took 6 more of the
first 235 games from the one that cannot be converted, within chance, but it slows the crusades that
do win.

LeapOfFaith lost its slowest games at sea. On a player's board an unseen tile beyond known water
is open to ships only, so a Missionary under way had nowhere to look, and with its own continent
converted the whole corps stood still. Since 2026-12-29 the spreaders make for the edge of the
water they know, and once the ocean is open half of those that look for a rival sail first
(`spreaders_look_past_the_shore.rs`). On 640 maps the game ends 0.7 turns sooner (standard error
0.2): 1.2 on Continents, 0.2 on Pangaea. The strong stand-in won 9 games instead of 10. With the
whole corps at sea it had won more games than before in a first round, 16 instead of 11 of 640.

The price is variety. Of the games the rivals won, religion decided 138 of 157 on Deity (32 of
126 before) and 123 of 158 on Prince (84 of 134). With Deity's bonuses a religion spreads as
fast in Civilization VI itself: in recorded games the leading one held 16 and 19 cities at turn
50 and 19 to 39 at turn 75, against 13 to 27 and 21 to 45 in four of five simulated games by the
old rule, and one of them ended that way on turn 100. For Prince there is no such game yet.

The stand-in defends itself late. If it has a religion it keeps Inquisitors at home, but its
soldiers meet a rival's Missionaries only once everybody else is converted. A person can begin
sooner: a notice tells them when a rival's religion has reached a third of the civilizations
(in half the games 42 turns or more before the end on Deity, 53 on Prince) and again at two
thirds. A religion of their own, soldiers against Missionaries or a war hold it up, and
Religious Victory can be switched off in Advanced Setup.

**SiegeTheDay stays a conqueror.** Since 2027-01-01 it plays for Domination to the last turn of every
game (the operator: "the purpose of siege the day is to conquer other civs. that is the end goal of
this strategy"). Two rules below had it leave for another victory, at turn 75 with three players and at
turn 100 with more. They now hold only for a Domination seat that is not SiegeTheDay. With them it won
more often, so this rival now takes more cities and wins fewer games; [ELO.md](ELO.md) has the numbers
from civvis.ai's own games. It was not played again with the mod's own players.

**A conqueror that cannot finish turned to Science.** A SiegeTheDay rival that had taken one original
capital stayed on conquest to the end of the game. It ended with more cities than anybody else and
won the least: 7 of 217 seats in one survey, where the other strategies won 9% to 18%. Since
2026-12-29 such a seat counts at turn 100 of an Online game: if it still lacks three or more of the rivals'
capitals, it plays for Science (`conquest_is_spent` in
`src/ai/advanced/stalled_conquest_takes_science.rs`). This needs another CIVVIS rival in the game.

It was chosen on 160 maps and confirmed on 320 new ones, six players, Religious Victory off, a
SiegeTheDay in every game, half on Deity and half on Prince. 259 of the 320 games came out the same.

| | SiegeTheDay wins | The person's stand-in wins | SiegeTheDay's cities at the end |
|---|---:|---:|---:|
| before | 13 of 320 | 86 of 320 | 12.5 |
| **turning to Science** | **21 of 320** | **87 of 320** | 12.3 |

So it makes this one rival better and the table no harder: the wins come from the other rivals.
With every victory open LeapOfFaith has mostly won by then: 156 of 160 further games came out the same,
and nobody won more or less.
The whole rule of civvis.ai, where a conquest with nothing under way is left from turn 75, was tried
on the first 160 maps. SiegeTheDay won 16 instead of 7, but the person's stand-in won 88 instead of
77 (within chance), so live games keep their later clock.

**It keeps the way free for a war it wants.** A friendship or an alliance bars a war for 21 turns of
an Online game. SiegeTheDay works out the earliest turn it could want to attack each player, and signs
a pact only when that is sure to end first, a person's offers included
(`src/ai/advanced/friendship_waits_for_the_war.rs`; the numbers are in [ELO.md](ELO.md)). Since
2027-01-01 it does so in every game. Since 2027-01-02 it has fewer friends: at peace it refuses every
player it could want to attack in time, and signs only with the allies of the one it wants to attack
first, who would otherwise join that war. While it is at war it still takes friends, who stay off its
back. It counts the allies who would answer a war, which the mod reads where the diplomacy screen shows
them (`allied_with`). This was played in civvis.ai's own games, and not yet with the mod.

**With three players it left at turn 75.** There a SiegeTheDay rival that is at peace and has taken
no city by turn 75 of an Online game turned to Culture on Prince and below, and to Science above
(2026-12-29 to 2027-01-01, `conquest_among_several` in
`src/ai/advanced/stalled_conquest_takes_science.rs`). It never won one of the 54 seats it had in the
first survey. On 320 new maps with three players, Religious Victory off, half on Deity and half on
Prince:

| | SiegeTheDay wins | The person's stand-in wins |
|---|---:|---:|
| before | 17 of 320 | 223 of 320 |
| **leaving at turn 75** | **45 of 320** | **216 of 320** |

With every victory open it won 13 instead of 5 of 80, and the stand-in 43 instead of 45. Most of the
new wins come from the third player, and the stand-in's change is within chance. Four players were
tried first and left out: there the stand-in won 100 instead of 90 of 160.

**At a large table CultureShock plays for Science.** A Culture Victory needs more visitors than the
most cultured of all the others keeps at home, so every further player puts it further away. With six
players CultureShock wins about as often as the other rivals. With ten and Religious Victory off it
won 2 of 127 seats. Since 2026-12-29 a rival that plays for Culture turns to Science on its first turn
when the game has eight civilizations or more, no teams, Science Victory and another CIVVIS rival
(`culture_is_hopeless_at_a_large_table` in `src/ai/advanced/deity_culture_lane_takes_science.rs`).
JackOfAllTrades does too where it was dealt Culture.

It was found on 80 maps with ten players and confirmed on 360 new ones, half on Deity and half on
Prince, each played with and without it, a strong stand-in for the person in every game:

| Religious Victory off | CultureShock wins | The person's stand-in wins |
|---|---:|---:|
| 8 players, 80 maps | 4 -> **16** | 39 -> **31** |
| 10 players, 80 maps | 0 -> **9** | 32 -> **28** |
| 12 players, 40 maps | 1 -> **9** | 15 -> **13** |
| together, 200 maps | 5 -> **34** | 86 -> **72** |

On Prince the stand-in won 27 instead of 39 of 100 and on Deity 45 instead of 47. With every victory
open LeapOfFaith decides most games as before (144 of 160, now 147), and the stand-in won 5 instead
of 3, within chance. The price is variety: such a table has no Culture race.

With the BBG rules, without Barbarians and with others who hold a bonus it goes back to Culture on
turn 60 at Online speed (2027-01-01). At a table of ten it then won 22 of 240 games instead of 9, and
the rest of the table lost nothing by it (`docs/eval/2027-01-01-culture-at-a-table-of-ten.md`).

**With two to four players SwingVote plays for Culture.** The same rule turned round: with few others
there are few to keep their visitors at home, and a Culture Victory comes before the World Congress is
won. SwingVote won 21 of 240 games as a Diplomat there. Since 2026-12-29 it plans for Culture from its
first turn with two or three opponents, no teams, Culture Victory and another CIVVIS rival
(`the_congress_is_late_at_a_small_table` in `src/ai/advanced/congress_leaves_for_culture.rs`). It keeps
its place in the World Congress, where the mod still votes for it as for a Diplomat. With Religious
Victory off it sits in every game of that size, as the highest-rated plan left.

It was found on 240 maps with three to five players and confirmed on 400 new ones with three and four.
The final code then played these 400 further maps, SwingVote in every game, a strong stand-in for the
person, half on Deity and half on Prince:

| | SwingVote wins | The person's stand-in wins |
|---|---:|---:|
| Religious Victory off, 3 players, 120 maps | 7 -> **40** | 89 -> **64** |
| Religious Victory off, 4 players, 120 maps | 9 -> **27** | 71 -> **61** |
| every victory open, 160 maps | 17 -> **23** | 78 -> **75** |

With five players it won no more, and the stand-in did (44 instead of 38 of 80), so larger tables keep
their Diplomat.

Against a single opponent with Religious Victory off the mod always sends SwingVote, and as a Diplomat
it lost nearly every game. Since the same day it plans for Culture there too. Chosen on 160 maps and
confirmed on 320 new ones, half on Deity and half on Prince:

| One against one, Religious Victory off | SwingVote wins | The person's stand-in wins |
|---|---:|---:|
| Deity, 160 maps | 1 -> **52** | 159 -> **108** |
| Prince, 160 maps | 1 -> **22** | 159 -> **138** |

With every victory open the mod sends LeapOfFaith to a duel instead, which won 37 of 160 as a crusader.
Playing for Culture it won 47, within chance, and for Science 11, so it stays a crusader. All of this is
simulated.

**At Standard speed only the duel rule is shown to help.** The rules above that send a rival of the mod
to another victory were all chosen and confirmed at Online speed. On 2026-12-29, 340 new maps were played
at Standard speed with and without all of them, Religious Victory off, half on Deity and half on Prince,
against the same stand-in for the person:

| Players | Maps | The person's stand-in wins |
|---|---:|---:|
| 2 | 60 | 59 -> **48** |
| 3 and 4 | 120 | 80 -> **82** |
| 6 | 60 | 24 -> **25** |
| 8 and 10 | 100 | 39 -> **37** |

Nowhere did the stand-in win more than chance allows, so the rules stay on at every speed. But the large
gain with three and four players at Online speed did not show here, and SwingVote itself won 15 games
without the rules and 13 with them. These are few games and simulated.

**A city left open is taken, by you or by anyone else.** A rival on Science, Culture or
Diplomacy builds no army for a war, but it has soldiers, and it uses them on a neighbour's
city of three or more citizens that they can take as they stand
(`idle-army-takes-the-open-city`, armed in `deploy/hotseat-force-on.txt`). As a rule it
denounces the owner first and declares war about five turns later, so there is time for
Walls. It leaves friends and allies alone, and an owner whose army is the larger. In
three real games from one save (`single-20261225T052542Z`, `T060604Z` and `T165520Z`, Deity,
Online) a Culture rival denounced the person at turns 69 to 71, declared war at turns 74 to 76
and took their only city at turns 101, 95 and 84 to 89; before the rule, about 45 games had seen
one war on the person. In the last of them the person had what the game allows a player, up to
eight soldiers, one a tile; in the first two 27 stood on the city's own tile. The test script
builds no Walls, which a real player can in the turns between. Against other engine rivals the rule costs nothing: 270 of
1,440 simulated seats won with it and 269 without, each map played both ways. A Religion
seat does without it.

Release the app first and the item second: the Workshop page sends players to a download
that must already have **Single Player** in it.

**What stays on a player's disk.** Each session of the program has a folder of its own in
`~/civvis-civ6-runs/hotseat`, with one log a rival: 65 to 85 MB each for a whole game. The
packaged program packs the logs of earlier sessions as it starts (to about a seventh, in a
second or less each) and keeps the newest five
(`civ6_solo.tidy`). A session started with a `--tag` of your own, one from a checkout and
every Hot Seat game stay as they are; `tools/civ6_events.py` reads both kinds.

Rivals played by the engine trade and make peace with each other through a mailbox: Civ
VI answers no offer in their place, and a deal is made only after both engines agreed.
They become friends and allies the same way: each engine says every turn whose friendship
it would accept, and what another asks for is made when the game offers it (an alliance
takes a friendship and Civil Service on both sides). What a rival offers you, a friendship
among it, and its denouncements come up on the usual leader screen at the start of your
next turn, one at a time. A rival whose friendship you turn down asks again after 15 turns,
then after 30, and so on.

`python3 tools/civ6_solo.py --seats 1,3,5` sets up and plays a whole game by itself,
with the engine in those seats and Civ VI's own AI in the others at the same
difficulty. Such games measure the rivals and are never filed as CIVVIS results.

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
AI fix never needs these operations. Only the optional app uses a separate
Single Player database.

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
Use the native AI log check above for AI fix.
