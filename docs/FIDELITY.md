# Fidelity: making CIVVIS an exact match for Civilization VI

> **Plain-English overview:** Because CIVVIS builds and tests strategies in
> its fast open-source simulator before compiling them offline into the free
> [CIVVIS AI fix](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> Steam Workshop mod (which keeps normal Civ VI rules with no modded units or
> balance changes and is proven beating Lv 8 Deity with zero AI bonuses), the
> simulator's rules must closely match Civ VI's real game database (unit costs,
> district rules, combat math, and victory conditions). Want to see the AI in
> action? [Watch the simulator live](https://civvis.ai/) or
> [battle CIVVIS AI in Civ VI](https://civvis.ai/battle-civvis-ai-in-civ-6/).

CIVVIS started as a Civ-6-*like* engine: rules transcribed by hand from the
Civilopedia and the wiki, tuned until games felt right. That is enough to train
an agent that is superhuman *at CIVVIS*. It is not enough for the goal this
project is actually aimed at — an agent whose policy transfers back to the real
game. A policy trained against wrong unit costs learns wrong build orders.

This document defines what "exact" means here, how it is measured, and what is
built next.

## The prose is not the ruleset

`tools/civ6_fidelity.py` needs the game's *install* directory to replay the XML
load order, so it cannot run without Civilization VI installed. It is not the
only route to the shipped numbers: a machine that has ever run the game leaves
the compiled gameplay database behind at

    ~/Library/Application Support/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite

(`%LOCALAPPDATA%\Firaxis Games\...\Cache\` on Windows), and that file is a
plain read-only SQLite database with the whole ruleset in it — `LoyaltyLevels`,
`Happinesses`, `GlobalParameters`, `Units`, and 400-odd more tables. Query it
directly before changing any number.

## Vietnam's Harbors

Nine Dragon River Delta reads "All land specialty districts can only be built
on Rainforest, Marsh, or Woods" (`LOC_TRAIT_CIVILIZATION_VIETNAM_DESCRIPTION`).
CIVVIS applied the limit to every specialty district, and no coast tile carries
one of those features, so Vietnam could never place a Harbor or a Water Park.
In 40,000 screen games, 1% of its 1,626 seats with every victory open ever had a
Harbor, against 89% of the other seats, and 0.2% built the Statue of Liberty,
against 16%. Those seats won 9.8% of their games, against 16.8%.
`DistrictSpec::is_land_specialty` now holds the rule for the site list, the
production menu and the Settler's scan.

## A point of Production mends ten points of wall

Repair Outer Defenses mended one point of wall for one of Production, so a city
making 7 needed fourteen turns for the 100 points of Ancient Walls. The game
mends ten (`COMBAT_HEAL_CITY_OUTER_DEFENSES` = 10), and the city needs two.

| live city (T12 Deity) | Production | wall missing, turn by turn |
|---|---:|---|
| 2026-12-23, turns 145-148 | 6.9 | 144, 75, 6, 0 |
| 2026-12-22, turns 106-109 | 3 | 100, 70, 40, 10 |
| 2026-12-20, turns 130-131 | 5 | 75, 25 |

In 91 Deity games from 2026-12-18 to 12-24, 62 turns ended on a repair that had
displaced another item, in a city not hit again and still making something. All
62 fit: 52 whole walls that ten a point could pay for, and 8 part repairs of 9.9
to 11.2 a point (the log rounds Production down). The other two are a city that
made 0 and mended nothing.

The price in the production menu is something else. It read the missing wall over
20, rounded down, on 150 of 151 offers: a tenth of the wall, halved by Online
speed. The mending is not halved, so a repair quoted at 7 took 14 Production. A
live game keeps the host's quote; the engine's own price is the whole tenth.

**Whole points, and a cheap ending** (2026-12-26). Each turn the game puts all the
Production in and mends whole points with it (`2b52f8`); what is short of a point is
gone, where CIVVIS kept it for the next turn. The turn that ends a repair counts what
it leaves over against the menu's price and not against the wall, so on Online half
of what the wall took goes on to the next build. In 500 logged games, over repairs of
20 points and more followed by two turns on one build whose Production is known, 173
endings fit the menu's price, 8 the whole tenth and 16 both. Another 154 fit neither,
most of them units, which cards make faster.

One repair mends the City Center's wall and the walls of the city's Encampment
together. With the City Center's whole and the Encampment's broken, the menu
offered it 100 times and priced the Encampment's gap each time; with both broken
it priced the larger gap, 21 times of 21. It was never offered while the
Encampment stood pillaged (0 of 149 readings). CIVVIS looked at the City Center
alone, so the live seat was refused all 100, and had a second project, Repair
Encampment, that Civilization VI does not have. That one is no longer offered: a
pillaged Encampment is repaired as a district, and its garrison heals by itself.

## An unmet empire's land introduces it

CIVVIS met an empire only when a unit or a City Center of its came into sight.
In 222 live games to turn 60, our own move brought an unmet empire's land into
sight 96 times with none of its units there. We had met 73 of the owners in that
same frame and the other 23 by the next frame in the log. A border that grows
into ground already in sight is the exception: 7 of 8 waited, for up to five
turns. Since 2026-12-23 `Game::meet_everyone_in` counts any
owned tile in sight, and does not model that exception.

## Congress calendar

Gathering Storm sets the first World Congress in the Medieval era. Its
30-turn regular interval on Standard becomes 20 turns on Online in
`GameSpeed_Durations`. The simulation opens the vote on Medieval entry.
Each player has one full round to submit a ballot. The result takes effect
on the next turn and remains in force through the next regular vote.

In the held-out Online Deity records, 1,528 of 1,528 observed Medieval
entries showed zero turns left and then 19. Of 9,362 regular reviews,
9,355 had a recorded submission on the previous turn. The other seven
lacked that record. Both laws remained active across 7,901 complete
20-turn intervals. In 231 of 232 complete one-turn delays, a Special
Session occupied the scheduled result turn. All 223 delays with both
effects observable on both days retained both laws.

An Online city capture can queue a Special Session for the next round.
A session that actually opens can delay the regular vote. A stale request
has no effect on the calendar. Saving preserves the next regular opening.
The interval between special sessions is unchanged.

Until 2026-12-24 only Online kept this calendar. The other speeds waited for a
turn divisible by the interval, which could be a whole interval after Medieval
entry, and held the vote open for five turns, which no shipped row asks for.
Every speed now keeps the one above. 🟡 Every recorded game is Online, so at the
other speeds it rests on `Congress::Manager::DoTurn`, which counts turns since
the last session and does not read the speed.

## Closed: what a game speed does to a price, a drought and a Governor

| Rule | The game | CIVVIS had |
|---|---|---|
| Production cost of a building, wonder or project | cut to a whole number: at Online a Granary is 32 and a Workshop 97 | 32.5 and 97.5 |
| Price of a building | from the cost before the cut, down to a multiple of 5: 130 Gold for the Granary (1,017 quotes), 390 for the Workshop (49) | the same, but not rounded under a discount |
| Drought, 5 or 10 turns (`RandomEvents.Duration`) | on the cost scale: 2 or 5 at Online, 15 or 30 at Marathon | 5 or 10 at every speed |
| `ESPIONAGE_NEUTRALIZE_GOVERNOR_BASE_TURNS` 6 | on the cost scale, 3 at Online. He loses his seat, and has to be sent back and establish again | 4 at Online, and he kept his seat |
| Sovereignty (`WC_RES_SOVEREIGNTY`) | on the ballot through the Modern era | only at Online |
| The Diplomatic Victory resolution | only while that victory is on | always, except at Online |

In the last six recorded games all 3,251 Gold prices of buildings are multiples
of 5. A unit is priced from its whole cost instead: a Spearman takes 32 and
sells for 125. Recorded Governors read `city` -1 while they are out, with 2 to 4
turns left when first seen; a more experienced Spy keeps one out longer ("What a
Spy's mission leaves behind"). 🟡 The drought amounts are read from the game's code,
not from a recorded game.

## Diplomatic Victory Points

The lane that steals most of our live games is the one whose sources are
smallest and least visible. **41 of the 74 live losses to a rival's victory are
diplomatic**, and CIVVIS's own diplomacy lane almost never completes — 2
diplomatic victories in 120 contested games, 3 in 60.

⚠ **This section first said six.** It is **ten**. The search that found six
matched `MODIFIER_PLAYER_ADJUST_DIPLOMATIC_VICTORY_POINTS` and missed
`MODIFIER_EMERGENCY_PLAYERS_ADJUST_DIPLOMATIC_VICTORY_POINTS`, which is how a
scored competition pays its winner. Searching one spelling and calling the list
complete is the mistake.

Seven **content** sources, against a threshold of 20
(`GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED`):

| source | amount | where CIVVIS keeps it |
|---|---:|---|
| `WC_RES_DIPLOVICTORY`, added to regular sessions from the Modern era | ±2 | `convene_congress` also checks the Diplomatic Victory setting on Online speed |
| `BUILDING_MAHABODHI_TEMPLE` | 2 | `wonders.json` |
| `BUILDING_POTALA_PALACE` | 1 | `wonders.json` |
| `BUILDING_STATUE_LIBERTY` | 4 | `wonders.json` |
| `CIVIC_GLOBAL_WARMING_MITIGATION` | 1 | **`tree_effects.json`** |
| `TECH_SEASTEADS` | 1 | **`tree_effects.json`** |

All six are modelled, and the congress injection matches the shipped
`InjectionOnly="true" EarliestEra="ERA_MODERN"`. In the recorded Online
games, disabling Diplomatic Victory leaves both ordinary resolutions on
the agenda and removes the extra vote. The other speeds still use the
era gate alone. Host-supplied ballots remain authoritative.

⚠ **The last two are not in `techs.json` or `civics.json`.** They are in
`tree_effects.json`, the overlay `Rules::load` folds in with `add_effects`.
Looking only at the first two files makes them appear missing, and *adding*
them there does not replace the overlay — it **sums** with it. That is not
hypothetical: an attempt to add them shipped 2 points where Gathering Storm
grants 1, on both nodes.

⚠⚠ **Nothing in the toolchain would have caught that.**
`tools/civ6_fidelity.py` reports zero divergent fields with the doubled values
in place, because it does not audit tree-node effects at all;
`tools/civvis_inert.py` reports zero unconsumed keys, because the key is
consumed either way. `every_shipped_source_of_a_diplomatic_victory_point_is_modelled`
is the only check on these amounts, and it exists because it caught that
mistake. **Tree-node effects are an unaudited surface** — the audit's zero
divergences say nothing about them.

### And three competition awards, which a native game now has

Gathering Storm pays a Diplomatic Victory Point to the **first-place** finisher
of a scored competition, and those recur for the whole second half of a game.
Three modifiers do it, and joining `EmergencyRewards` to `ModifierArguments` on
the installed ruleset gives the whole list:

| award | amount | competitions |
|---|---:|---|
| `NON_EMERGENCY_FIRST_PLACE_VICTORY_POINT` | 1 | World's Fair, Space Station, World Games, and Nobel Peace, which is never called |
| `AID_REQUEST_FIRST_PLACE_VICTORY_POINT` | 2 | Send Aid, Send Military Aid |
| `CLIMATE_ACCORDS_FIRST_PLACE_VICTORY_POINT` | 2 | Climate Accords |

**Six competitions, and all six are modelled** (`Game::NATIVE_COMPETITIONS`).
Until #2379 a competition existed only while a live host named one
(`Game::replace_host_competitions`), then in stages: #2169 seated the first
two, #2171 gave them a switch, #2173 added the World's Fair, #2177 the World
Games and the era gates, #2181 the aid requests.

### The Nobel Prizes are never called

The files have three more: Peace, Literature and Physics. Their
`NOBEL_PRIZE_TARGET_REQUIREMENTS` ask for the Industrial era and for
`REQUIREMENT_GAME_HAS_CIVILIZATION_OR_LEADER_TRAIT`, a trait of Sweden's alone. That
test (`d4e2f4`) starts from a player and answers no when it is given none. A session of
the World Congress hands its competitions to the common check with player -1 (`50eb1c`),
so what is tested is the game itself (`508134`). The other competitions ask for an era
alone, which needs no player. For a Nobel Prize the answer is always no.

| Logged games | Competitions named in them | Nobel Prizes |
|---|---:|---:|
| 60 played as Sweden, the longest | 26 | 0 |
| 32 with Sweden as a rival, of the newest 450 | 34 | 0 |

CIVVIS called Nobel Peace whenever Sweden played, from the Industrial era on, and paid
a Diplomatic Victory Point for it. It no longer does. Sweden's own ability is as before:
Diplomatic Favor for a Great Person, and points from Universities and Factories.

### What each one is, off the install

Every field below is read from
`~/Library/Application Support/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite`
and the shipped `DLC/Expansion2/Data/Expansion2_Emergencies.xml`:
`EmergencyAlliances` for the trigger, `Duration` and `LockoutTime`; that row's
`TargetRequirementSet` for the era window; `EmergencyScoreSources` for what
counts; `EmergencyRewards` joined to `ModifierArguments` for the award.

| competition | era gate | scores | first place |
|---|---|---|---|
| World's Fair | `ERA_MODERN` only (at-least **and** at-most) | Great Person **Points** per turn | 1 point, 50 Favor |
| World Games | `ERA_ATOMIC`+ | athletes project (50), Stadiums and Aquatics Centers 1/turn | 1 point, 50 Favor |
| Climate Accords | `ERA_INFORMATION`+ | CO2 under the biggest polluter's each turn, the three decommissioning projects (100 each) | 2 points, 100 Favor |
| International Space Station | `ERA_FUTURE`+ | astronauts project (30), Spaceports 5/turn, Campuses 1/turn | 1 point, 50 Favor |
| Send Aid | none | the aid project (200), Gold gifts, less 30 a turn at war with the target and CO2 over the average | 2 points, 100 Favor |
| Send Military Aid | none | the aid project (200), Gold gifts, less 200 a turn at war with the target | 2 points, 100 Favor |

**International Space Station and flight speed.** First place attaches
`ISS_FIRST_PLACE_SPACESHIP_SPEED`. Its `Amount` is 3 light-years per turn.
`ISS_SPACESHIP_SPEED_REQUIREMENTS` requires the Exoplanet Expedition, so
winning before launch still helps the eventual flight. The model stores
the first award turn and applies one bonus. The validation games contained
no repeat awards from which to measure stacking.

On ledger `7d682d80`, 84 held-out games had final standings. Of 50 visible
leaders already in flight, 41 gained exactly three points of speed at
settlement. Seven gained more and two had no change. None of the other 83
visible flights gained exactly three. Distance advanced at the old rate
in 49 of 50 cases and at the accelerated rate immediately in none. All
40 readable following legs matched the new rate. All 13 visible leaders
who launched later within 25 turns started at four or more.
These checks use public standings, which can still change before resolution.

**International Space Station and project production.** The top band
earns +40% towards Space Race projects, the bottom band +20%. The two
`ISS_*_TIER_SPACE_RACE_PRODUCTION` rewards apply to the four launches and
both lasers. Train Astronauts earns points but has no Space Race flag.
The bonus adds to other production modifiers in every city. It is
separate from the first-place flight reward. For repeated awards the
model retains the strongest bonus. The 16 recipients in the additional
sample on ledger `1ea1114e` each received the award once.

⚠ **The World's Fair counts points, not people, and that was wrong here until
#2379.** All eight rows are `WORLDS_FAIR_SCORE_GPP_<class>` with
`ScoreAmount="1"`, and their shared description is `LOC_EMERGENCY_SCORE_GPP_DESC`
— "Generating [ICON_GREATPERSON] Great People Points **Per Turn**". So
`FromGreatPerson` is a point, not a recruit. #2173 read it as one point per Great Person recruited; over a 29-turn
competition that is two orders of magnitude too small, and it decides the race
on whether two empires each happened to claim one person. That can create
an artificial tie for first.

⚠ **`FromDistrict` and `FromBuilding` pay for *maintaining*, so they accrue
every turn.** "Maintaining Spaceport Districts", "Maintaining Stadiums". Without
them a competition seated over ground nobody then spends production on closes
with an empty score table, which is exactly what the first native trace of
Climate Accords recorded (#2171).

⚠ **Four shipped score rows stay unmodelled, and each is a rule the data does
not state.** `CLIMATE_ACCORDS_SCORE_CO2` pays for "emissions much lower than the
biggest CO2 polluter" and never says how much lower. `SEND_AID_SCORE_FROM_GOLD`
counts gifts of Gold to the target, a diplomatic action CIVVIS has no equivalent
of. The two `FROM_AT_WAR` penalties (-30 and -200) do not say whether they are
charged once or every turn. Choosing a number for any of them is the #2049
mistake.

**The congress's choice among eligible competitions** is a draw, and nothing
is offered before its lockout is over. See "Aid Requests are voted on".

**Every player tied for the highest positive score has first place.** A competition
with no positive scores awards no points or Favor. Settlement still starts
its lockout. The host records below distinguish an empty contest from a tie.

⚠ **Nothing is paid on the mirrored path** — a live host has already counted its
own. A native competition lives in `Game::competition`; a mirrored one in
`Game::host_competitions`, which nothing native reads or writes.
`a_mirrored_competition_pays_nothing_natively` pins it.

### The mechanism

`Game::native_competitions` runs them, in every game but the mirror of a live one,
whose host runs its own. A native competition presents through the same accessor a mirrored one does — so the production catalog and the AI's
valuation needed no change at all. A congress seats one
(`EMERGENCY_TRIGGER_WORLD_CONGRESS`, not a clock of its own); a completed
scoring project adds the `competition_score` it declares; the per-turn sources
add theirs at the same point in the turn as the yields they count; and the clock
running out pays the eligible tiers.

⚠ **The lockout is per kind**, because the shipped `LockoutTime` is a column on
the emergency row. #2171 made it global, and one empty competition then blocked
every other kind for sixty turns.

### Competition ranks and Favor

Sort the positive scores in descending order, then by ascending player ID.
Number the places from zero. `EmergencyRewards` has three prizes, each with a
requirement of its own, and the installed library shows what they ask (2026-12-25).
`n` counts positive scorers:

| Prize | `REQUIREMENT_PLAYER_GOT_…_IN_EMERGENCY` | Met by |
|---|---|---|
| `FirstPlace` | `FIRST_PLACE` | every score that equals the best |
| `TopTier` | `HIGH_TIER_SCORE` | places through `floor(n / 4)` inclusive |
| `BottomTier` | `LOW_TIER_SCORE` | the places after those, through `floor(n / 2)` inclusive |

A sole leader has the first two. **A co-leader has first place and the band of its
place**: of two equal scores the second has the bottom band, of three the third has no
band. The engine gave every leader the top one. In 420 live games 101 competitions
ended with a tie for the lead, and in 41 of them a leader stood outside the top band.
The panel hides it, because it shows a leader as first whatever its band; its bands
agree with this table at all 94,942 places in those games. 🟡 The Favor of a leader
outside the top band is read from the library alone: the logs show no Favor but our
own seat's, which comes first in every tie.

With six distinct positive scores, the first two have the top band, the next two the
bottom one and the last two nothing. `ModifierArguments` supplies the amounts.

| Competition | First-place points | Top-band Favor | Bottom-band Favor |
|---|---:|---:|---:|
| Aid requests and Climate Accords | 2 | 100 | 50 |
| World's Fair, World Games and International Space Station | 1 | 50 | 0 |

The compiled tier rules were checked against the recorded host standings
at ledger `7d682d80dcabce28d395ad43c11832cada64c123`. After developing
the rule on 200 games, the separate check read 1,675 games. Of these,
614 had standings. Another 46 games lacked a readable final segment.
The rule reproduced the award band for all 174,773 displayed
positions, including 2,880 tied leaders and 2,178 places where reversing
the tie order would change a lower award. Repeated displays count here.

An award can change between the last visible standings and resolution.
Across 1,493 transitions with readable balances, the predicted point
change matched 1,469 times. Favor after subtracting the next turn's income
was within one of the expected amount 1,448 times. Paying only a sole
winner matched 1,453 and 1,363 respectively. I also compared public point
totals for tied rivals. In 38 of 44 resolutions with at least two visible
co-leaders, at least two received exactly the first-place point increment.
Other income, resolutions and intervening turns can affect those balances.

### What costs a member of an Aid Request (2026-12-24)

`EmergencyScoreSources` takes score away in three rows. Two are modelled
(`CompetitionScoreSource::WarWithTargetPerTurn`): a member at war with the
target loses 30 a turn in a Send Aid request and 200 a turn in a Send Military
Aid request, and may go below zero.

It was checked against the host's own scores in 13 live Deity games started
2026-12-21 to 12-24. In `civvis-20261224T005956Z` our seat's score was level
until turn 88, fell by 30 on turn 89, the first turn the target was at war with
us, and kept falling by 30. In `civvis-20261223T052403Z` one rival went from
-200 on turn 157 to -1,000 on turn 162 of a Military Aid request, 200 at a time.

The third row is `SEND_AID_SCORE_FROM_POLLUTION_REQUEST_AID` (-400,
`FromBadCO2Footprint`), and Send Aid alone has it. Each turn the game counts what
every civilization emitted and keeps the average, a whole number (`5745f8`). A member
above it loses a thousandth of the 400 for each point over (`50c450`), so 0.4 a point,
and the loss is cut to a whole number.

Our seat's score was checked on 2,332 turns without a gift, a project or a war with the
target, in 420 logged games. The log has our emissions and the world's, not each
rival's, and in some games the world's is more than the average counts. So the loss must
lie between the one with all of the world's in the average and the one with ours alone:
it does on 2,294 turns, and on 238 of the 241 that lost anything. With all of the
world's it is exact on 2,217.

The Climate Accords count the other way: a member scores what the biggest polluter
emitted over it (`50c294`), a point for each point on the climate screen. CIVVIS kept a
turn's emissions in thousandths of a point and paid those, so a simulated game's Accords
went to 1,000 times the score, and a decommissioned plant's 100 points were nothing.

### What the Send Aid project brings the one who asked (2026-12-26)

Finishing the project is worth 200 points, and it also puts 200 Gold into the
target's treasury (`PROJECT_COMPLETION_SEND_AID_TO_AID_REQUESTS` and its military
twin, Amount 200). The library (`d94218`) goes through the running requests, takes
those the sender has joined, and adds the Gold to each target. It takes nothing from
the sender, and the game's speed does not enter.

Aid Requests in 420 logged games, each turn's change in the target's Gold less its
income:

| The turn | Turns | 100 Gold or more over the income |
|---|---:|---:|
| no member's score rose by a project | 2,419 | 42 |
| a member's score rose by 180 or more | 365 | 154 |

A rise in score can also be a gift of Gold. On the 59 turns with one project of our own
and no Gold gone from us, the commonest change was 200, on 16 of them; without a
project it was nought. CIVVIS paid the points alone.

### What the World's Fair pays

First place earns 100 points in every Great Person class
(`WORLD_FAIR_FIRST_PLACE_GREAT_PERSON_POINTS`, Amount 100). The top band earns two
random Inspirations among the Industrial to Information civics
(`WORLD_FAIR_TOP_TIER_CULTURE`, Amount 2) and the bottom band one
(`WORLD_FAIR_BOTTOM_TIER_CULTURE`, Amount 1). We paid only the Diplomatic Victory
Point and the Favor until 2026-12-24.

The logged games are all at Online speed, so the speed does not scale the points:
in 37 of 39 wins at least five classes rose by 100 on the turn of the award, and
the Prophet's points rose by 100 in as many. On award turns that finished no civic of our own, first place
gained two Inspirations 25 times of 26, the rest of the top band 6 of 6, and the
bottom band one 21 times of 23.

### World Games Tourism

First place earns 2 Tourism per Campus. The top band earns 2 per Stadium
and Aquatics Center, the bottom band 1. The
five World Games district modifiers in `EmergencyRewards` check the
district type and, for a venue, the building in that city. The award
follows the player's completed districts, including replacements, before
empire percentages apply. A live host supplies its own Tourism total.

At ledger `7d682d80dcabce28d395ad43c11832cada64c123`, a separate sample
after 200 development games included 43 first-place transitions with
eligible holdings and stable counts of cities, relevant districts and
venues, Wonders, Great Works and known empire multipliers. The predicted
change matched 35 times. Mean absolute error was 1.21 Tourism, compared
with 9.63 for zero change. Other sources can change on the same turn.
Only one qualifying lower-tier result had a venue. The venue rates come
from the database.

**A second prize pays again** (2026-12-26). The library adds the `Amount` to what the
district draws already (`c98788`), and the Space Station's to every space project's
Production (`cac998`). Of 857 logged games of 225 turns and more one won the World Games
twice: 4 Campuses took its Tourism from 8 to 16 on turn 153, and 6 took it from 20 to 32
on turn 233. CIVVIS kept the best prize of each kind. 🟡 For the Space Station this rests on
the library alone.

**A live board remembers them.** The host shows a competition for one more turn after its
end. `mirror::competition_prizes` finds that row in the log, with everybody's score, and
the board has the World Games' Tourism and the Station's Production and speed from then
on. The bands that decide who is paid what agree with the medals the host shows for every
member in all 373 competitions that ended in 300 logged games.

### Regular ballots in tournament games

Gathering Storm requires a direction, target and at least one vote on each
regular resolution before advancing (`WorldCongressPopup.lua`,
`CanMoveToNextPhase`). In `gene_screen` each major participates even
when Diplomatic Victory is disabled. A player pursuing a different
explicit goal uses its usual choice policy and casts one free vote.
Adaptive and Diplomatic players keep their spending policies, including
players who switch to Diplomacy during the game.

A player can run out of replans before its orders reach Congress. Before
ending the turn it checks for missing regular votes and casts only the
free ones, using a fresh view with rivals' ballots hidden. Emergency
eligibility, live games and single-objective evaluations are unchanged.

### The target, with the number that was missing

The ladder's stolen-lane census now reports the turn each lane landed on, and
that changes what "close the diplomatic lane" means:

| stolen lane | n | earliest | median | latest |
|---|---:|---:|---:|---:|
| **diplomatic** | **49** | **202** | **234** | 247 |
| culture | 27 | 145 | 221 | 245 |
| religious | 5 | 75 | 170 | 233 |

⚠ **A rival's diplomatic victory has never landed before turn 202.** It is a
photo finish against the 250-turn limit, so the lane's whole budget is roughly
the Modern era to turn 240 — and a native game producing no diplomatic victory
*before* turn 200 is not evidence of anything. Only games that run to the limit
can show it, which is also why a small sample cannot: this measurement needs
games near 250 turns, not more games of any length.

⚠ The count in earlier notes was **41**; it is 49 as the ladder has grown. A
count with no window beside it is what four iterations of work on this lane were
aimed at.

### The census, and why the default stayed off until 2026-12-24

**Every game holds them now.** Civilization VI has no game without its World
Congress competitions and Aid Requests, and the rules it ships outrank the
stability of recorded numbers. The rest of this section is the older census and
the argument it was used for. Its votes, lockouts and members were not the
shipped ones either ("Aid Requests are voted on", below).

`soak` took a `--native-competitions` switch, as `simulate` did,
so the rule could be priced instead of argued about. Both arms run the standard
screen's own shape — 6 majors, 74×46 continents, nine city-states, Online
speed, 250 turns — **on the same seeds**, so every pair of rows is one world
played with and without the rule:

```
civvis soak --games N --start-seed 41000 --players 6 --width 74 --height 46 \
  --city-states 9 --map continents --speed online --turns 250 [--native-competitions]
```

**n = 150 paired seeds per arm** (41000–41149), 300 games.

| ending | off | on |
|---|---:|---:|
| score | 57 (38.0%) | 61 (40.7%) |
| religious | 58 (38.7%) | 62 (41.3%) |
| culture | 15 (10.0%) | 17 (11.3%) |
| science | 17 (11.3%) | 10 (6.7%) |
| diplomatic | 3 (2.0%) | 0 (0.0%) |

The diplomatic share is **3/150 off (95% Wilson 0.7–5.7%)**
against **0/150 on (0.0–2.5%)**. Those intervals overlap
almost completely: at this sample the census cannot distinguish the two arms on
endings at all, and it is not a null result dressed up — it is a sample size.

The Diplomatic Victory Points themselves resolve much better, because every game
reports one number rather than a rare event. `soak` now prints `DVP best=N/20`,
the highest total any major reached:

| | median | mean | max | reached 20 |
|---|---:|---:|---:|---:|
| off | 13 | 11.6 | 21 | 3/150 |
| on | 13 | 12.0 | 19 | 0/150 |

Paired, the rule is worth **+0.35 Diplomatic Victory Points to the leading
empire per game** (95% CI +0.05 to +0.64, n=150 paired seeds). The effect
is real and it is small, and the reason is arithmetic rather than a defect. A
competition pays **one** empire, and a 250-turn Online game reaches the Modern
era around turn 150 and the Information era at the end, so it can seat perhaps
three or four congress competitions before the clock; the four or five points
those pay are shared among six empires, and the leader keeps a fraction of them.

⚠ **The framing this section carried was wrong, and the census is what corrects
it.** "A native empire has no route to 20" is not what a native game does. Off,
the leading empire finishes on a median of **13** of the 20 a Diplomatic
victory needs, and 3 of 150 games crossed the line without any competition at
all — the congress resolution at ±2 from the Modern era does most of that work.
The lane is not unreachable; it is short by about a third, and seven competitions
close a small fraction of that gap rather than the whole of it.

**So the flag shipped off, with the census recorded.** Turning it on would move
every native number this repository has recorded — the frozen rating anchor, the
gene ledger's columns, every screen filed against them — and it would buy a third
of a Diplomatic Victory Point for the leader and no measurable change in what
ends a game. That was judged not to be the trade a protocol event is for.

### The content sources are not the problem

It is starved of *reach*. `docs/eval/2026-08-18-the-wonders-the-chosen-victory-actually-needs.md`
records **31 of 32** diplomatic games finishing no qualifying wonder: Mahabodhi
needs a founded religion, a Holy Site and a Temple beside a forest tile; the
Statue of Liberty needs a Harbor and Civil Engineering. The two sources that
need no such chain are Future-era and worth one point each. That leaves the
congress, at ±2 from the Modern era, as very nearly the whole of a 20-point
victory — which is why the lane completes about twice in a hundred games.

## What a Research Alliance needs (2026-12-24)

**Civil Service on both sides, like every other Alliance.** The engine asked for
Scientific Theory on both sides as well. The shipped game does not: in
`DiplomaticActions`, all five `DIPLOACTION_ALLIANCE_*` rows have `CIVIC_CIVIL_SERVICE`
as `InitiatorPrereqCivic` and `TargetPrereqCivic`, and no row has an
`InitiatorPrereqTech` or `TargetPrereqTech` (Gathering Storm, read from the game's
own database). The gate looks like the Research Agreement of the base game, which
the expansions replaced; no such action is in the table.

`research_agreements` is gone from `data/tree_effects.json`, and with it the wait
for Scientific Theory in `research-alliance-first`.

## What a Research Alliance pays (2026-12-25)

The rows hold a 30 for the second level and a 10 for the third. What the numbers do is
in the installed `GameCore_XP2.dll`.

| Rule | Shipped | CIVVIS before |
|---|---|---|
| When the second level shares a Eureka | 30 turns (20 on Online) after the alliance was signed or renewed (`58f6c8`). It runs that long, so the Eureka comes once, on its last turn, if level 2 is reached by then | on turns 20, 40, 60 of the game |
| Which technology | of those the ally knows or has a Eureka for, and we have neither of: the last in the order of the `Technologies` rows, those marked `Critical` before all others, and never Future Tech (`a3d0e8`) | the oldest and cheapest |
| What the Eureka is worth | what any Eureka is, so the whole technology for Babylon (`a3b250`) | it was marked, and paid nothing |
| The third level's 10% | of one's own Science, added to the percentages of city-states and Great People (`a391dc`, "+10% Science") | a tenth of the ally's cities' Science |
| The Cultural Alliance's 10% | a tenth of the ally's cities' Culture, turned into a percentage of our finished total and added to the other percentages (`8ddeb4`), so with 30% from Antananarivo it is worth 1/1.3 of itself | the tenth, whole |

Refining and Buttress are rows of Gathering Storm, behind all of the older game's, so
they are shared before anything that is not `Critical`. `Critical` are Rocketry, Nuclear
Fission, Lasers, Stealth Technology, Nuclear Fusion and the Future era's seven.

In the newest 330 games six Research Alliances of level 2 were seen on their last turn.
Two gave us a Eureka on it, Rocketry and Nanotechnology; on the other 81 turns at level 2
three came. The other four gave nothing, and the logs do not say what those allies knew.
No alliance in them reached the third level, so its percentage rests on the library alone.

The Tourism share of a Cultural Alliance (`925a28`) is 20% of the ally's cities' Tourism.
CIVVIS multiplied it by the percentages toward each rival; it is added whole after them
("Tourism, city by city").

## An ally's Trade Route pays both ends alike (2026-12-25)

`Expansion1_Alliances.xml` gives the city a route is sent to half of what its sender
gets: 1 Science or Culture or Faith against 2, and 2 Gold against 4. The host pays both
ends the same. In the newest 240 games, the "Incoming Trade Routes" line of our cities,
divided by the routes from allies of that kind:

| Alliance | Row for the far end | Logged for each route | City-turns | Games |
|---|---:|---:|---:|---:|
| Research | 1 | 2 | 375 of 378 | 15 |
| Cultural | 1 | 2 | 125 of 125 | 4 |
| Economic | 2 | 4 | 175 of 195 | 9 |
| Religious | 1 | not seen | | |

Of the other 20 readings of Gold, 19 are Pest's, where Marco Polo adds exactly 2 for each
foreign route, and one is not explained. The other 3 of Science are from the turn the
alliance was signed, before it paid. Our own routes gained 2 or 4 when an alliance began
and lost it when it ended, as their rows say.

`GameCore_XP2.dll` shows why. A route keeps one list of additions for each end
(`+0x28`, `+0x48`), and an alliance fills both from its rows. The sum for the far city
(`b5e33c`) then calls the reader of the sender's list (`b74394`), as the sum for the
sender does (`b5ccc4`). So a Religious Alliance pays 2 Faith at both ends too, which
rests on the library alone.

A Betrayal Emergency adds its 2 Production to a route between two members the same way.
CIVVIS paid only the sender, and now pays the city it goes to as well.

## What a city is paid for the routes that reach it (2026-12-25)

**The percents are those of the city's own owner.** `adf63c` multiplies what a route
brings the far city by its owner's International percent and by the far end's half of
Letters of Marque. The sender's sum (`adf1cc`) has the two as well, one after the other,
so a Portuguese route abroad under that card keeps three quarters and not all, as we had
it. Portugal's cities get half as much again from what arrives, and Tokugawa's a quarter
less. CIVVIS applied neither, and took Letters of Marque from the sender. In the 45
commonest readings of 103 games as Portugal, a research ally's route brought 3 Science in
all 403 city-turns and a cultural ally's 3 Culture in all 58. Zhang Qian's 2 Gold were 3
there and 1.5 at Tokugawa's Nagano. Reyna's 3 Gold stand on a line of their own, "Foreign
Routes Passing Through", and no percent touches them.

**Reyna's 3 Gold are for every foreign route that crosses her city** (2026-12-25), as her
text says: "passing through the city". When a route starts, `b59834` adds one to
`m_iNumForeignRoutesPassingThrough` of each City Center on its way that is not its owner's,
the last one too, and takes it off when it ends. CIVVIS counted the routes that end there.
In the newest 260 games of 80 turns or more, an established Reyna's line was never below 3
for each foreign route to her city in 3,464 city-turns, and in 362 of them it was above, as
at Cherson, which no route reached. Here it goes by the way each Trader walks
(`foreign_routes_through`). Two things differ. A city that changes hands under a route is
counted anew, where the host keeps its old count. And a mirrored board knows the ways of no
rival's Traders, so there it still counts the routes that end in the city.

**Poundmaker's Gold is for his own cities.** `a4e4b4` asks the owner of the city a route
reaches. CIVVIS asked who sent it, so his routes paid foreign cities and foreign routes did
not pay his. The Gold, against the Camps and Pastures times the routes, in 24 of his games:

| Routes to the city | City-turns with a Camp or Pasture | The product exactly | The product, and 2 or 4 a foreign route |
|---|---:|---:|---:|
| only from home | 1,609 | 1,609 | |
| foreign too | 1,577 | 1,374 | 203 |

The 2 are Zhang Qian's or Marco Polo's and the 4 an economic ally's.

**A pillaged Camp counts, and a far one does not.** 212 of those city-turns had a pillaged
one, and it paid in all of them. 62 had one more than 3 tiles from the city, where no
citizen works, and it never did. The other rows that count a city's tiles by terrain are
the same: when Mali's cities gained or lost a Desert tile beyond 3, 29 times, their routes'
Gold stayed, and so did the Food of the Inca's when they gained such a Mountain, 3 times.
Feitorias follow the Camps' row, from the library alone.

**The University of Sankoré** pays its city 2 Science for each foreign route and none for
its owner's: that row, `SANKORE_TRADE_DOMESTIC_SCIENCE`, is the sender's. CIVVIS paid its
city for both. Of 194 readings in 5 cities, 138 had only routes from home and showed none,
and the other 56 had 2 for each foreign route.

## A bonus for each district is for the specialty districts that work (2026-12-25)

Three rows share `EFFECT_ADJUST_CITY_YIELD_PER_DISTRICT`: Pen, Brush, and Voice in a Golden
Age (1 Culture), Moksha (2 Faith) and Digital Democracy (2 Culture). The host's yield panel
says "from having 3 districts". In the newest 450 games of 60 turns or more, that number
was, for a city whose districts were the same the turn before:

| The number is | City-turns |
|---|---:|
| the specialty districts, the pillaged left out | 11,929 of 12,060 |
| of these, with an Aqueduct, Bath, Canal, Mbanza, Neighborhood or Spaceport beside them | 2,287 |
| the same, where a specialty district is pillaged | 478 of 478 |

The other 131 fit the rows as well: an Aerodrome counts, as its `RequiresPopulation` says (35),
and a Thành does not (96).

CIVVIS had Moksha right. Pen, Brush, and Voice paid for every district but the City Center,
so a city with an Aqueduct had 1 Culture too many, and Digital Democracy paid for pillaged
districts. The three now ask `working_specialty_districts`.

## Online Space Race production

The installed Gathering Storm database sets `GameSpeeds.CostMultiplier` to
50 for Online. The Earth Satellite costs 900 at Standard and 450 at
Online. A Spaceport by itself gives no additional production. CIVVIS used
to add another 100% to every Spaceport project to estimate late-game
production missing from its city model. The other speeds kept that estimate
until 2026-12-24; no shipped row supports it at any speed.

`Projects.SpaceRace` selects the four launches and both
laser stations. Pingala's Space Initiative and Integrated Space Cell can
add 30% and 15% respectively to those six projects. Train Astronauts has
`SpaceRace = 0` and can still benefit from general project bonuses. An
earned 100% effect such as `GREATPERSON_SPACE_RACE_PRODUCTION_RATE_LARGE`
requires the relevant Great Person. The native model's coverage of Great
People is a separate limitation.

On ledger `7d682d80`, a held-out comparison reconstructed 4,946 production
increments from 307 games using the simulator's own city yields. Removing
the estimate reduced the mean absolute error from 46.86 to 27.41
Production, weighting each game equally. The paired 95% interval for the
change was −24.17 to −14.73. Error on 6,427 displayed completion estimates
from 319 games fell from 2.36 to 1.19 turns. These measurements compare
predictions on recorded states. They do not measure win rates.

## The difficulty ladder, table by table (2026-08-23)

The ladder is this project's only **absolute** yardstick. Elo between our own
bots says one is better than another; "beats Emperor" says what a Civ player
means by it. That makes `data/difficulties.json` load-bearing in a way no other
catalogue is, and it had never been audited row by row against the shipped
data — `tools/civ6_fidelity.py` projects units, buildings, terrain and the
trees, and **does not touch difficulty at all**. The audit below is by hand
against `DebugGameplay.sqlite`, and it is complete: every table in that
database with a cell whose text begins `DIFFICULTY_`.

| shipped source | what it says | CIVVIS |
|---|---|---|
| `HIGH_DIFFICULTY_{SCIENCE,CULTURE,FAITH}_SCALING` | `LinearScaleFromDefaultHandicap` +8/rung; real games pay one rung more than the row reads from Prince up | `ai_yield_pct` 8/16/24/32/40, Prince to Deity ✅ since 2026-12-24 ([readings](fidelity/native-difficulty-yields-2026-12-24.json)); one rung low before |
| `HIGH_DIFFICULTY_{PRODUCTION,GOLD}_SCALING` | +20/rung, likewise | `ai_yield_pct` 20/40/60/80/100 ✅ since 2026-12-24 |
| `HIGH_DIFFICULTY_COMBAT_SCALING` | base −1, +1/rung in XML; native previews +1 to +4 | `ai_combat_strength` 1/2/3/4 ✅ logged |
| `HIGH_DIFFICULTY_UNIT_XP_SCALING` | +10% per step from Prince inclusive | `ai_xp_pct` 10/20/30/40/50 [measured in combat](fidelity/native-difficulty-xp-2026-12-25.json) |
| `HIGH_DIFFICULTY_FREE_{TECH,CIVIC}_BOOSTS` | base game only: both expansions delete the `TraitModifiers` rows (`DLC/Expansion2/Data/Expansion1_Leaders.xml:136-137`) | none ✅ since 2026-12-23; `ai_era_boosts` was 1/2/3/4 before |
| `LOW_DIFFICULTY_COMBAT_SCALING` | −1/rung below Prince | `human_combat_strength` 1/2/3 ⚠ see below |
| `LOW_DIFFICULTY_UNIT_XP_SCALING` | −15/rung | `human_xp_pct` 15/30/45 ⚠ |
| `BARBARIAN_CAMP_GOLD_SCALING` | −5/rung | `human_camp_gold` 5/10/15 ⚠ below Prince; −5 to −20 from King to Deity ✅ logged |
| `MajorStartingUnits` (25 gated rows) | Warriors +1/rung from King, Builders +0.5, Settlers +0.5 from Emperor | `ai_bonus_units` ✅ exact, truncation and all; since 2026-12-24 the Builders and Settlers come [with the cities](#extra-settlers-and-builders-come-with-the-cities-2026-12-24) |
| `BonusMinorStartingUnits` (8 gated rows) | 2 Warriors, +1/rung from Emperor | ✅ exact, but **in code**, not in the ladder |
| `BarbarianAttackForces` (12 gated rows) | three bands, split at Chieftain/Warlord and Emperor/Immortal | `barb_force_scale`, `barb_spawn_scale` — bands exact, sizes approximated |
| `StartingBuildings` (1 gated row) | city-states get Ancient Walls from Immortal | **was the gap; now `starting_buildings`** |
| `TypeProperties` (24 rows) | `DARK_AGE_CITIES_LOST_PLAYER`, `DARK_AGE_CITIES_LOST_AI`, `FREE_CITY_INFLUENCE` | rows of the Dramatic Ages mode, not of the game |
| `{LOW,HIGH}_DIFFICULTY_HUMAN_MARTIAL_LAW` | +7 / −3 Martial Law Loyalty | `human_garrison_loyalty` 7/7 below Warlord; −3 from Emperor up ✅ logged |
| `STANDARD_DIPLOMACY_RANDOM` | `DifficultyOffset` −1/rung | **not carried** |
| `AiLists`, `TreeData` (2 rows) | one AI list from Warlord, one behaviour-tree node from Immortal | **not carried**, and both are DLL-side AI plumbing |
| `Difficulties` | eight rows, `DifficultyType` and a name — **nothing else** | the ladder's shape ✅ |

Native combat previews establish **+1, +2, +3 and +4** from King to Deity, one more at each than the literal scaled-row projection. Deity's captured text and totals are in [the first readback](fidelity/native-deity-combat-2026-11-05.json); the [second](fidelity/native-difficulty-combat-2026-12-23.json) has every reading of 51 games from Prince (+0) to Deity, 3,687 of them, with no exception at any rung. The projector applies the calibration only to these five rungs and the unchanged source-row form. Its generic raw XML calculation remains visible, and no new waiver is added.

### The gap that was open: city-states behind walls

The whole of `StartingBuildings` is 24 rows and **exactly one carries a
`MinDifficulty`**:

    BUILDING_WALLS | ERA_ANCIENT | DISTRICT_CITY_CENTER | MinorOnly=1 | DIFFICULTY_IMMORTAL

Every city-state on Immortal and Deity opens behind completed Ancient Walls.
`DifficultySpec` had no starting-buildings field at all, so the ladder could
not say so; the engine granted them anyway, from a rung number written into
`Game::new_with` in #10 and pinned by
`city_state_starting_defenses_follow_difficulty` ever since. **The behaviour
was right and the transcription was missing**, which is the failure mode this
document exists to catch: an audit reading `difficulties.json` concludes the
walls are absent, and an audit reading the engine concludes they are present.
`DifficultySpec::starting_buildings` now carries the row, `validate` checks the
building exists, and `each_rung_grants_the_starting_buildings_the_shipped_table_gates_on_it`
pins all eight rungs against the shipped table.

⚠ **Note which way this one runs.** Every other field on the rung hands its
bonus to the AI *major* seats. This one hardens the *minor* seats — the ones a
challenger takes a city off. A ladder missing it is not harder than the game,
it is **easier**, and it flatters every result measured on a high rung. That is
the direction nobody looks in.

⚠ **The other 23 rows are not a difficulty rule and must not be transcribed as
one.** They are `MinorOnly = 0` with no `MinDifficulty`, keyed on `Era` from
Medieval up: a **start-era** rule. See "Games that open in a later era".

### Games that open in a later era (2026-12-26)

The tournament lobby starts in the Ancient era. The other start eras of our lobby
gave an era's research, its Gold, Faith and Diplomatic Victory points, and
upgraded the Ancient era's Settler and Warrior. The shipped `StartEras` table and
the rows of each era give much more, and `src/game/start_era.rs` now has all of
it, as the installed library reads it (`9b3758`, `327850`, `9b52b4`):

| What | Rule |
|---|---|
| Units | `MajorStartingUnits` of the era. Those marked `OnDistrictCreated` come one of each kind with each new city. A computer player's extra soldiers are the era's own kind, 1 at King and 1 more a level |
| City-states | `BonusMinorStartingUnits`, with extra soldiers from Emperor up |
| Boosts | `StartingBoostedTechnologies` and `StartingBoostedCivics` of the era, for everybody |
| A player's first city | The `Capital` columns: Citizens, Housing, Amenities. City-states have them too |
| Every later city | The `OtherCities` columns, all game long |
| Buildings | `StartingBuildings` of the era and all before it, complete the moment their district is. The City Center's go up when the city is founded. The civilization's own building stands in for the one named |
| Prices | `ProductionRate` off buildings, Wonders and projects, `DistrictProductionRate` off districts, after the game speed and in 256ths. A Factory of 330 is 262 in an Industrial game. A district costs at least 1, which is its price from a Modern start on |
| Growth | `GrowthRate` percent on every city |
| City Strength | `StartingMeleeStrength` and `StartingRangedStrength` count as the strongest units ever trained |
| Land | `Tiles` more for every new city of a civilization |

A game that opens in the Future era uses the Information era's row, the last the
shipped table has. Arenas and battlefields
deal their own armies and have none of this. Where a unit beside the start stands
is measured for the Ancient Warriors only. `FirstTurnCivicChange` and
`IgnoreGoodyHutTurn` of the same table are not modelled.

**No religion from an Industrial start on (2026-12-29).** `ObsoleteReligion` is true for
the Industrial, Modern, Atomic and Information rows. The library then never puts a Great
Prophet on offer (`5f5c78`, which picks the next person of a class, returns nobody for
Prophets), so `Game::max_religions` is 0 in such a game. No Prophet came before either,
as their eras had passed, but every player went on racing for one: a computer player
assigned the Religious Victory kept that plan to the end. It now takes Science on its
second turn (`religion-lane-hands-over`), and Great Prophet points are paid as Faith from
the start. In 160 simulated games with the same maps and rivals that player won 17
instead of 4.

### What the ladder does not carry

Three shipped difficulty values have no counterpart in CIVVIS. All three are rows of
the Dramatic Ages mode (`Byzantium_Gaul_DramaticAges_MODE.xml`), so a game without that
mode, and any tournament game, has none of them:

| rule | Settler → Deity |
|---|---|
| `TypeProperties.FREE_CITY_INFLUENCE` | 1, 2, 2.5, 3, 3.5, 4, 4.5, 5 |
| `TypeProperties.DARK_AGE_CITIES_LOST_PLAYER` | 5, 10, 15, 20, 25, 30, 35, 40 |
| `TypeProperties.DARK_AGE_CITIES_LOST_AI` | 30, 30, 25, 20, 15, 15, 10, 10 |

The two Martial Law rows were on this list until 2026-12-24. A military unit in
a city its owner occupies is worth `IDENTITY_PER_TURN_FROM_MARTIAL_LAW`, 8
Loyalty a turn; a person gets 7 more below Warlord and 3 less from Emperor up
(`human_garrison_loyalty`, read by `extra_martial_law`). The live log shows the
second. CIVVIS's own seat is the person there, and between two readings of one
turn in which a military unit entered or left a captured city, the city's
Loyalty a turn changed by:

| the game's difficulty | games with a captured city | 8 | 10 | 5 | 7 |
|---|---|---|---|---|---|
| Prince, King | 29 | 53 | 20 | 2 | 2 |
| Emperor, Immortal, Deity | 37 | 1 | 0 | 19 | 5 |

10 and 7 are the same two amounts with a garrison policy's 2 on top. Most other
changes are of 0, because a city its old owner has ceded is no longer occupied.
No logged game below Prince holds a captured city, so +7 follows the row alone,
and Warlord is read as the row says it, outside the gate (see below).

**The live board now learns both (2026-12-28).** It was never told that a city is
occupied, so in the games replayed onto it the garrison's bonus was missing: beside the
host's Loyalty a turn it stood 8 short in 91 readings and 5 short in 65. In 54 more, in four
cities, it lacked the 20 of an Emergency fought over the city
(`EMERGENCY_PREVENT_FREE_CITY_BUFF`), 43 times with the garrison's bonus on top. The control mod now sends whose
the city was before the war that took it (`City:IsOccupied`,
`City:GetOwnerBeforeOccupation`) and the name of the city each Emergency is about.

This section used to ask for them to be wired in, `FREE_CITY_INFLUENCE` first. That would
have been a wrong rule: the library multiplies a Free City's pressure on a major's city by
that row (`2d8340`), and where there is no row, by 0. See "Who gets a city whose Loyalty is
gone".

A fourth, `STANDARD_DIPLOMACY_RANDOM`'s `DifficultyOffset` of −1 per rung, is AI
diplomacy jitter and is listed for completeness rather than as a target.

### ⚠ One ambiguity the database cannot settle: Warlord

The human-side handicaps are gated by `PLAYER_IS_LOW_DIFFICULTY_HUMAN`, which
is `REQUIREMENT_PLAYER_IS_HUMAN` **and** `REQUIRES_LOW_DIFFICULTY` —
`REQUIREMENT_PLAYER_HANDICAP_AT_OR_ABOVE`, `Handicap = DIFFICULTY_WARLORD`,
**`Inverse = 1`**. Read as a strict negation that is "below Warlord", so
Settler and Chieftain only, and CIVVIS's Warlord row (+1 Combat Strength, +15%
experience, +5 camp Gold) is a rung too far. Read as "at or below", it is
exactly right.

The AI side is no help: its gate is `Handicap = DIFFICULTY_PRINCE`,
`Inverse = 0`, and the linear scale is **zero** at Prince, so a loose gate
there costs nothing and says nothing about the tight one. The `LinearScale`
does produce +1 at Warlord, which a strict reading would compute and discard.

**Nothing is changed on this.** Which reading the DLL uses is not in the
database, and the wiki table that agrees with CIVVIS is exactly the secondary
source this document opens by distrusting. It is recorded so the next person
does not re-derive it, and it is answerable from one observed game: play a
Warlord seat and look at a Warrior's Combat Strength.

## Where the install is

`python3 tools/civ6_fidelity.py` takes no arguments: `tools/civ6_env.py` is the
one place that knows where Civilization VI lives, and every Civ VI tool asks
it. Override with `--civ6`, `$CIV6_INSTALL` or `$CIV6_DIR`, naming either the
install root or the assets directory inside the macOS app bundle.

⚠ Until 2026-08-19 this audit carried its own list of four candidate installs
and every one of them began `C:\` or `D:\`. This fleet runs on macOS, where
the gameplay database is not at the install root at all — it is inside the
signed bundle at `Civ6.app/Contents/Assets`. So the audit that checks we are
modelling Gathering Storm rather than some other ruleset answered "install not
found" on every machine that could have run it, and `tools/civ6_modifiers.py`,
which imports the same resolver, answered the same. Neither was broken; neither
had ever been asked a question it could answer. `civ6_env.ASSETS_SUBPATH` was
already documented as "the path the fidelity audit wants" and nothing had wired
it up.

That gap has a cost on the record: #2049 read the compiled cache directly to
get around this, bypassing the ruleset refusal, and shipped Vanilla belief
values as Gathering Storm. #2050 retracted them the next day.

## Babylon: a Eureka is the technology (2026-12-23)

`TRAIT_CIVILIZATION_BABYLON` adjusts the technology boost by 100 and every
city's Science by -50%. Until now `data/civs.json` paid Babylon an invented +1
Science a city, and nothing else.

A Eureka completes its technology on the spot (`Game::learn_from_eureka`), and
it does not wait for the prerequisites. That is what the host does: over 67
logged runs a rival Babylon gained 101 technologies, 32 of them with a
prerequisite still unknown (Computers on turn 93, Electricity on 109, in
`civvis-20261222T113401Z-cont1`), against 8 of 880 for every other rival.
Inspirations stay ordinary, and Science already spent on the technology goes to
the next one.

Hammurabi's `TRAIT_LEADER_HAMMURABI` is `Game::first_district_gift`: the first
district of each specialty brings the cheapest building it can hold now; the
Government Plaza and every other kind bring an Envoy.

Two readings are the shipped text's and not yet seen on the host: that spent
Science carries over, and that a Eureka from a hut, a spy or a Great Scientist
is worth the whole technology like any other.
## Six leaders' own district adjacency (2026-12-23)

`MODIFIER_PLAYER_CITIES_*_ADJACENCY` rows on six civilizations' traits, with the
ordinary rules `ExcludedAdjacencies` takes away from them. We modelled Gaul's
only, so the other six were sited and paid by the ordinary rules.

| Civilization | Districts | Pays | In place of |
|---|---|---|---|
| Japan | Campus, Holy Site, Commercial Hub, Harbor, Theater Square, Industrial Zone | 1 a district beside it | the ordinary 1/2 |
| Poland | Holy Site | 1 a district beside it | the ordinary 1/2 |
| Brazil | Campus, Holy Site, Commercial Hub, Theater Square | 1 a rainforest | the Campus's 1/2 |
| Netherlands | Campus, Theater Square, Industrial Zone | 2 on a river | |
| Khmer | Holy Site | 2 on a river | |
| Indonesia | Campus, Holy Site, Theater Square, Industrial Zone | 1 for two coast tiles | |

Fitted on the live logs, district by district, as what the host paid less what
the model expected. All 26 of Tokugawa's districts in
`civvis-t12-20261222T202908Z` fit a whole point in place of the half, and none
fits a whole point beside it. Every Khmer Holy Site on a river was paid exactly
2 more (doubled under a card), and no dry one was.

One table, `src/game/adjacency/leaders.rs`, serves the yields, the
site calculator and the settling scan. Theodora's Farms are beside it, since "What
a pillaged neighbour is worth to a district"; Ludwig's Wonders and the Food that
Khmer Holy Sites mirror from their Faith are in `leader_yields.rs`.

## What a pillaged neighbour is worth to a district (2026-12-25)

The host adds up a district's adjacency twice, with two pieces of code. The
ordinary rows (`Adjacency_YieldChanges`) leave a pillaged neighbour out. The rows
an ability brings (`MODIFIER_PLAYER_CITIES_*_ADJACENCY`) never ask. We left out
pillaged districts everywhere and pillaged improvements nowhere.

| Row | A pillaged neighbour | In the live logs | We had |
|---|---|---|---|
| Ordinary, an improvement: a Mine, Quarry or Lumber Mill beside an Industrial Zone, a Quarry beside an Oppidum, a Farm or Plantation beside an Observatory | pays nothing | 420 games, Industrial Zones where it makes a difference: 112 readings without it, 15 with it, 53 fit neither | it paid |
| Ordinary, a district | pays nothing | settled before, on Rome | the same |
| Ordinary, the City Center after a nuclear strike | pays nothing while it is in ruins (2026-12-27) | 330 games: a Harbor beside its own was paid without it in all 38 readings; beside a whole one it was paid for it in 24,317 of 24,962 | it paid |
| Japan's and Jadwiga's whole point a district | pays | Kraków's Holy Site beside its City Center and a pillaged Campus and Commercial Hub was paid 3, before the Campus was repaired and after. In Japan's games 39 of 46 changes of a neighbour moved nothing, and 6 of the other 7 were an Aqueduct or a Harbor, which have ordinary rows by name | nothing |
| Ludwig's 2 Culture to a Wonder for a district | pays | 189 of 195 readings in 62 games | nothing |
| Gaul's point for two Mines | pays | 17 of 19 changes that would have moved a district moved nothing | the same |
| Theodora's Faith for a Farm | pays | all 31 Hippodromes with a pillaged Farm beside them | no such row |

**Theodora's Farms** pay a Holy Site or a Hippodrome 1 Faith each: 219 of 231
readings of Hippodromes with a Farm beside them. The Holy Site's is adjacency, so
Scripture doubles it and she is paid it again as Culture. The Hippodrome's is
neither.

🟡 The settling scan, which weighs land for a city not yet founded, still leaves a
pillaged district out for Japan and Poland. No yield is read from it.

## A boost comes the moment it is earned (2026-12-26)

CIVVIS looked for boosts once a turn, as it began. The game hears of each kill,
improvement, purchase and meeting as it happens, and if the boost pays for the rest of
what is under study, that is finished at once and what it opens can be ordered in the
same turn (item 8 of issue #10766: meeting the first rival can finish Writing).

- Of 43 first meetings on our own turn that brought Writing's Eureka, it was there in the
  same reading in 28 and by the next reading of that turn in 11.
- In 200 games boosts that an action earns came within our turn as well as at its start:
  for improvements 599 against 516, for kills 122 against 185.
- In 400 games 274 boosts came within our turn to a study at least 60% paid, and 261 of
  them finished it there. Of 313 to a study less than 60% paid, 53 did; why was not looked
  into.

Now every action that can earn a boost is followed by a look for one, and so is the end of
the turn's own processing: a building finished as the turn begins counts in that turn, and
its boost can finish a study too. A study that Science left over pays in full still waits
for the turn to end here; whether the game does that was not looked into. A computer
player chooses its next study when its next turn begins, and what it earns until then is
kept for it.

**A city-state that has fallen was met all the same** (item 9). Political Philosophy asks
for three met. In 10 logged games it was boosted with three ever met and two left, and in
none was it held back.

## When a Mine brings a Eureka (2026-12-25)

Two kinds of Eureka ask for an improvement on a resource, and the host judges them
at different times. The engine looked every turn at what stood on what, hidden
deposits included.

| Kind | Asks for | In the live logs |
|---|---|---|
| `HAVE_X_IMPROVEMENTS` with `RequiresResource`: Irrigation, Masonry, the Wheel, Horseback Riding, Celestial Navigation | the improvement **built** on a resource then in sight | A Mine or Farm whose deposit was found later never brought it: nine games of nine. Two went on to build another on bare ground, which did not either. Two built one on a resource they could see, and had it by the next turn. |
| `IMPROVE_SPECIFIC_RESOURCE`: Iron Working, Rifling, Plastics, Nanotechnology, Corporate Libertarianism | the improvement on that resource, once it is in sight | Finding Iron under a Mine brought Iron Working's Eureka at once in 12 games of 12, and Aluminum Nanotechnology's in 8 of 9. |

`Player::resource_builds` counts the first kind as they go up. A board rebuilt from a
live game has not seen that. It takes what stands on a visible resource for built
there, one short of any Eureka the host has not given. Not measured: whether an
improvement that comes with a captured city counts. It does not here.

**A Wonder of some era.** `HAVE_WONDER_PAST_X_ERA` counts eras from 1, so Buttress's 2 is
"a Classical era or later wonder" and Flight's 5 "an Industrial era or later" one, as
their texts say. CIVVIS counted from 0 and asked for a Medieval and a Modern Wonder. In
300 logged games the first Classical Wonder brought Buttress its Eureka on the turn it was
finished 11 times and the first Industrial one Flight's 11 times; none failed to.

### What a boost counts (2026-12-26)

Every trigger of `Boosts` was read against its handler in the installed library, and the
logged games were asked where the two of ours and the host's differed.

| Trigger | The host counts | CIVVIS counted | In the logged games |
|---|---|---|---|
| `OWN_X_UNITS_OF_TYPE` | the player's **own version** of the unit: Pítati for Nubia's Archers, Redcoats for Victoria's Line Infantry | the plain unit alone, so those civilizations never had the boost | 67 of 69 boosts came on the turn the last own unit did. The other two were Biremes, and Shipbuilding was learned that same turn. |
| `HAVE_X_BUILDINGS`, `CONSTRUCT_BUILDING`, `HAVE_BUILDING_MOUNTAIN` | the own version of the building: a Sukiennice is a Market | the plain building alone | 41 of 42, and the last was learned that turn |
| `KILL_WITH` | a kill by the unit, by its own version, in attack or in defence. **A city or Encampment it brings to 0 counts too.** | the plain unit's kills of units | own versions 13 of 13; 6 of 6 cities taken by a Knight or Musketman with no other kill that turn brought it, and none of 88 blows that left the city standing did |
| `KILL_SPECIFIC_UNIT` | a Fighter or its own version, the P-51 | the plain Fighter | library alone |
| `HAVE_GOVERNMENT_TIER`: Castles, Computers, Near Future Governance | a government of **that tier** adopted: 2, 3 and 4. `NumItems`, the 6 and 8 slots of the text, is never read. | policy slots, those of the Alhambra and the Forbidden City included | Of 15 times the slots came first, none brought the boost within a turn; 7 waited for the government. |
| `HAVE_X_CORPS` | land units that are Corps now, neither Armies nor Fleets | anything in a formation | library alone |
| `NUM_IMPROVED_TILES`: Craftsmanship | improvements that stand unpillaged on own land | improvements ever built | 100 of 110 boosts came with 3 or 4 of them standing, and a game with 3 built and 1 of them pillaged had none. The other 10 had fewer; villages give Inspirations too. |
| `IMPROVE_SPECIFIC_RESOURCE`: Plastics | an Oil Well | an Offshore Oil Rig as well | 3 of 3 games whose first oil came from a rig had no boost for it, one of them for 52 turns |

`HAVE_X_ARMIES` adds up Armies and Armadas, as here. The host judges a trigger when
something happens (a unit appears, a building is finished) and CIVVIS at the start of a turn.

## A district beside a district counts by its own name (2026-12-26)

`Adjacency_YieldChanges.AdjacentDistrict` names one district, and the library compares
it with the neighbour's exact type (`73e06c`). A civilization's own version of a
district counts only where a row names that one too. Nearly every pair has such a row:
the Commercial Hub's names the Cothon and the Royal Navy Dockyard, the Industrial
Zone's the Bath. Two have not:

| District | Counts at 2 Production or Culture | Not |
|---|---|---|
| Hansa | the Commercial Hub, Aqueduct, Canal and Dam | the Suguba, the Bath |
| Acropolis | the Entertainment Complex and Water Park | the Street Carnival, Hippodrome, Copacabana |

CIVVIS paid for the family. It takes a city that changed hands, or a neighbour's
district, to meet either case, so no log shows one.

## A deposit nobody has found pays nothing beside it (2026-12-25)

An Industrial Zone is paid for the strategic resources beside it, a Harbor for the
sea resources, a Hansa for every resource. The host asks for each as the zone's owner
sees it (`GameCore_XP2.dll`, arm64 `73e06c`), and leaves out `RESOURCECLASS_ARTIFACT`
though it is in sight. The engine counted whatever lay in the ground: Coal paid an
Industrial Zone from the day it stood, and Antiquity Sites paid a Hansa.

| In the live logs | Turns read | The district's own line |
|---|---|---|
| An Industrial Zone beside a deposit, the turn before its technology and the turn after, nothing else beside it changed | 42 | up by 1 on 22, by 2 on 18 (a card doubles it), unchanged on 2 |
| A Harbor when a Shipwreck comes in sight beside it | 20 | unchanged on all 20 |

The same question is now asked for a Fishery's Food from sea resources, for a plot a
settler prices, and for **Ethiopia's routes abroad**, half a Faith for each resource of
the origin: the trait has a row each for Bonus, Luxury and Strategic resources and none
for artifacts. Of 5,104 turns on which a city of Menelik's held one deposit he had no
technology for, its routes left it out on 4,561.

## The Great Person roster

`data/great_people.json` holds **202 of Gathering Storm's 212 individuals**
(190 before #9409, 188 before #9249, 181 before #8810, 150 before #8788, 65 before #2377, 29 before #2142). The shape of the subset matters more than
its size: until 2026-08-19 it held 29 and **stopped at the Atomic era**, with
26 (class, era) slots empty that the shipped game fills. Because
`Game::unused_great_person_faith` correctly models
`GetFaithFromUnusedGreatPeoplePoints`, a class with nobody left to recruit pays
its points out as Faith — so an empty late-game slot did not read as missing
content, it read as an empire that had chosen Faith. Measured over eight
6-player 200-turn games, **26.6% of all non-prophet Great Person points** were
being converted that way, seven of eight classes running dry, writers by median
turn 106; at 65 the same measurement reported 5.4%.

Every class is now **complete** but Gran Colombia's own. Every Writer (29),
Artist (23), Musician (18) and Prophet (16) was there first, because their
whole shipped effect is the Great Works they create, and CIVVIS already
creates Great Works — the per-individual work count comes from the `GreatWorks`
table, which is why Dimitrie Cantemir and Scott Joplin carry three works where
every other Musician carries two.

`every_great_person_class_is_recruitable_to_the_information_era` pins the
invariant: no class may have a hole between its first era and the Information
era. Prophet is exempt, and is the one class that must be — Civilization VI
stops offering Prophets once the map's religions are claimed.

### What decides whether an individual can be added

⚠ Class, era, cost and charges come from `GreatPersonIndividuals` and `Eras`
and **are** audited — the audit reports 0 divergent fields.
Effects are **not** audited, and the rule that governs them is:

> An individual is added when at least one of their shipped effects maps onto
> an effect key `Game::named_great_person_effect` already prices, at the
> magnitude the game ships. An individual whose shipped effects CIVVIS can
> express **none** of is left out, because a Great Person that grants nothing
> is worse than absent — they consume the recruitment slot their class would
> otherwise advance past.

Depth is worth more than per-individual completeness *because* of the Faith
conversion above: an individual who delivers half their kit still keeps the
class earning Great People, while a missing one turns the whole class's output
into Faith. Where only part of a kit is modelled, the missing part is a row in
the triage table below.

### Four Merchants with a luxury of their own

Read against the game's loaded database on 2026-12-24 (#9249):

| Individual | Shipped rows | Before |
| --- | --- | --- |
| John Spilsbury | `GREATPERSON_GRANT_TOYS`: 1 copy of Toys | not on the roster |
| Levi Strauss | `GREATPERSON_GRANT_JEANS`: 2 copies of Jeans | 960 Gold, which no row pays |
| Helena Rubinstein | `GREATPERSON_GRANT_COSMETICS`: 2 copies of Cosmetics | not on the roster |
| Estée Lauder | `GREATPERSON_GRANT_PERFUME`: 2 copies of Perfume | 1,320 Gold, which no row pays |

`EFFECT_SINGLE_CITY_GRANT_RESOURCE_IN_CITY` puts the copies in one city, so
they are `CityKeepsakes`: they are there until the city changes hands, can be
traded, and serve the empire like a connected luxury. `Resources.Happiness` is 6 for Perfume, as for
Cinnamon and Cloves, and 4 for the other three.

### How a Great Scientist picks Eurekas

The simulator reads `boost_targets` in `data/great_people.json`. Each named
technology uses one of the Scientist's `tech_boosts` even when the player has
already learned or boosted that technology. The remaining draws sample
unlearned, unboosted technologies without replacement within the inclusive
era window. An exhausted window ends the draw. Older rulesets without
`boost_targets` keep their unrestricted draws.

The Gathering Storm actions in `GreatPersonIndividualActionModifiers` and
`ModifierArguments` give these targets.

| Scientist | Named Eurekas | Random draws |
| --- | --- | --- |
| Aryabhata | — | 3 Classical–Medieval |
| Euclid | Mathematics | 1 Medieval |
| Zhang Heng | Celestial Navigation, Engineering, Mathematics | — |
| Abu al-Qasim al-Zahrawi | — | 1 Medieval–Renaissance |
| Omar Khayyam | — | 2 Medieval–Renaissance and 1 Inspiration in those eras |
| Émilie du Châtelet | — | 3 Renaissance–Industrial |
| Dmitri Mendeleev | Chemistry | 1 Industrial |
| James Young | — (and shows Oil without Refining) | 2 Industrial–Modern |
| Alan Turing | Computers | 1 Modern |
| Erwin Schrödinger | — | 3 Atomic–Information |

Zhang Heng's three modifiers set `GrantTechIfBoosted`. Each previously
boosted target completes outright, including current research. Firaxis
chooses the actual draws in live games. The simulator models eligibility
and counts using its own random stream.

### The Great Library hears of a rival's Scientist

The Wonder has two rows. `GREAT_LIBRARY_ANCIENT_CLASSICAL_TECH_BOOSTS` boosts
the first two eras when it is built. `GREATLIBRARY_BOOST_SCIENTIST`
(`Expansion1_Buildings_Major.xml:80`; `EFFECT_GRANT_BOOST_WITH_GREAT_PERSON`,
class Scientist, `TechBoost` 1, `OtherPlayers` 1) gives its holder a random
Eureka each time another player recruits a Great Scientist, and was missing
until 2026-12-24 (`src/game/great_people/great_library.rs`). It follows the
Wonder, so whoever takes the city takes the news with it. On a live board the
host pays it.

The row names no era, and until 2026-12-25 the simulator drew from every
technology still to be learned and boosted. The game draws from the earliest era
with one left, as for a village. `RandCalls.csv` logs each such draw with the
length of its list and no player. In 12 recordings there are 87 from turn 60 on,
82 of them on the turn of a Great Scientist or the next. No list is longer than 8,
and in one game they run 6, 4, 3, 2, 1, 2, 1, 5, 3, 2, one Scientist after another.

### Two Information Era merchants grant Tourism

Jamsetji Tata adds 10 Tourism per Campus. Masaru Ibuka adds 10 per
Industrial Zone. Their permanent district modifiers follow the owner's
completed districts, including unique replacements and later acquisitions.
The requirement checks district type, so a pillaged site still contributes.
The Tourism lens credits each district tile before empire percentages apply.

Both draw after Estée Lauder in the headless roster. Immediate retirement
requires an active district of the corresponding family. In a mirrored game
the host supplies the offer and its requirements. Recruiting a physical unit
there leaves the reward for the host to apply on activation.

### Three Great People increase Space Race production

Robert Goddard retires at an active Industrial Zone, grants the Rocketry
Eureka and adds 20% production toward Space Race projects. Stephanie Kwolek
and Wernher von Braun retire at an active Spaceport and add 100% each.
They can retire before a city starts its first project. Each charge adds
its percentage across the empire. A second Engineer charge can add the
production modifier again. The Rocketry Eureka can be earned only once.

`Projects.SpaceRace` covers the four launches and both laser stations.
Train Astronauts shares their district and earns none of this bonus.
In a mirrored game the host handles activation after physical recruitment.

### What stays with one city

Some people change the city, or the district, they retire in until it changes
hands ("A city starts afresh with each owner"). The
`keeps` of their `gifts` say what, `City::keepsakes` holds the sum, and each
reading below adds it.

| Person | Leaves | Where |
| --- | --- | --- |
| Nikola Tesla | +2 Production and 3 tiles more reach for each regional building | an Industrial Zone |
| Joseph Paxton | +1 Amenity and 3 tiles more reach for each regional building | an Entertainment Complex |
| Jane Drew | 4 Housing, 3 Amenities | a city |
| John A. Roebling | 2 Housing, 1 Amenity, twice | a city each time |
| Alvar Aalto, Charles Correa | 1 and 2 Appeal on every tile the city owns | a city |
| Bi Sheng, Ada Lovelace | one specialty district beyond the population limit | a city |
| Æthelflæd, Simón Bolívar, Sudirman | 2, 4 and 6 Loyalty a turn | a city |
| Togo Heihachiro | 6 Loyalty a turn | a city with a Harbor |
| Hildegard of Bingen | her Holy Site pays its Faith adjacency in Science too | the city with the best Holy Site |

Tesla and Roebling had paid 750 and 1,000 Production toward a Wonder, and Togo
had made an Armada. No shipped row does either.

**Tesla on the host.** He retired in Addis Ababa on turn 146 of
`civvis-t12-20261222T123730Z-cont1`. On turn 147 every Factory line read 8, not
6, and three more cities had one. The Coal Power Plant, which has no regional
yield of its own, paid his 2 to each city in reach that had none. Addis Ababa's
own went from 2 to 4. Axum's stayed at 3 and Mekele's at 4: a city with a plant
takes the better of the two, not both. Two other games show the same.

**Paxton and Lovelace on the host.** The turn after Paxton retired on turn 165
of `civvis-t12-20261222T101856Z`, the five cities his Zoo and Stadium already
reached had exactly 2 more Amenities from entertainment, and five farther ones
had 5 or 6 more. Lovelace took Nagara Jayasri's `district_capacity` from 5 to 6
on turn 146 of `civvis-t12-20261222T183345Z`.

A simulated empire sends them to the city shortest of the gift: the least loyal,
the one with the least Housing to spare, the one whose district slots are full,
or the district with the most cities in reach. On a live board the `gp` row's
tile says which city it was. A resumed game writes a new log, so the board also
reads the logs of the runs it goes on from, up to the turn it took them up.

### ⚠ Gathering Storm deletes two individuals and then re-adds them

`Expansion2_RemoveData.xml` carries
`<Delete GreatPersonIndividualType="GREAT_PERSON_INDIVIDUAL_TOGO_HEIHACHIRO"/>`
and the same for `SUDIRMAN`, together with 25 `<Delete>` rows against
`GreatPersonIndividualActionModifiers`. Read on its own that says CIVVIS should
**drop** `togo_heihachiro`, which it has shipped correctly for months.

It does not. The expansion's `.modinfo` loads `Expansion2_RemoveData.xml` at
`Priority="1"` — before its own default-priority files — and Gathering Storm
re-ships Rise and Fall's `Expansion1_GreatPeople_Admirals.xml` and
`Expansion1_GreatPeople_Generals.xml` inside `DLC/Expansion2/Data`. Those
copies re-declare both rows *after* the delete, with
`ActionNameTextOverride="LOC_GREATPERSON_ACTION_NAME_RETIRE"` and a rewritten
active modifier. Delete-then-replace is how the expansion **rebalances** a
person, not how it retires one. `tools/civ6_fidelity.py` already applies
`RemoveData` first for exactly this reason, which is why its report is the
authority here and a hand-read of the delete list is not.

The full audit also includes the content packs in `CONTENT_PACKS`.
Gran Colombia's ten `comandante_general` individuals are the largest
block; Trung Trac, Tupac Amaru, Hanno the Navigator, Zhou Daguan, Dimitrie
Cantemir and Scott Joplin are among the rest. Auditing against base +
expansions alone would misclassify people supplied by the packs.

### What a person hands over, and the speed of the game (2026-12-23)

Of the people on offer in 60 logged games, the roster did not know 55% of the
Engineers, 50% of the Generals, 44% of the Admirals, 29% of the Merchants and
19% of the Scientists. #8788 adds 31 of them. `gifts` on a row names what an
amount cannot: a unit (the owner's own version, with its first promotion where
`Experience` is -1), buildings, and the district the person retires in. The code is `src/game/great_people/gifts.rs`; what lasts is in
`LASTING_EFFECTS`.

Eleven people already here gave a stand-in and now give what they ship:

| person | gave | gives |
|---|---|---|
| Jakob Fugger | 240 Gold | 200 Gold (and his 2 Envoys, as before) |
| Adam Smith | 420 Gold | 500 Gold, 1 Governor title |
| Melitta Bentz | a Trade Route | and 25% more Tourism over Trade Routes |
| Joan of Arc | a promotion | a Relic |
| John Monash | an Army | a promotion |
| Dwight Eisenhower | an Army | 5% Production toward military units, in the cities the empire has at that moment |
| Douglas MacArthur | 1 Oil a turn | and a Tank |
| Ahmad Shah Massoud | an Army | a Modern AT |
| Chester Nimitz | an Armada | a Submarine, 1 Oil a turn, 20% toward naval raiders |
| Clancy Fernando | an Armada | a naval promotion |
| Carl Sagan | 4 Science a Research Lab | 3,000 Production into a Space Race project |

**One-time grants follow the game's speed.** Their rows are marked
`ScaleByGameSpeed`, and the logs are all Online, which halves them: Adam
Smith's and John Jacob Astor's 500 Gold paid 250, Piero de' Bardi's 200 paid
100, and Imhotep's 175 took Angkor Wat from 152 to 306 with 67 of the city's
own. The simulator paid the full amount at every speed.

`KeepOverflow` is 0 on every Production row, and Sergei Korolev and Carl Sagan
lose what the project does not need. A Wonder Engineer keeps it: both charges
fire at once here, where a player would carry the second to another Wonder.

Simplified: Galileo and Janaki Ammal stand on the best tile their owner has
seen; an Admiral's ship needs a Harbor; Hanno's ship is the newest naval melee
unit its owner can train.

### What ten people left out (2026-12-26)

Every row of every Great Person was laid beside its entry here. Ten left
something out:

| person | row | here now |
|---|---|---|
| Ibn Fadlan | `GREATPERSON_CITY_STATE_TRADE_FAITH`, 2 | 2 Faith on each Trade Route his owner sends to a city-state |
| James Young | `GREATPERSON_REVEAL_OIL` | his owner sees Oil without Refining |
| Hanno the Navigator | `HANNO_FREE_UNIT_MOVEMENT_BUFF`, 2 | his ship has 2 more Movement |
| Timur, Himerios | `*_BONUS_EXPERIENCE`, 25 | the unit promoted earns 25% more experience from then on |
| Laskarina Bouboulina | the same, 50 | 50% more |
| John Monash | the same, 75 | 75% more |
| Sergey Gorshkov, Vijaya Wimalaratne | the same, 100 | twice as much |
| Clancy Fernando | the same, 200 | three times as much |

**In the logs** (games without the `rhai` mods, which change Ibn Fadlan's
amount): routes to city-states paid no Faith on 274 of 277 readings before Ibn
Fadlan was used, and at least 2 on all 4,893 after; routes to other
civilizations did not change. Hanno's Caravels had 7 and 8 Movement where the
seat's other Caravels had 5 and 6.

**Oil** rests on the library. `IsResourceVisible` answers true for a resource
whose technology and civic the player has, and for one a separate list names;
only `EFFECT_GRANT_FREE_RESOURCE_VISIBILITY` writes that list, and only James
Young's row has the effect. The live mod asked for Refining as well as the
game's own answer, after a game of August 2026 showed seven Oil plots without
it, so no log since could show him at work. For Oil it now takes the game's
answer. The board still hides Oil from a seat with neither him nor Refining.

🟡 The experience is the rows' own. In 400 logged games the ships these Admirals
promoted fought too seldom afterwards to measure it.

### What a Great Person costs ahead of the era (2026-12-24)

The live seat exports each class's offer with its price, so the price can be
read on the turn a new person replaces the last one. In 240 live Online games
without the `rhai-5` mod (2026-12-11 to 2026-12-24), counting an offer only when
no era turned between the two frames:

| The person against the world era | Offers | Price |
|---|---|---|
| own era or older | 9,164 | the era's `GreatPersonBaseCost`, halved Online |
| ahead, world in the Ancient era | 31 | the same bare price |
| ahead, any later world era | 906 | × (1 + 0.3 n)^n for n eras ahead, then down to a multiple of 5 |
| a Prophet, ahead or not | 221 | the bare price |

No offer disagrees. The opening offers fit the second row: in all 213 games
whose first turns are logged the nine of them stood at the bare price, the
Medieval Engineer at 60 and the Industrial Musician at 210.

The engine differed in three ways, all since the market was first written:

- It charged the surcharge in the Ancient era. A game opened with its Engineer
  at 153 points Online instead of 60, and its Scientist, General, Admiral and
  Merchant at 39 instead of 30.
- Writers, Artists and Musicians never paid it. All 107 live offers of theirs
  ahead of a later world era did.
- It kept the price whole instead of rounding down to a multiple of 5 (78 for 75).

The rounding comes after the speed: a Medieval person in a Classical world asks
75 Online, half of 156 rounded down, and not half of 155. Every log is Online, so
that other speeds round to 5 as well is taken, not measured.

An offer keeps its price while the eras turn, as here. The one thing that moved
a standing price, 81 times, was a cut of exactly a fifth: somebody passed on the
person, which the game's text says costs points that "apply as a discount" for
everyone else (next section).

### Passing on a Great Person (2026-12-27)

The game asks a person at the board who has earned a Great Person: "You
have earned a Great Person, and need to choose whether to accept them or pass on
them", and the turn does not end before the answer. Here every seat recruited as its
turn began, a person's too, and nobody could pass. Read in the installed library
(`5f6c38` passes, `5f5394` says who may, `5f5094` who can still have somebody), and
held against the 265 passes of our own seat in 124 logged games:

| | Library | Logged |
|---|---|---|
| Who may pass | whoever has the points and the claim | |
| What it costs | a fifth of the price, rounded down | 265 of 265 |
| The price for the others | falls by as much | 159 of the 159 still on offer in the next frame |
| May the passer have them later | no, neither for points nor by patronage | no patronage price in 3,448 later frames, all with enough points |
| Who comes next | the most points of those with enough; a computer's seat recruits at once | another person was on offer in the next frame in the other 106 |
| Nobody left who could have them | the person goes and another is drawn | |

- The computer's seats recruit as before, and never pass.
- A person's seat is asked: Recruit or Pass, under Empire ▸ Great People, and End Turn
  says so. A turn ended without an answer recruits, as a forced end of turn does in
  the live game.
- The next in line has the first claim until their own turn ends. Nobody else may
  recruit or patronize that Great Person before.
- 🟡 Here a person is recruited only when they can be put to use. One who cannot be is
  not asked about, and may still be passed on.
- Our own computer player does not pass in a simulated game. In a live one it does
  (`stranded-scientist-passes-the-claim`).

### The 10 remaining individuals

All ten are the **`comandante_general` class**, Gran Colombia's unique Great
General: Jose Antonio Paez, Antonio Jose de Sucre, Gregor MacGregor, Santiago
Marino, Mariano Montilla, Antonio Narino, Francisco de Paula Santander, Manuel
Piar, Jose Felix Ribas and Rafael Urdaneta. Nobody recruits them, so they are not
in the roster: Gran Colombia is given one at each new era
(`src/game/comandantes.rs`; "What Kupe, Bolívar and Laurier were never given").

The other twelve joined on 2026-12-24, each with its whole shipped action. What
the table's database says, and what we do:

| individual | what the action does |
|---|---|
| Ibn Khaldun (sci) | 2 Housing and 1 Amenity for good in a city with a Campus; +2% of the five yields other than Food while a city is happy, +4% in ecstasy, in the cities the empire has at that moment (`RunOnce`). The host's own band was 10% before he was used and 12% after (`civvis-20261223T060358Z`, turn 83), and stayed at 10% and 20% in Phanom Rung, founded on turn 88 |
| Shah Jahan (eng) | buys what a Wonder still needs at 2 Gold a point, as far as the treasury goes |
| Mimar Sinan (eng) | every Industrial Zone finished later claims the tiles around it |
| Kenzo Tange (eng) | the districts one city has finished at that moment pay their adjacency in Tourism too, Gold and Faith at half |
| Georgy Zhukov (gen) | half again the flanking bonus for land units |
| Leif Erikson, Rajendra Chola (adm) | ships sail Ocean and see one tile farther; ships fight with 3 more |
| Boudica (gen) | the Barbarians beside her change sides |
| Marina Raskova (gen) | one more aircraft at an Aerodrome |
| Tupac Amaru (gen) | a Musketman, or the owner's own version, on every undefended district of an enemy city |
| Matthew Perry (adm) | Suzerain of a city-state, and nobody else has an Envoy left there |
| Stamford Raffles (mer) | a city-state whose Suzerain the owner is joins the empire, with 10 Loyalty a turn |

The last five act in a place the owner may not have. In the game they are
recruited all the same and stand on the map until somebody sends them there. The
four Generals and Admirals do that here too ("Generals and Admirals stand on the
map"). Raffles has no unit, so he **waits**: each of the owner's turns asks again
(`game/great_people/errands.rs`). Refusing the recruitment instead, which is
what the other conditions do, would hold up the whole class.

Six more had only part of their action until 2026-12-25. The logs are 330 games:

| individual | the missing part | in the logs |
|---|---|---|
| Abu al-Qasim al-Zahrawi (sci) | 5 more HP a turn for every wounded land unit | units that stood still healed 20, 15 or 10 before, and 20, 25, 15 or 10 after |
| Colaeus (mer), Ferdinand Magellan (adm) | one copy of the luxury they retire on, for the Capital | the turn after, that luxury's count is one higher in 16 games of 18, two higher in one and the same in one, for a reason not found |
| Raja Todar Mal (mer) | half a Gold on a domestic route for each specialty district at its destination | 66 of 70 routes gained exactly that, no route abroad gained any |
| Giovanni de' Medici (mer) | two Great Works of any kind in the Bank he builds | 29 of the 37 games that used him kept works in a Bank, never more than two: Writing, Religious, Portrait and Landscape |
| Mary Leakey (sci) | Artifacts at 300% Tourism | 8 Artifacts, Heritage Tourism in a slot and 25% on all Tourism: 60 more, so 6 each. The two add up to 400% |

Where a person may retire is a column too (`ActionRequiresCompletedDistrictType`).
Read against all of them on 2026-12-25, eight Great Merchants (de' Bardi, Ibn
Fadlan, Todar Mal, Fugger, Smith, Astor, Rockefeller and Bentz) were recruited with
no Commercial Hub; Joan of Arc came with no slot for her Relic
(`ActionRequiresPlayerRelicSlot`); and al-Zahrawi, whose row names no place, waited
for a Campus. All now follow their rows. (Magellan was given a Harbor that day, from
Rise and Fall's own copy of his row. Gathering Storm's asks for a luxury he stands
on and nothing else, and so does ours since 2026-12-26.) The five Admirals who bring
a ship ask only for open water, so a coastal city is enough and no Harbor is needed.

A person who raises a new unit needs a tile free of our own fighting units of that
person's domain (`b8d6dc`, 2026-12-26): a General is stopped by one on land and
Themistocles by a ship, not by a garrison.

Colaeus retires here on the nearest luxury his owner has seen and lacks. In the game
a player picks the tile, as one does for Magellan. 🟡 Al-Zahrawi also heals the units
beside him by 20 while he stands on the map (`MEDIC_INCREASE_HEAL_RATE`), as a Medic
does. A person here has no unit, so ours does not.

Still paid a stand-in, for want of the same surfaces: John Roebling (Housing
and Amenities), Nikola Tesla (regional range and Production), Togo Heihachiro
(Loyalty). Levi Strauss and Estee Lauder (products) were on that list until
#9249, and John Spilsbury and Helena Rubinstein in the table above.

Charles Darwin was on that list until 2026-12-24, paid a free University and +2
Science on every University. He now pays the shipped 500 Science for each
Natural Wonder tile on or beside the best tile his owner has seen, the reading
Galileo and Janaki Ammal already use. A live board no longer credits the
Universities of a seat that has used him.

### The roster is drawn by (era, id), and adding rows moves two draws

`Game::current_great_person` offers `min_by_key(|(id, spec)| (spec.era, *id))`
over everyone of that class not yet retired — lowest era first, then
**alphabetical by id**. Nothing is drawn by index or by JSON order, so the
order of the file is free; what is not free is that a new id sorting before the
incumbent in an occupied (class, era) cell takes its place.

Adding 82 rows moves exactly two first draws:

| class | was offered first | now | why |
|---|---|---|---|
| scientist | `hypatia` (classical) | `aryabhata` | `aryabhata` < `euclid` < `hypatia` < `zhang_heng`, all four Classical |
| artist | `donatello` (renaissance) | `andrey_rublev` | `andrey_rublev` < `donatello`, both Renaissance |

Every other class kept its opening pick: `bhasa` (writer), `confucius`
(prophet), `hannibal_barca` (general), `antonio_vivaldi` (musician). #8788
moved three more: `artemisia` ahead of `gaius_duilius`, `bi_sheng` of `imhotep`
and `colaeus` of `marcus_licinius_crassus`. #9409 put `boudica` ahead of
`hannibal_barca`. No ordering keeps all draws stable — a longer queue is the point of
the change — and there is no tie-break available that would preserve them
without inventing a rule Firaxis does not ship.

### What a used one leaves behind, on a live board (2026-12-22)

The host's state export names the people on offer and the ones still on the
map, so one who has been activated is in neither, and a rebuilt board had
forgotten what they gave. Nubia used Einstein on turn 109 of
`civvis-t11-20261222T205532Z`; on turn 177 the model was 4 Science short in
each city with a Research Lab, before that city's percentages. Of the 65
longest games to that day, 23 had used somebody with a lasting bonus: Hypatia
and Omar Khayyam (Libraries), Newton (Universities), Einstein,
Schrodinger and Sagan (Research Labs), Leonardo (Workshops), Rockefeller (Oil
and Trade Routes).

The control mod writes a `gp` row for every activation, so
`mirror::great_people_used` reads them from the run's log, up to the frame
being rebuilt, and `Game::set_used_great_people` sets the same counters native
recruitment adds to (`LASTING_EFFECTS`). One-time gifts (Eurekas, buildings,
Gold, envoys) are not repeated: the host's own readings already hold them.

James Watt (+2 Production on every Factory), used in 4 of those 65 games, and
the Coal of Yi Sun-sin and Franz von Hipper joined them in #8788.

The Trade Routes of Zhang Qian, Marco Polo, Ibn Fadlan, Zheng He and Melitta Bentz
joined them on 2026-12-26. In the longest game of each of the 74 leaders our own count
of routes fell behind the host's for good 50 times: 44 times on the turn one of the
five was used, once with Nariño, and 5 times as Mansa Musa entered a Golden Age. The
last two are still not remembered. A live board takes the host's number, so only the
comparison was off.

**The row says an order was given, not that it was carried out** (2026-12-26). In 400
logged games, after 2,623 of 10,022 such rows the person still stood on the map on the
next turn with every charge. 1,037 people had such a row, and 444 of them have rows in
more than one place. The board gave their bonus too early, or to a city that never had
it: Jane Drew's Housing and Amenities went to (31, 15), and she was used in Ankara. A
row counts now unless the state rows after it still show the person with as many charges
as before. She had both orders on that turn, 164. Of orders in several places on one
turn the last counts, one for each charge gone: in 700 games 41 people had two, and in
the 8 cases where the city that gained can be told it was the last one's. The first row
of a later turn settles it; one of the same turn can be written before the person goes:
of 1,880 rows of the same turn that still showed them unused, in 300 games, 495 were
wrong by the next turn.

### A city taken later gets nothing from Newton (2026-12-25)

Hypatia, Newton, Einstein, Leonardo and Watt give something to every Library,
University, Research Lab, Workshop or Factory of the player who used them. On the
host that is not every one the player will ever have:

| The city | Has the bonus | In the live logs |
|---|---|---|
| held when they were used, taken ones included | yes | Seville and Byblos, taken before Newton was used, were paid his 2 Science |
| founded later | yes | 79 cities in 24 games (Hypatia and Newton) |
| taken later | **no** | 11 cities in the Newton games, in every reading: Amphipolis' University paid 6 where the others' paid 8 |
| lost, then taken back | **no** | Natal and Chichen Itza |

The rows are `Permanent`, and the installed library applies such a modifier to a city
once. A city that changes hands is another city to the host, with another id. Cards and
Envoys use the same effect without `Permanent`, and a taken city does get those:
Military Research paid Ngazargamu 2 Science on its Renaissance Walls.

`CityKeepsakes::missed` holds what the new owner's people had given by the day a city
came to them, and is taken off their sums for that city. On a live board
`mirror::great_people_used` finds it in the log: a city whose id is not in the state row
before the activation, and that somebody else founded or that we held then under another
id, came too late.

- **Once the district is pillaged, cities founded later get nothing** (2026-12-27), not
  even after the repair. The cities that have it keep it. In 2,640 logged games 1,042
  cities were founded after Newton or Hypatia was used and came to have the building.
  Of those founded with the Campus never pillaged, 1,000 show the bonus. All 37 founded
  after a pillaging lack it, and so do two more in `civvis-t12-20261211T192042Z-cont1`,
  where the log puts Newton one tile beside his Campus. The remaining 3 cannot be read.
  `src/game/great_people/lasting.rs` keeps where each of them acted, `Game::begin_turn`
  looks for the pillaging, and a city founded later starts with the bonus missed.
- 🟡 **By the same rows, not measured:** Einstein, Leonardo and Watt.
- 🟡 **The live board does not know of a pillaging.** It reads only the turns near each use
  of a Great Person, so it still expects the bonus in those later cities.
- 🟡 **Not measured.** Whether a taken city also misses what the same kind of row gives
  the space race (Goddard, von Braun, Kwolek), Tourism (Ibuka, Tata, Leakey), Trade
  Routes (Rockefeller) and ships (Nimitz, Themistocles). Here it gets those.

### ⚠ The recruitment choosers, and the belief-chooser shape

The trap `beliefs.json` hit — an AI chooser that enumerated exactly what
existed, so extra seats got nothing — is present in this subsystem in two
places, and in neither is it currently biting:

| site | shape | status |
|---|---|---|
| `Game::legal_actions` | derives the class set from `rules.great_people` | already roster-driven |
| `AdvancedAi::advanced_great_people` (patronage) | was a 9-name array literal | **now roster-driven** |
| `great_person_housing::WATCHED_CLASSES` | 9-name array, deliberately ordered — it is the gene's tie-break order | left as an array; a test now fails if the roster gains a class it does not list |

Nothing enumerates *individuals* anywhere, which is why adding 82 of them is a
data change. Adding a **class** is not: one with points would need the
`WATCHED_CLASSES` entry, a `great_person_remedy` arm, and a
`GreatPersonClasses`-derived district for them. `comandante_general` has none
(`AvailableInTimeline` false), so it is in no such list.

## What a city puts into a build (2026-12-23)

`civvis_orders --mirror <run-dir> --audit-builds` replays a log and compares
`item_prod_mult` with two readings of each city: the work that landed in its
build from one turn to the next, over its Production, and the turns the host's
menu names for everything else it could build.

**The menu leaves bonuses out; landed work does not.** Merchant Republic's +15%
toward districts is in no menu row and landed in most of 618 district turns.
Use the menu to find a gap and landed work to settle it.

Over 60 logged games:

| | We had | The game pays |
|---|---|---|
| Ottomans, Mongolia, Macedon | +15%, +15%, +20% toward every unit | nothing; the Ottomans +50% toward siege units |
| Germany | +20% toward districts | nothing; one more district in every city |
| Phoenicia | +50% toward Settlers | nothing; Dido +50% toward districts beside a Government Plaza in the city |
| Hungary | +15% toward buildings | +50% toward districts across a river from the City Center, and their buildings |
| Japan | +100% toward three districts | that is Hojo's; Tokugawa has nothing |
| Nubia | +50% toward ranged units | +30%, land only; +20% toward districts, +40% with a Nubian Pyramid beside the City Center |
| Norway | nothing | Hardrada +50% toward naval melee units |
| Georgia, Netherlands | nothing | +50% toward walls; toward Flood Barriers |
| France, Spain, Egypt | wonders on a river (Egypt) | +20% toward Medieval to Industrial wonders; +25% toward districts off the home continent; +15% toward districts on a river |
| To Arms!, golden | +25% toward military units, +50% experience | +15%, support units too; the other numbers are the Dramatic Ages card's |
| Heartbeat of Steam, golden | nothing | +10% toward Industrial and later wonders |

The logs show the Ottoman, Mongol, Macedonian, Nubian, Norwegian, Georgian,
German and Tokugawa rows and both Dedications. Dido, Hojo, Hungary's river,
Spain, Egypt's districts, the Dutch barriers and Nubia's Pyramid are the shipped
database's word (`src/game/leader_production.rs`).

Landed work agrees in 17,780 of 23,334 city turns (16,902 before) and the menu
in 658,898 of 768,750 rows (615,997 before). Of the 109,852 rows left, 26,563
are districts that agree without Merchant Republic's 15%, and 88,715 are one
turn off. What is left of the landed work is a point of rounding, and what the
last build left over: 2,895 of the 3,241 turns with more than 1.5 Production to
spare are the first of a new build, and the overflow of the one before explains
2,282 of them. Of the 17,416 turns in the middle of a build, 333 landed that
much more than ours, harvests among them.

## What the host's combat previews say (2026-12-23)

The control mod asks the host for a preview before each strike, and the host
answers with both sides' total strength and the name and size of every modifier
in it. That scores the whole combat model, not one rule at a time:

```
civvis_orders --audit-previews < events.jsonl
```

replays a log through the live readers, prices each strike on the board as it
stood, and prints the host's totals beside ours. Over 6,603 strikes of 55
six-player games (Prince to Deity, both melee and ranged):

| | Attacker exact | total miss | Defender exact | total miss |
|---|---:|---:|---:|---:|
| Before | 3,684 (56%) | 17,674 | 2,849 (43%) | 11,673 |
| After | 5,819 (88%) | 2,444 | 5,312 (80%) | 5,913 |

What was wrong:

- **Plot requirements read the tile under attack, for the attacker too.** Ba
  Trieu's units had +10 in 82 of 82 strikes on a unit in her own woods,
  wherever they struck from, and nothing in 80 of 80 struck out of woods at
  open ground. Hills (Menelik) and city borders (Garrison Commander) agree.
- **Ranged strikes had their own, shorter list.** Garrison, Garrison Commander
  and every leader's trait were missing from them.
- **A promotion that names an opponent and no side counts on defense**: Thrust,
  Echelon, Caparison, Embolon, Zweihander and the like. Battlecry, Rout and the
  others with `PLAYER_IS_ATTACKER_REQUIREMENTS` do not. Charge does not either,
  for a unit that strikes has left its works.
- **Garrison needs a district that is not pillaged** (10 of 10).
- **Wounds print rounded, halves down**: 0 at 95 hit points, 1 at 94 and at 85.
  The blow is struck with the fraction (next section).
- **Diplomatic Visibility is between major civilizations**: named in none of
  2,292 strikes on barbarians, Free Cities and city-states.
- **An Emergency takes strength from its target's units against a member's
  units** (2, or 3 for a Betrayal) and gives its members none. Attacking and
  defending: `*_COMBAT_STRENGTH_ATTACK` and `_DEFEND` are a pair of rows with
  the sides exchanged. Previews name it on the target's attacks (780 of 784
  while one ran against us). No log can name it on the target's defense: we
  never joined one, and **the game previews our own attacks only** (none of the
  189,231 logged attacks by anyone else has one, so a bonus not named there is no
  evidence). A live board has it from `state.emergencies`
  (`src/mirror/emergencies.rs`), against us and against a rival.
- **City-states' units have nothing for the suzerain's Envoys.** The city's own
  strength still does; no preview of one names it either way.
- **The AI's bonus is 1, 2 and 3 at King, Emperor and Immortal**, not 0, 1 and
  2 (the ladder's own section has the readback).

Seven civilizations also carried a flat strength no preview named: Norway,
Persia, Georgia, Ethiopia, Japan, the Ottomans and the Mapuche. The leaders'
real traits are in `src/game/leader_combat.rs`:

| Leader | Has | Seen in the live logs |
|---|---|---|
| Ba Trieu | +10 over her own Woods, Rainforest and Marsh, +5 over others'; land units | yes |
| Lady Six Sky | +5 within 6 tiles of the Capital | yes |
| Ambiorix | +2 for each fighting unit, the enemy's too, beside a melee, anti-cavalry or ranged one | yes |
| Menelik II | +4 over Hills | yes |
| Gorgo | +1 for each Military policy slotted | yes |
| Philip II | +5 against players of another religion | yes |
| Lautaro | +10 against civilizations in a Golden Age, and Free Cities | yes |
| Hojo Tokimune | +5 over land beside the Coast and over shallow water, for land units and ships | yes (2026-12-25): 1 of 1 strike at coastal land, and none of 7 inland |
| Theodore Roosevelt (Rough Rider) | +5 over the Capital's continent | no, database only |
| Suleiman the Magnificent | +4 outside Golden Ages against civilizations outside them | no, database only |
| Nader Shah | +5 attacking a unit at full health | no, database only |
| Tomyris | +5 attacking a wounded unit | no, database only |
| Gilgamesh | +5 for his units and his ally's, striking or struck, against a unit of somebody both are at war with; once, whatever the number of allies, and never against barbarians | yes (added 2026-12-24) |

What still differs, largest first: a rival's Oligarchy and Wars of Religion
(the policies and governments of others are not always visible), Great
Generals' +5 (the engine has no aura for them), Support and Flanking counted on
units a turn-start board no longer has in place, Comandante Generals, and
rivals short of Oil or Coal.

## The cards a preview shows a rival to hold (2026-12-23)

"+4 Combat Strength from Oligarchy" was the commonest bonus missing on a rival
defender in 60 logged games, where the rival had another government. Each
leaves a policy card behind (`POLICY_GOV_OLIGARCHY`), so a Communist, a Fascist
or a Monarch can hold the +4. Wars of Religion, +4 against another religion, was
the next. The host does not show a rival's cards.

The preview of a blow names a card's bonus on the unit that would take it. What
the last preview of a rival said, `src/mirror/previewed_cards.rs` takes to hold
until the next one or the rival's next government:

| | Oligarchy's card | Wars of Religion |
|---|---:|---:|
| Previews that named it | 377 | 182 |
| The one before had said so | 333 | 163 |
| We say so and the host does not | 11 | 6 |

Past governments are no guide: one in four units of a former Oligarchy had its
bonus. No preview names either for an embarked unit, but it has both ("A unit at sea keeps
every bonus"). `Game::observed_rival_cards` keeps the
cards with the other host facts, because a planning view blanks a rival's own
deck.

**Whose religion is another.** "Civilizations following another Religion" asked
here that both sides had founded one. In the host a player's religion is the one
it founded or, if it founded none, the one most of its cities follow. All 305
previews under Philip II's trait or our own Wars of Religion agree; founded alone
gets 35 wrong and majority alone 31. None had a player with both, and different.

The host offered our own seat Monarchy's card in 6 of the 60 games, the Merchant
Republic's in 2, and Oligarchy's and Democracy's in one each. See "The card a
government leaves behind".

## The host's blow (2026-12-23)

Damage was `30·e^(Δ/25)·U(0.8, 1.2)` here, with a unit's wounds taken off its
strength in whole points. The host's is

```
(24 + one of 0..11) · 1.04^Δ, rounded, from 1 to the target's health
```

with a tenth of a point of strength off for each hit point lost, both cut to
256ths as below. Two readings of the same 60 logs say so.

**The previews** name the middle of the roll as 30, at whole strengths. Share
of 2,120 unit-on-unit previews whose damage each formula gives to the point:

| | Whole wounds | A tenth a hit point |
|---|---:|---:|
| `e^(Δ/25)` | 64% | 71% |
| `1.04^Δ` | 83% | 93% |

Almost all of the rest sit on a rounding edge. For melee's return damage the
same four are 60, 69, 72 and 90%.

**The game reckons in 256ths (2026-12-26).** Its library holds strengths as whole
256ths and cuts every product to one. `COMBAT_POWER_SCALING` 0.04 becomes 10 of 256, so

```
e^(⌊10·Δ⌋ / 256)      Δ in 256ths; ten times it cut to one
10·⌊256·lost/100⌋/256  what `lost` hit points cost, cut before it is multiplied
```

Of 13,578 previews in 500 games with a wounded unit in them this names the damage in 88%,
the fractions of the table above in 79%. Where the two differ (1,771 previews) it is right
1,459 times, the old one 133 and neither 179. Of 186 between unhurt units where they
differ below 100, it is right in all. The rest are mostly a hit point the log had not
caught up with.

Two more things follow from the same function. A defender that wounds and penalties take
**below zero** is struck as weaker than nothing, though the preview prints 0 (84 previews
against 2 for a floor at 0). And a side at **exactly 0** is not reckoned with: struck, it
takes 100, and its own blow does the least one can (2 previews, a Slinger at half health
among them). `game::strength_in_a_blow` has the first and `game::blow_scale` the second.

**The damage then dealt** gives the roll. Of 1,154 blows brought to even
strengths, each whole number from 24 to 35 came up 77 to 106 times; 36 came up
5 times, no oftener than the strays below 24. The mean blow is therefore 29.5,
not 30, and the best is 17% over the preview, not 20%.

`game::blow_scale`, `game::blow_centre` and `BLOW_LOW`/`BLOW_FACES` are the one
statement of it. Sixteen controllers and solvers had their own copy.
`--audit-previews` now compares the damage too, wherever both strengths agree
(`blows` in its summary line): 4,580 of 4,834 to
the point (95%), where the old formula had 3,244 (67%).

**A melee that would kill both sides kills one.** The side carried further past
its last hit point dies and the other stands on 1. All 12 such previews say so;
after a live melee kill the other side stood on exactly 1 in 24 fights and on
2, 3 or 5 in 9, and none of the logged melee fights killed both. Ours did
(`game::settle_melee`). A tie, never seen, goes to the defender here.

**A blow on a walled city is two rolls** (2026-12-26): one for the city, one for its walls,
after the one for the attacker (`370efc`). CIVVIS dealt both from one. Of 420 logged blows
of siege guns, whose walls' loss is the roll itself, 330 could not have been one roll.

| | The library | CIVVIS had |
|---|---|---|
| the city | its roll less what the walls hold back: the share of them still standing in 256ths, times the roll, cut; at least 1 | the roll times the share that is gone, rounded |
| the walls | 15%, 50% or all of their roll, cut, and nothing when that is below 1 | rounded, at least 1 |

At full walls the city lost exactly 1 in 1,701 of 1,764 logged blows. The walls lost
nothing in 19 of 6,664 blows of units that are no siege guns. An Encampment takes its
blows the same way.

## A ruined City Center (2026-12-23)

In 17 of the 28 logged games that passed turn 150, cities of ours went from full
health to 0 of 200 between two turns, with no attack logged: 80 cities, the
first at t140. No log names the weapon, but rivals' nuclear devices fit: a rival
was at war with us on all 66 of those turns, and the ground stayed closed for as
long as the fallout of a nuclear (10 turns) or thermonuclear (20) device lasts.
On that turn, in all 80:

- the City Center reads pillaged, and its walls are gone;
- some or all of the city's buildings are pillaged (all of them in 32);
- 70 cities lose population, the middle one about a third;
- three in four of the districts beside the city are pillaged, half of those two
  tiles out.

After it the city heals nothing. **The City Center has to be repaired**, by
ordering `DISTRICT_CITY_CENTER` again. The host lists it once the fallout is gone
(9 turns after the strike in 10 cities, 19 in 11), at 27 Production on Online,
which is the whole of `Districts.Cost` 54: nothing was ever paid towards it,
where any other pillaged district has three quarters of its price in the bank.
In 6,536 readings of a pillaged City Center building in a ruined city, the host
never offered one: the center comes first.

We were offered the repair on 392 city-turns and ordered it on none. Of the 80
cities 44 were lost and 36 were still in ruins at the end. Three things stood in
the way:

| Where | What |
|---|---|
| `mirror/cities.rs` | The board keeps a City Center on the city and not on a tile, and dropped the row that says it is pillaged |
| `Game::producible_repairs` | Looked at the city's districts only, so neither the center nor a building in it was ever offered |
| `CivvisControlAgent.lua`, `buildParams` | Asked for a plot, and the City Center has none to give (`RequiresPlacement` is 0; `ZoneDistrict` in `ProductionPanel.lua` orders it by type alone) |

**Conquest breaks center buildings too**, and those could not be repaired either,
here or in the simulator. All 4 cities we took that kept a Monument, Granary or
Water Mill had it pillaged. The host offered the repair on 180 of 182 readings,
at a quarter of the price, and three Monuments stayed broken for 39, 50 and 64
turns.

**A ruined Palace or Wonder pays nothing.** A strike pillages both, which
nothing else does. In 16 of 60 logged games a city of ours had one. The Palace
stops giving its yields, 1 Housing and 2 Amenities, though the city is still the
Capital. A Wonder's effects stop in its own city (Machu Picchu's Gold,
Stonehenge's Faith, the Colosseum's Amenity) and across the empire: Favor from
three city-states we led fell from 6 to 3 on the turn Országház was ruined.
The policy slot of one goes too, and since 2026-12-28 so does the card in it, as
when the sea takes the Wonder. Not known: a logged strike on a Wonder with a slot.
We went on counting them all. On 755 city-turns with such a ruin, the share of
yields forecast exactly:

| | Before | After |
|---|---|---|
| Gold | 19% | 54% |
| Culture | 18% | 53% |
| Faith | 56% | 89% |
| Science | 32% | 60% |
| Production | 33% | 54% |
| Food | 76% | 76% |
| Loyalty | 88% | 87% |

`City::ruined` holds them, apart from `pillaged_buildings`, whose readers look
every name up among the ordinary buildings. The host does offer a ruined Wonder
for repair, at its whole price with nothing in the bank (1,872 readings), and
never a ruined Palace (643). The board offers the Wonder's repair since 2026-12-24
("What a strike ruins, and the way back").

`City::center_pillaged` holds the ruin. The live board sets it, and so does the
simulator's own nuclear strike, with the city's health and walls at 0
(`Game::detonate`). It leaves the Palace and Wonders working. The citizens a
strike takes are in "Who a nuclear strike kills". Not known: what health
a city has the turn its center is repaired, since none ever was.

## The strength a city fights with (2026-12-23)

The district's `GetDefenseStrength` is what a city's banner prints, and what
the mod exports as `defense`. It is not what a blow on the city meets. Over 60 logged
games, 456 previews of a blow on a City Center or an Encampment list what the
host adds, and the banner of the state before leaves out three of them:

| Part | On the banner | In the blow |
|---|---|---|
| Ten less than the strongest unit its owner built, or the garrison if more | yes | yes |
| 3 a level of standing walls, 2 a district, 3 the Palace, 5 Victor, cards | yes | yes |
| "Ideal Terrain" +3 on hills, "Unfavorable Terrain" −2 on floodplains | no | yes |
| "Damaged district", up to −10 | no | yes |
| "Combat Strength bonus due to difficulty", +0 at Prince to +4 at Deity | no | yes |

Of the first blows of a turn on a city whose banner the state carried, every
unhurt city (61 of 61) met the blow at its banner, its ground and its
difficulty bonus, to the point. A hurt one was off by its wounds alone.

A live board fought against the banner. A Deity city on hills defended with 7
fewer than the host gave it, and a city down to its last health with up to 10
more. The simulator had the ground and the wounds and never gave a rival's city
the difficulty bonus, which its units had.

**The garrison counts wounded.** It is the unit's own Combat, 10 more for a
corps and 17 for an army, less a tenth of a point for each hit point lost: right
to the point on 3,887 of 4,006 city-turns of ours with one unit inside. Where
the unit was below 80 hit points and decided the figure, that is 222 of 276;
its full strength, which we used, is 6 of 276. Promotions, governments and the
difficulty bonus of the unit are not in it. A unit in an Encampment holds it the
same way ("Garrisoned Carolean", +10), and ours did not count.

Wounds are taken as the fraction and not as the whole number the preview
prints, as for a unit ("The host's blow"). Where the two differ by enough to
tell, 19 previews miss the fraction by 0.45 of a hit point and the whole number
by 0.61, which leans that way and does not settle it.

**National Identity holds the city up too (2026-12-26).** The unit that holds a City
Center or an Encampment lends it the card: half of what its health costs it in a blow,
half of what its walls cost its strike, and half of the unit's own wounds in the strength
it gives. An empty city gains nothing. This is from the library alone (`ad8bcc`, `ada5a8`,
`4e5ad4`, all reading the unit's `+0x7d0`). A Samurai's rule is kept in another place and
is not lent. CIVVIS gave the card to units in the open and to nothing else.

**City-states start at 25 (2026-12-26).** The first line of the table has a floor:
`StartEras.StartingMeleeStrength`, 20 for a civilization and 25 for a city-state
in the Ancient era, counts as the strongest unit built from the first turn. A
bare city-state so defends with 15, and 3 for the Palace. Ours started from its
Warriors' 20. It also has 1 for each Envoy (`COMBAT_STRENGTH_FROM_ENVOYS`) of the
largest delegation there, whoever sent it (library `9a9e44`); ours asked for a
Suzerain, who needs 3. In 200 games there are 3,431 banners up to turn 60 of
city-states without walls, districts or a unit in sight. 2,618 read exactly 18
and the largest delegation. None reads less; the others have something stronger
trained, or a unit inside that was not seen.

`Game::city_banner_strength` is the banner and `Game::city_strength` the blow's.
`observed_city_strength` holds banners, from the host or from a player's own
view of the board.

## Rules that hang off a unit's class tags (2026-12-24)

`TypeTags` gives each unit its classes and each ability the classes it is for.
Six rules read a neighbouring field instead, most often the promotion class, and
missed where the two part.

| Rule | Shipped rows | What was wrong |
|---|---|---|
| Faster from open ground | `ABILITY_HEAVY_CHARIOT`, 1 for `CLASS_HEAVY_CHARIOT` | The Tank and Modern Armor carry the class too |
| Stronger at home | `ABILITY_FRIENDLY_TERRITORY_RELIGIOUS`, 35 for `CLASS_INQUISITOR` | Missing |
| Taught in a training building | `ABILITY_*_TRAINED_UNIT_XP` | The Armory and the Military Academy taught recon and the Giant Death Robot, and the Barracks ranged cavalry. The Ranger (`CLASS_RANGED`), the Keshig (the Ordu's list) and the Basilikoi Paides' Hetairoi and siege units were left out |
| Sets up before it fires | `ABILITY_NO_MOVE_AND_SHOOT` for `CLASS_SIEGE_SETUP` and `CLASS_FIELD_SETUP` | The Domrey is `CLASS_SIEGE` alone and may move and fire; the Hwacha is `CLASS_FIELD_SETUP` and may not. They were the other way round |
| Detects a raider at sight | `ABILITY_SEE_HIDDEN` for `CLASS_REVEAL_STEALTH` | The Scout carries it, with the Destroyer and the raiders |
| The Venetian Arsenal's copy | `VENETIAN_ARSENAL_EXTRANAVALMELEE`, `_EXTRANAVALRANGED`, `_EXTRANAVALCARRIER` | Nothing: every raider is `CLASS_NAVAL_RANGED` as well as `CLASS_NAVAL_RAIDER`, so all ships are copied. From 2026-12-24 to 2026-12-26 we left the raiders out, having read the rows' names and not the units' tags |
| Attacks a turn | `ABILITY_EXPERT_MARKSMAN` for `CLASS_WARAKAQ` ("+1 additional attack per turn") | The Warak'aq had one attack (2026-12-26) |

**A copy is the same in every way** (`2b469c`, 2026-12-26). The game runs the end of a
unit once and once more for each copy, with the formation it was ordered in: Scythia
gets two Corps for one, where CIVVIS gave the second only to single units. What a
city is paid for training a unit is a share of the single unit's price, a Corps'
too, and is paid for each copy.

The first is confirmed by the host. In 18 logged games a Tank or Modern Armor that
began its turn on open ground never had fewer than 5 Movement (442 readings), and
on Hills it often had 4 (141 of 323). The Heavy Chariot shows the same step, 3
against 2, and the Knight and the Cuirassier none. The others follow the rows.

"Home" for the Inquisitor is its owner's land. Whether the host counts an ally's
is not known.

## Movement from where a turn starts (2026-12-24)

`live_divergence` pairs the full Movement the game reports for each of our units
that has not moved with `Game::unit_turn_moves_model`. On 24 Online games
(56,016 unit-turns) they agree for 98.6%.

| Rule | Shipped row | Live turns that had it |
|---|---|---|
| Vietnam's land units in Woods, Rainforest and Marsh, own land: 2 | `TRIEU_FRIENDLY_MOVEMENT` | 2,239 of 2,284 |
| The same elsewhere: 1 | `TRIEU_UNFRIENDLY_MOVEMENT` | 482 of 483 |
| Longship on the coast: 1 | `LONGSHIP_FASTER_COAST` | 110 of 110 |
| Phoenicia's Settlers embarked: 2 | `MEDITERRANEAN_COLONIES_EXTRA_MOVEMENT` | 26 of 26 |
| Berserker on an enemy's land: 2 | `BERSERKER_FASTER_ENEMY_TERRITORY` | 11 of 14; the other 3 are one unit under which the tile changed hands |
| Logistics in the land of a city-state we lead: 1 | `LOGISTICS_FRIENDLYTERRITORYMOVEMENTBONUS` | 1,157 of 1,323 |
| Heavy Chariot, Tank and Modern Armor in a city on Hills: 1 | `HEAVYCHARIOT_FASTER_CLEAR_TERRAIN` | 691 of 691 |

A Supply Convoy's 1 is for land units, embarked ones too
(`SUPPLY_CONVOY_MOVEMENT_REQUIREMENTS`): 11 of 110 ships beside one had it. The
row leaves out aircraft as well, but 9 of 9 beside one had it, so they keep it.

The class `CLASS_ALL_COMBAT_UNITS` has no unit in `TypeTags`, and the game gives
its abilities to every combat unit all the same: Menelik's Hills bonus is one.
Norway's free boarding (`KNARR_IGNORE_EMBARK_DISEMBARK_COST`) is another, so it
is for soldiers too.

Not in the simulator: 1 for a ship that has entered the Bermuda Triangle. The 2
that Cyrus, Chandragupta and Robert the Bruce get after declaring a war of their
kind are in "The first ten turns of a leader's war".

## What a step costs (2026-12-24)

The live board exports each unit's remaining Movement in every frame, and
`host_move` names each step. A unit that made one step between two frames of a
turn shows what the game charged for it. 130 games of 2026-12-20 to 2026-12-24
hold 120,000 such steps over land. The shipped rows predict 97.4% of them, and
most of the rest are units that spent their turn on something else (a spread, an
improvement). Four things were wrong here.

| Step | Live | Engine before |
|---|---|---|
| Across a river, open country | 3 on 6,157 of 6,158 | 3 |
| Across a river, into or out of a City Center | 1 on 1,337 of 1,347 | 3 |
| Across a river on an Ancient road | 3 on 34 of 34 | 1 |
| Into a City Center on Hills | 1 on 1,364 of 1,375 | 2 |
| Alpine, onto a wooded hill | 2 on 79 of 79 | 1 |

The river rows count a unit with all its Movement that steps onto flat, open
ground. One with 2 Movement shows only that the step took both.

- **An Ancient Road is no road over a river.** `ROUTE_ANCIENT_ROAD` has
  `SupportsBridges` 0 and every later route has 1. The engine added the river's 2
  (`MOVEMENT_RIVER_COST`) and then took the road's cost in place of the sum. From
  2026-12-24 it charged the road's 1 and the river's 2; since 2026-12-26 it
  charges the whole ground, because the shipped library looks at the bridge before
  it looks at the road (`aec2ec`). The 34 steps above went onto open ground, where
  the two agree. The one step that tells them apart took a Horseman's 4 Movement
  for Rainforest over a river, and not 3 (`civvis-t12-20261222T152134Z`, turn 88).
- **A City Center waives the crossing at its own edge**, with or without a road,
  and costs 1 on any ground (`CITY_MOVEMENT_COST`).
- **A promotion lifts one penalty.** `RANGER_IGNORE_FOREST_MOVEMENT_PENALTY` has
  `Type` `FOREST` and `ALPINE_IGNORE_HILLS_MOVEMENT_PENALTY` `HILLS`. The engine
  set the whole step to 1, which also waived a river and made a Modern road
  dearer for a promoted unit than for any other.
- **Missionary Zeal lifts the ground and not the river**
  (`MOD_IGNORE_TERRAIN_COST`, `Type` `ALL`; rivers have a modifier of their own,
  `MOD_IGNORE_CROSSING_RIVERS_COST`). This one is read off the rows: no logged
  game had the belief.

`Game::ground_cost` holds the ground's part for all three places that price a
step, so they cannot drift apart. The Settler's long-walk estimate
(`Game::step_cost`) still charges the river at a city's edge.

### Going aboard or ashore (2027-01-01)

The host first cuts the Movement a unit has left to its full Movement on the other
side, and charges the step after that. CIVVIS left out the cut for every unit that
crosses for free, so a Norwegian Builder with 6 Movement at sea was expected to
land on Woods with 2 left and build there the same turn. In the game it has none.

Recorded crossings in 140 games, each the last step of a walk over water or a
single step onto it:

| Who | Crossings | Right before | Right now |
|---|---:|---:|---:|
| Norway lands | 90 | 68 | 90 |
| Norway boards | 29 | 27 | 29 |
| Phoenicia's Settlers land | 8 | 8 | 8 |
| Phoenicia's Settlers board | 6 | 6 | 6 |

Phoenicia's Settlers are not cut: they land with the 2 extra they have at sea.
The others who cross for free (Redcoats, Indonesia's religious units, the
Amphibious promotion) have too few recorded crossings to tell, and are as before.

Not in the simulator: a bonus tied to the tile a unit leaves seems to count in the
cut. The Maori keep the 2 they have at sea when they land (77 of 84 that way, 41 of
84 as CIVVIS has it), and Vietnam's units the 2 or 1 of the Woods they board from
(63 of 63, and 57 of 63).

## What a unit brings against a city (2026-12-23)

`PreviewCombat` has 158 previews of our units attacking a rival's city in the
60 games. Our figure for the attacker was wrong in every one that named a bonus
decided by whose city it is:

| What the host names | Previews | Wrong here | After |
|---|---|---|---|
| "Intel on opponent's movements", +3 a level of Diplomatic Visibility | 40 | 40 | 1, a battleship short of Coal |
| Wars of Religion, +4 | 4 | 4 | 0 |

`matchup_bonus` had both, but takes a unit as its opponent, so a city or an
Encampment was fought without them. `matchup_bonus_against_player` is the part
that asks only for the owner, and every attack on a city or an Encampment reads
it: melee, ranged and from the air, the fight model's bases included. The
attacker's figure is the host's own in 147 of the 158, from 104. Aircraft over
a city have the bonuses the same abilities give every other unit, and over a
unit too: "Which units a Strength bonus reaches".

The Spear of Fionn's +5 is in "What Natural Wonders give the units that visit
them", and the Garde Impériale's +10 in "What unique units fight with".

## The strength a city strikes with (2026-12-23)

The host gives no preview of a city's strike, but it often previews one of our
units on the same target in the same turn, and that preview has the target's
whole defence. The damage the city then did says what it struck with. That
reads 1,193 of our own strikes in the 60 games, against the `ranged_strength`
the mod exports for the city:

| What | Read | Was here |
|---|---|---|
| Walls of the city | up to 10 points fewer as they go, see below | nothing |
| A ship as the target | +0.4 points on 142 strikes in 29 games, none missing | 17 fewer |
| Bastions | +5.1 points with the card in 214 strikes, +0.7 without, on top of the printed figure | counted once in the simulator, missing on a live board |

So a city strikes a ship as hard as a soldier.

**Bastions counts twice.** The printed figure has it already: in 250 games it rose by 5 on
693 of the 712 readings that moved as the card went in, and fell by 5 on 557 of 570 as it
came out. The blow has the other 5. The simulator gave 5 in all.

**Broken walls weaken the strike, and the city's own wounds do not.** Until 2026-12-26 this
section had it the other way round. Walls and city are hurt together, and the first
measurement looked at the city alone; an outside reader pointed it out. 8,582 strikes of ours
in 500 games, as points above or below the rule without any wounds:

| City | Its walls | Strikes | Off the rule |
|---|---|---|---|
| whole | whole | 5,781 | -0.1 |
| whole | up to a quarter gone | 1,459 | -1.1 |
| whole | a quarter to a half | 487 | -3.7 |
| whole | a half to three quarters | 173 | -5.4 |
| whole | more than that | 52 | -9.2 |
| hurt, 10% to 30% | less than half gone | 74 | -1.6 |
| hurt, 30% to 60% | less than half gone | 33 | 0.0 |

A tenth of a point goes for each hundredth of the walls. An Encampment strikes by its own.

## What a unit brings under a city's fire (2026-12-26)

The unit's side of the same shot. 9,737 shots of ours in 503 logged games, each
at a unit whose defence one of our own units had previewed that turn, are read
against what the preview names. A bonus that counts leaves the damage on the
rule; one that does not leaves its own size.

| The preview names for the target | Shots | Off the rule | So it |
|---|---|---|---|
| "+3 Intel on opponent's movements" | 3,756 | +0.1 | counts |
| Wars of Religion, +4 | 534 | +0.3 | counts |
| Crusade | 1,041 | +0.2 | counts |
| Tortoise, +10 | 106 | +0.4 | counts |
| Support, +2 and more | 306 | +2.9 | does not |
| River Defense, +5 | 150 | +5.4 | does not |
| Grape Shot, +7, for land units | 60 | +5.6 | does not |

Ours left out the first two, and with them all that `vs_bonus` and
`matchup_bonus_against_player` pay by whose the enemy is. The city has nothing
of the kind for its shot: 527 shots at a civilization that our own Intel was 3
ahead of are 0.2 under the rule, not 3 over.

**`OPPONENT_IS_DISTRICT` names no side**, and the rows that ask for that alone
pay the unit while the district shoots: Shells 10, the robot's siege cannon 30,
the Ottomans' siege units 5, Gaesatae and Hypaspists 5, De Zeven Provinciën 7,
Mariano Montilla's units 4. Ours had them for the attack only.

- A Bombard of a rival's was hit by one of our cities for 8 and 10 (turns 103 and
  108, at 100 and 60 hit points). It took Shells on turn 109 and was hit for 5
  and 5, at 65 and 26 hit points.
- The 196 shots at Giant Death Robots fall in two heaps, about 30 points apart.

The other promotions against districts (Incendiaries, Bombardment, Rolling
Barrage) ask for an attacker and stay as they were.

**An Encampment's shot is the same.** 254 of ours in 60 games sit 0.8 under the
rule: 0.5 with "+3 Intel" or more on the target (76), 0.9 without. The one row
that asks for a City Center is Emplacement's.

## Flanking and Support (2026-12-23)

Both are +2 for each fighter beside the target, with Military Tradition. In the
previews of 60 logged games:

**A river does not block Flanking.** It did here. Of 401 blows of ours with
another of our fighters beside the target, 399 count every one that is not
embarked, on whichever bank. (The other two: one with nothing, and one doubled
by a promotion.) Without the civic none of 659 had any. `flanking_bonus`, the
fight model's `melee_strengths` and `adjacent_friends` had the river; +5 River
Defense is another rule and stands.

**Barbarians and city-states have Support** once half the major civilizations
have the civic. The engine asked that of Barbarians over all majors, and a live
board knows no civics of a player it has not met, so they hardly ever had it;
city-states never did. Over the players whose civics are known the same half is
the host's answer for 337 of 367 blows on Barbarians beside another, and 38 of
45 on city-states.

Replayed on the logs, 167 strengths become the host's and 3 stop being it: 6,041
of 6,603 attackers and 5,469 defenders agree.

193 of those previews were logged after their melee had landed: both sides are
hurt more than on the board before it. They count as misses in every figure of
this kind, and are not a wrong reading of health.

## Generals and Admirals (2026-12-23)

In the host a Great General is a unit that gives +5 Combat Strength to its
owner's land units within two tiles, a Great Admiral the same to ships, and a
Comandante General (Gran Colombia) to land units of every era. The mirror left
them off the board and nothing gave the +5. In the previews of 60 logged games it
was named on our attacker 100 times and on a rival defender 252 times.

What those previews say about the rule, which is also the database's:

- A General helps units of its own era and the next (`AOE_CLASSICAL_REQUIREMENTS`
  names Classical and Medieval), by the era of the tech or civic that unlocks
  the unit. Of 232 previews with one rival General in range, 224 fit one such
  pair of eras for each of the 24 Generals.
- Two Generals are one +5. A Comandante's is another ability, so it is added to
  a General's here; no preview had both.

`src/mirror/great_commanders.rs` puts every one in sight on
`Game::great_commanders`, and `src/game/great_commanders.rs` gives the +5.
Replayed on the logs, 185 strengths that were wrong
are the host's and none that was right is wrong: 99 of the 100 attackers beside
a Comandante, and 86 of the 94 defenders.

The other 158 defenders named had a Great General or Admiral beside them. No log
says which person a rival's is, and without that not whom it helps, so they
stay 5 short. The control mod names them from now on (`rivals[].units[].great_person`),
as the unit's flag does in the game.

### Generals and Admirals stand on the map (2026-12-26)

Until this date a simulated game used a Great General or Admiral up on the turn
they were recruited, so no army there was ever led. They are units now
(`src/game/great_commanders/field.rs`), and the same list feeds the rule above.

| What | In the shipped files and the library | In the logged games |
|---|---|---|
| where they appear | `0x5f8008`: the most populous city with the district of their class; a General without one at the Capital, an Admiral without one at a coastal city | 660 of 674 people of every class were in that city |
| +1 Movement within 2 tiles | `ABILITY_GREAT_GENERAL_MOVEMENT`, `ABILITY_GREAT_ADMIRAL_MOVEMENT`, for the same units as the +5, embarked ones too | the maximum changes at once, and the Movement left never rose in 240 arrivals in the middle of a turn: so it counts for a unit that starts its turn there |
| nothing from oneself | the person's own unit is of no era | with no card, a General could move 4 on 103 of 113 turns; the other ten fit somebody else's bonus, such as a Supply Convoy's 🟡 |
| +2 with Military Organization | `MILITARYORGANIZATION_GREATGENERAL_MOVEMENT`, Generals only | nobody held the card |
| using one takes Movement | | 1,262 of 1,263 who could be used had some left |
| an enemy on their tile | `CanRetreatWhenCaptured`: they go home, as an Archaeologist does | |
| the Moment for a kill they helped | `MOMENT_UNIT_KILLED_ASSISTED_BY_GENERAL`, `_ADMIRAL`: the first for each person | |

**Retiring.** `Action::RetireGreatPerson` does their deed where they stand, and
`"retires"` in `data/great_people.json` is where that may be (the `ActionRequires`
columns of `GreatPersonIndividuals`): with a land unit or a ship that can earn a
promotion, with one that is not a Corps or a Fleet yet, on a tile without a
soldier, at a district. Recruiting asks for none of it, as in the game: only an
Admiral needs a coastal city or a Harbor to appear in.

A computer player walks them to the nearest such place and retires them
(`src/ai/commanders.rs`), which is what happened at once before. Leading an army
first is left for a gene to try.

🟡 A person with two charges (Dandara) ends the turn with the first of them. No
log has a second use to tell by.

Comandantes are units as well ("What Kupe, Bolívar and Laurier were never given").

Not modelled: handing a person on to somebody else.

## Nine leaders' own city yields (2026-12-23)

Rows on a leader's or civilization's trait that adjust what a city yields. None
was modelled. `src/game/city/leader_yields.rs` holds one row a leader; a seat
whose leader the host named gets that leader's row, any other seat the row of
the default leader in `data/civs.json`.

| Leader | Pays | Seen in the live logs |
|---|---|---|
| Lady Six Sky | +10% of all six yields within 6 tiles of the capital, -15% from 7; the capital neither | yes |
| Nzinga Mbande | +10% of all six on the capital's continent, -15% off it | yes |
| Lautaro | +5% Production and Culture in a city with a Governor, +15% if another player founded it | yes |
| Suleiman the Magnificent | +15% Science and Culture in a Golden Age | yes |
| Jayavarman VII | Holy Site Food equal to its Faith adjacency, cards included; a Faith a citizen with an Aqueduct | yes |
| Menelik II | each improved resource pays a Faith for every improved copy; on Hills, 15% of the city's Faith as Science and as Culture | yes |
| Seondeok | +3% Science and Culture for each title of the city's Governor | no, database only |
| Yongle | a Science, a Culture and 2 Gold a citizen from 10 citizens | no, database only |
| Theodora | Holy Site Culture equal to its Faith adjacency | no, database only |

`MODIFIER_PLAYER_CITIES_ADJUST_RESOURCE_YIELD_BY_COUNT` is the surprise: its
Amount is 1, and three improved Stone paid 9. The square of the count fits 2,118
of 2,234 logged city-turns of Menelik's; a Faith an improved resource fits 1,678.
Which plots count is under "Whose luxuries, and in what order".

Menelik's 15% reads the city's *finished* Faith: Harar's 8, at -10% Amenities,
paid 1.08. It joins the base of Science and of Culture, under their own
percentages.

Vietnam's buildings on Woods, Rainforest and Marsh pay 1 in every era. We paid
2 from the third era and 3 from the fifth.

## Housing and Amenities of a civilization's own (2026-12-23)

`src/game/leader_comforts.rs` holds what seven civilizations add to a city's
Housing or Amenities. None was modelled. The logs are 56 real games of December.

| Civilization | Gives | Seen in the live logs |
|---|---|---|
| Maya | no Housing from fresh water or the coast (2, or 6 with an Aqueduct), 1 Housing a Farm on top of anybody's 0.5 ([below](#every-leader-replayed-2026-12-26)), +1 Amenity for each luxury beside the City Center, improved or not and two of a kind twice (none of 5,452 logged readings with one or two unimproved ones was under their number) | yes |
| Maori, Kupe | the Palace gives +3 Housing and +1 Amenity | yes |
| Khmer, Jayavarman VII | +2 Housing from a Holy Site on a river, +1 Amenity from an Aqueduct | yes |
| India | +1 Amenity for each religion with a follower in the city | yes |
| Ottomans | +1 Amenity in a city they did not found | yes |
| Indonesia | +1 Amenity from an Entertainment Complex on the coast | no, database only |
| America, Abraham Lincoln | +2 Amenities from an Industrial Zone | no, database only |

Two rules that belong to no civilization were wrong as well:

- A Lighthouse gives a coastal city 2 Housing and not 1
  (`LIGHTHOUSE_COASTAL_CITY_HOUSING`), on top of its own 1.
- Mohenjo-Daro waters every city of its Suzerain. A mirrored board took the
  host's `IsFreshWater()` for the last word, and that answers for the plot alone:
  seven cities of two games had 5 Housing from water on plots that say false.

What the comparison found right already: the Food a citizen costs, what Housing
and happiness do to growth, the Amenities a city needs, and how luxuries are
split (each to the four neediest cities, one luxury at a time; six for Montezuma's own).

Still open: Housing of a city whose center is pillaged (61 of 5,509 city-turns),
and a coast tile that gives the host's city no Housing (9).

## Every leader replayed (2026-12-26)

The longest logged game of each of the 74 leaders, none of them with a mod that changes
rules, was rebuilt turn by turn and set beside the host's own city panels. What stayed
apart for many turns was one of these:

| Rule | In the logs | CIVVIS had |
|---|---|---|
| An upgrade asks for the difference of two **whole** Production costs at the game's speed (the installed library, `0xaf3e14`) | Horseman to Black Army (80 to 205) 125 Gold on Online in 16 of 16 quotes and 60 with Professional Army in 11 of 11; Scout to Warak'aq (30 to 165) 135 in 6 of 6. The 23,532 other quotes do not tell the two apart | 130, 65 and 140 |
| Japan's Electronics Factory leaves its 4 Culture behind when it is pillaged, and the repair adds 4 more (`ELECTRONICSFACTORY_CULTURE` is `Permanent`) | Fukuoka 4, 8, 12, then 16 after three repairs; all 9 factories ever pillaged did as told. It outlives the building: the sea took Gifu's pillaged one, and the next, in another Industrial Zone, paid 8 at once. Pillaged before Electricity, nothing is left; while pillaged, nothing is paid | always 4 |
| A Maya Farm is 1.5 Housing: 1 from Mayab beside the 0.5 of every Farm | 40 games: a city with two Farms has 3 Housing of them on 5,433 of 5,452 readings, with four 6 on 864 of 878, with a Farm and a Plantation 2 on 10,917 of 10,941 | 1 |
| The 1 Housing an improvement gains later ([the six](#improvements-that-house-more-later-2026-12-25)), and a Maya Farm's 1, count at any distance from the city that has the plot. On a city-state's land they go to the builder's Capital. An improvement's own Housing counts within 3 tiles, for the city that has the plot | 35,067 of 35,067 readings of Indonesia with a Kampung (2,471 with one farther off or abroad), 37,516 of 37,519 of the Cree with a Mekewap (740). Farms the Maya made abroad count on 669 readings; 🟡 331 with one hidden or since lost do not fit | nothing beyond 3 tiles, or abroad |
| Ludwig's Wonders pay "even if not finished", Culture and with Castles Tourism | 40 games: 3,455 of 3,697 readings with an unfinished one fit, and none fits the finished ones alone. Tourism rose on 13 of 13 turns on which one first paid | only the finished ones |
| Vilnius' 50% for each level of Alliance is cut to a whole number with what the cards add | 300 games: a Theater Square of 1 pays 1 at level 1 (57), and 2 with a card that doubles it (89) | 1.5 and 2.5 |
| A river edge between land and sea is no river | 200 games: all 26 land tiles whose only river edge faces the sea read `IsRiver` false and have no fresh water. Kabasa's Commercial Hub earned nothing from one | 2 Gold, on a live board. Our own maps have no such edge |

A city that changes hands starts over with its factory. 🟡 A live board cannot know how
often a factory was pillaged before we looked, so a rebuilt Japan pays 4. It does not
mark the ground of an unfinished Wonder either, so a rebuilt Ludwig is still paid late.

The comparison itself (`live_divergence`) forgot which cities we held when a Great
Person was used, so it gave captured cities Newton's and Einstein's Science. A live
board has always been told.

A Mosque's extra spread is `Permanent` too and does not add up: 4 after one to five
repairs. A Hangar's and an Airport's slots do (2026-12-28, 179 games with a Hangar). With
the building pillaged its slot stays: two planes at an Aerodrome with none whole, and a
third on offer in 19 of 19 menus of two cities; in one of them four planes stayed. After
four repairs in that city a fifth plane was on offer with four there, in 28 of 28 menus;
in cities that had repaired neither building 0 of 31. CIVVIS took a pillaged building's
slot away and gave it back once. 🟡 How many slots each repair adds is from the row alone:
nobody filled them.

## How far a Trade Route reaches (2026-12-24)

`src/game/trade_routes/range.rs`. The engine refused a route to a city more than
15 tiles away as the crow flies and allowed every nearer one. The game counts the
tiles the Trader walks, and lets it start the count again on the way.

| Rule | Shipped | Live games |
|---|---|---|
| By land: 15 tiles, round mountains and water | `TRADE_ROUTE_BASE_RANGE` 15 | no sailing, no finished route: all 1,018 offers within 15, 16 of 20 refusals beyond |
| By water from a shore: 30 tiles | Civilopedia TRADE_3 | past 15 tiles, all on water: offered 81 times, refused 4 |
| Land to water at a City Center or Harbor, keeping what is left; water to land with 15 at the most | Civilopedia TRADE_3: "the allowance does not carry over" | with the two rows above, 7,254 of 7,317 pairs |
| Ocean is open to a Trader without Cartography | no row | 18 offers need it, no refusal |
| Shipbuilding embarks Traders too | `Technologies.EmbarkAll` | the games without Celestial Navigation were wrong until it counted |
| A finished route leaves a Trading Post at both ends | Civilopedia TRADE_4: "to or from that city" | a later route to the city it left from found one 142 of 150 times, to our own city it went to 1,181 of 1,188 |
| A post in a city-state counts, and pays 1 Gold | `TRADING_POST_GOLD_IN_FOREIGN_CITY` 1 | seen in Bologna, Lisbon, Armagh and Preslav |
| A post on the way starts the count again, in anybody's city but an enemy's | `TRADE_ROUTE_LAND_RANGE_REFUEL` 15, `_WATER_RANGE_REFUEL` 30; Civilopedia TRADE_4 | 41,502 of 42,195 offers in 178 games, below |
| Portugal: 15 tiles more by water, Traders embark at once, routes abroad only between coastal cities or Harbors | `TRAIT_WATER_TRADE_ROUTE_RANGE`, `TRAIT_TRADER_EARLY_EMBARK`, `TRAIT_FORBID_INTERNATIONAL_LAND_ROUTES` | none logged |

An origin counts here only where the export held all its offers: it sends the 12
richest from each city.

**A post abroad counts too.** Until 2026-12-25 CIVVIS let a route refuel only in
one of its owner's cities, against Civilopedia TRADE_4: a first count had found
735 pairs the host refused past a post abroad. It left out war. Of 871 such
refusals in a wider count, 569 lay past the posts of enemies only. Every sixth
turn of the 178 games with a post abroad, 43,227 pairs:

| A post refuels in | Offered and out of range | Refused and within it |
|---|---|---|
| our own cities | 4,456 | 386 |
| and the cities of players we are at peace with | 693 | 536 |
| and an enemy's | 649 | 590 |
| the second row, with 15 tiles afloat and not 30 | 3,501 | 441 |

The Traders' own walks agree: of 390 logged walks abroad, 22 went further than
posts in our own cities allow, and none further than posts anywhere do.

**Not settled.** What stops the 536. Mountain Tunnels are the next section's.

## Traders go through Mountain Tunnels (2026-12-25)

`src/game/trade_routes/range.rs`, over the trips of `game/movement/tunnels.rs`
("Mountain Tunnels are portals"). CIVVIS Traders walked round a mountain range
whatever stood on it. In 330 live games, 71 of them with a tunnel in sight:

| A trip through a range | Shipped | Live games |
|---|---|---|
| is a way a Trader takes | `MOVEMENT_PORTAL_COST` is for units | of 272 logged first legs, a tunnel made the way cheaper for 14: 12 went through, and 3 of the other 258 |
| costs only what the tile it comes out on does | no row | those 12 of 14; were a trip 2 dearer, 6 of the 13 that went through and whose way is known had a cheaper one round |
| is one tile of the range | no row | cities offered that turn from another of ours: 98 of 108 offered in range without a tunnel, 2 of 3 in range only with one, 2 of 47 out of range |
| adds 15 to the Gold's score, on top of what the tile it comes out on does | `_SCORE_PORTAL_USE` 15 | 671 offers with a fraction of Gold and a tunnel on the way: 122 exact, 24 as if the Trader went round, 9 at the most for a score of 0, 2, 4 or 30 |

The last row's other 549 are ways this count does not find: it knows a city's
own Gold and Trading Posts only in part, and takes a range's tunnels from the
tiles in sight. The third row is thin: three
pairs of cities in two games.

A Trader asks nobody's leave on the way, so borders on a tunnel do not stop it;
nor do they elsewhere. It leaves no road inside, where a tunnel has its own.


## What a route's way adds to its Gold (2026-12-25)

`src/game/trade_routes/range.rs`. CIVVIS doubled a route's Gold from a Commercial
Hub, a Harbor and a Government Plaza when it passed the Golden Gate Bridge or the
Panama Canal, and paid nothing for any other way. The game pays a part of a
route's Gold again for every water and Railroad tile it crosses, and the two
Wonders count as such tiles, only worth more.

A route abroad gets, on top of the Gold its destination's City Center and
districts pay, that Gold x score / tiles, at the most as much again and cut to a
256th:

| Rule | Shipped | Live games |
|---|---|---|
| 2 for a water tile | `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_SCORE_WATER_TILE` 2 | on 25,679 readings of routes under way, 6,680 with a fraction: water alone gives 2,998 of them |
| 2 for a Railroad tile, none for other roads | `_SCORE_BEST_ROUTE_TILE` 2 | with Railroads 4,767; 34 of 59 games then fit throughout |
| 15 for a Canal, the Panama Canal or the Golden Gate Bridge, and for a trip through the mountains (above) | `_SCORE_PORTAL_USE` 15 and the texts, a Canal's "Trade Routes traveling through it can multiply the Gold they get" | on 940 offers past a Canal with a fraction of Gold, 54 in 16 games are exact with a Canal at 15, 13 at 0, none at 17 or 30; of 4,409 in whole Gold, 2,557 and 1,711. None logged for the two Wonders |
| At the most the same Gold again | `_MAX_RATIO` 1 | routes all on water pay 6 for a City Center's 3 |
| Both ends count as tiles, but the first adds nothing: a Railroad under the origin's City Center is not scored (`b5c0f8`, 2026-12-26) | no row | the counts above; only 4 of 3,750 logged walks leave a Railroad city, so the second half is the library's word alone |
| Gold alone, and only abroad | no row | 3,093 offers abroad with a fraction of Gold, the other yields whole in all but 14 |

**The way** is the one of the next section. On the 3,349 offers of 51 games to cities
that pay a plain 3 Gold, 1 more for each post passed abroad:

| | Offers exact | Mean miss |
|---|---|---|
| nothing for the way | 2,650 | 0.32 Gold |
| by the way of the fewest tiles | 2,866 | 0.16 Gold |
| by the way that costs least, past more posts | 2,979 | 0.12 Gold |
| the same, and of two as cheap the one of the next section | 3,018 | 0.12 Gold |

Of the 699 that pay more than 3, the way of the fewest tiles gets 282 exactly and this
one 423. With half the ground's cost, or a river or going aboard at 1, fewer fit.

**A Trader embarks at a City Center, a Harbor or a Canal**, and not from any coast
its owner holds: of 1,452 changes between land and water in logged walks, 1,415
were at one.

The part changes while a Trader is on its way, as Railroads are laid under it: of 2,969
readings with another count of such tiles than at the start, 2,843 fit the count of that
turn and 1,069 the first one. Here it is counted again as each of its owner's turns ends.

## The way a Trader goes (2026-12-25)

`cities_a_trader_reaches` in `src/game/trade_routes/range.rs`, `traders_step` in
`src/game/trade_routes.rs`. A route's turns, the tile it is plundered on, its road, the
land a Cree Trader claims and the posts it is paid for followed a straight line, and its
Gold the way of the fewest tiles. The game takes **the way that costs a walker least**:
each tile costs what its ground does, 2 for hills, woods, rainforest or marsh and 3 for
woods on hills, and 1 under a road, on water and in a city.

| Way, by the cost of a tile | Of 2,246 logged walks at home | Of 1,474 abroad |
|---|---|---|
| 1, the fewest tiles | 85.6% | 64.5% |
| its ground, or 1 under a road | **96.7%** | **86.0%** |

On half of those walks, where that rule has 96.9% and 84.0%, these changes to it fit worse:

| Change | At home | Abroad |
|---|---|---|
| hills free | 91.3% | 73.8% |
| woods free | 94.0% | 75.7% |
| a road at 0.9 | 91.9% | 75.3% |
| a Railroad at half | 96.9%, as many | 80.9% |
| 1 for crossing a river | 95.2% | 81.7% |
| 0.5 for going aboard or ashore | 94.3% | 79.3% |
| water at 0.9 or 1.1 | 93.4%, 93.7% | 77.2%, 78.7% |
| foreign land dearer by 0.1 | 96.4% | 63.8% |

**Of two ways as cheap** it takes the one with less bare land, which is land with neither a
road nor a city, then the one through more cities, then the shorter. These are the walks
that had such a choice, among the 3,439 of least cost:

| Choice, the rows above it being even | Took it | Took the opposite |
|---|---|---|
| less bare land | 1,554 | 28 |
| more cities | 330 | 16 |
| fewer tiles | 57 | 0 |
| more water and Railroads | 70 | 42 |

All three together leave 3,338 of the 3,439. The last row is not part of the rule. Trading
Posts, which came first in #9718, decide nothing once cities are counted.

**This corrects #9718**, which found that roads explain nothing and took the way of the
fewest tiles. Its test read the wrong field of the log, a tile's resource, for its road.

**The road comes with the Trader.** Of 1,846 tiles without a road when a Trader left and
seen with one later, 1,701 got it on the turn the Trader stood there and the other 145
before that. So a road is laid tile by tile, at the level its owner knows by then, over a
worse one too. The Cree's text says the same of their land: "when a Trader first moves
into them".

**A new era betters the roads at home at once.** `better_roads_for_a_new_era`. On the 194
turns when an empire of ours came to the Classical, Industrial or Modern Era and ten or
more of its roads changed:

| Worse roads in sight on that turn | Bettered |
|---|---|
| on its own land | 7,121 of 7,133 |
| on nobody's land | 8 of 675 |
| on foreign land | 95 of 2,330 |

A worse road on land that joined the empire later was better on the next turn in 5 cases of
212, and 108 never were. So it happens once, with the first technology or civic of the era.
Here nothing did it, and old roads stayed as they were until a Trader came by.

**A Military Engineer lays roads for a charge (2026-12-27).** `Route_ValidBuildUnits` names
the Engineer for all five routes, and `Routes_XP2.BuildWithUnitChargeCost` is 1 for each but
the Railroad's 0. The order (`fbe248`) lays the best route its owner knows for the tile and
nothing worse, on anybody's land, and takes all the Engineer's Movement. So it lays Railroads
alone once Steam Power is known, even without Iron and Coal, and no road over a pillaged one
as good. CIVVIS had only the Railroad, and laid a new one over a pillaged Railroad.

**Persia's better roads go by the land.** `ac95d4`, which chooses the route for Traders,
Engineers and new cities alike, asks the tile's owner for `IMPROVED_ROUTE_LEVEL` and not the
one who lays it, as the text has it: "Roads built in your territory". CIVVIS had asked the
Trader's owner. New roads in 42 games our seat played as Persia, by its own era:

| Persia's era | On its own land | On nobody's |
|---|---|---|
| Ancient | 184 Medieval, 3 Industrial, 1 Ancient | 72 Ancient, 9 Medieval |
| Classical | 241 Industrial, 1 Medieval | 160 Medieval |
| Medieval | 222 Industrial, 1 Modern | 88 Medieval, 7 Industrial, 8 Modern |

Others were an era ahead or behind where a kind is out of line. 🟡 No log shows an Engineer's
road: none of ours had the order.

Rome's new cities have their road to the Capital by the same way, if a Trade Route
reaches it.

**Not settled.** Of the 281 walks that do not cost least, 166 cost 1 more, and for 41 the
search found no way. Our map of foreign land is as old as our last sight of it, which may be
part of it. Free passage through cities would explain 93 walks more and 71 fewer, too even
to tell.


## Leaders' own trade routes (2026-12-23)

`src/game/trade_routes/leader_routes.rs` holds the `TraitModifiers` rows that
change what a route pays. The city that sends it, the city it reaches and the
AI choosing a destination read the same rule.

| Who | At home | Abroad |
| --- | --- | --- |
| Spain | 3 Gold, 2 Faith, 1 Production; three times that between continents | the same |
| Persia | 2 Gold, 1 Culture; Nader Shah's captured cities 3 Gold and 2 Faith more | |
| Ethiopia | | half a Faith for each resource of the origin its owner can see, artifacts left out |
| Portugal | | half as much again of all six |
| Cleopatra | | 4 Gold; a foreign route to her pays her 2 Gold and its sender 2 Food |
| Poundmaker | a Food for each Camp and Pasture there; any route to a city of his pays it a Gold for each | the same |
| Wilhelmina | | 2 Culture, and 2 for each foreign route to her |
| Pachacuti | a Food for each Mountain of the origin | |
| Tokugawa | 1 Culture, 1 Science, 2 Gold for each specialty district there | a quarter less of all six |
| Elizabeth | | from a city-state, 3 Gold for each specialty district of the origin |
| Peter | | a Science for every three technologies the other civilization is ahead, a Culture for every three civics, a part of three counting as three |

Checked on the routes of seven logged games of 2026-12-22, by taking the plain
rule from what the host paid:

- Philip II: Madrid on turn 78, 3 Gold, 2 Faith and 1 Production; Valencia and
  Toledo overseas, 9, 6 and 3.
- Nader Shah: Pasargadae to Mashhad, 2 Gold and 1 Culture.
- Pachacuti: Qusqu 2 Food with two Mountains, 3 with three.
- Tokugawa: every home route to a city of 3, 4 or 5 districts, one Culture, one
  Science and two Gold for each.
- Menelik: Harar 4 Faith from 8 resources, Addis Ababa 2.5 from 5. Axum, Dessie
  and Adigrat were paid for one or two more than the log shows them. We count
  every resource the city owns, one under a district too, and have not shown
  that those are the ones.
- Wilhelmina: both ends.

**Two rows beside the yields** (from the rows and the texts alone): Elizabeth has
two Trade Routes more once she has had a Great Admiral
(`ELIZABETH_TRADE_ROUTES_MODIFIER`), and a route between Cleopatra and an ally, in
either direction, earns their alliance twice the points
(`TRAIT_ALLIANCE_POINTS_FROM_TRADE`).

Cleopatra, Elizabeth, Portugal, Tokugawa abroad and Nader Shah's captured
cities are in none of these logs, so they rest on the shipped rows. Not
modelled: Wilhelmina's Loyalty from her routes at home.

Gitarja's row is with the city yields above: a City Center beside the Coast pays
2 Faith. All 53 of her logged city readings match.

## What unique units fight with (2026-12-24)

Thirty-three unique units had the numbers the game ships and nothing of their
own beside them. A Redcoat was a dearer Line Infantry. Their Combat Strength is
in `src/game/unit_abilities.rs`, one row a unit type; what is only a number is
an `effects` key in `data/units.json`.

| unit | what it has | shipped modifier |
|---|---|---|
| Khevsureti | +7 on Hills, which cost it 1 Movement | `KHEVSURETI_HILLS_BUFF`, `KHEVSURETI_IGNORE_HILLS` |
| Highlander | +5 on Hills or in Woods | `HIGHLANDER_COMBAT_BONUS_FOREST_AND_HILLS` |
| Rough Rider | +10 on Hills; a kill on its Capital's continent pays half the loser's strength in Culture | `ROUGH_RIDER_BONUS_ON_HILLS`, `ROUGH_RIDER_POST_COMBAT_CULTURE` |
| Redcoat | +10 off its Capital's continent, the sea included | `REDCOAT_FOREIGN_COMBAT` |
| Garde Impériale | +10 on it | `GARDE_CONTINENT_COMBAT` |
| Digger | +10 on coastal land and against a ship in shallow water, and +5 outside its own territory | `DIGGER_BONUS_ON_COAST`, `DIGGER_NON_DOMESTIC_BONUS` |
| Cossack | +5 against a unit in its own territory, or from beside that territory; moves after attacking | `COSSACK_LOCAL_COMBAT`, `COSSACK_MOVE_AND_ATTACK` |
| Malón Raider | +5 within 4 tiles of friendly territory | `MALON_RAIDER_TERRITORY_COMBAT_BONUS` |
| U-Boat | +10 on Ocean | `UBOAT_OCEAN_COMBAT` |
| Mountie | +5 within 2 tiles of a National Park, and 5 more if it is its own; founds two National Parks and stays a soldier | `ALL_PARK_COMBAT_BONUS`, `OWNER_PARK_COMBAT_BONUS`; `Units.ParkCharges` 2 |
| Berserker | +10 attacking, -5 under a melee blow | `UNIT_STRONG_WHEN_ATTACKING`, `UNIT_WEAK_WHEN_DEFENDING` |
| Hul'che | +5 attacking a wounded unit | `HULCHE_BONUS_VS_WOUNDED_UNITS` |
| Sabum Kibittum | +17 against light and heavy cavalry, the War Cart included | `SABUM_KIBITTUM_ANTI_CAVALRY` |
| Dromon | +10 against units | `DROMON_COMBAT_STRENGTH_AGAINST_UNITS` |
| P-51 Mustang | +5 against fighters, +50% experience | `ANTI_FIGHTER_AIRCRAFT_COMBAT_BONUS`, `MUSTANG_MORE_EXPERIENCE` |
| Hypaspist | +5 attacking a city or an Encampment, +50% Support | `HYPASPIST_SIEGE_BONUS`, `HYPASPIST_SUPPORT_BONUS` |
| De Zeven Provinciën | +7 attacking a city or an Encampment | `ZEVEN_PROVINCIEN_BONUS_VS_DEF_DISTRICTS` |
| Carolean | +3 for each point of Movement it has not used, and its share for a part of one | `CAROLEAN_UNUSED_MOVEMENT_COMBAT` |
| Conquistador | +10 with a friendly religious unit on its tile or beside it | `CONQUISTADOR_SPECIFIC_UNIT_COMBAT` |
| Huszár | +3 for each Alliance in force | `HUSZAR_ALLIES_COMBAT_BONUS` |
| Black Army | +3 for each levied unit beside it | `BLACK_ARMY_ADJACENT_LEVY` |
| Llanero | +2 for each Llanero beside it | `LLANERO_ADJACENCY_STRENGTH` |
| Jong | +5 in a formation | `JONG_BONUS_IN_FORMATION` |
| Hetairoi | +5 with a friendly Great General on the tile under attack or beside it; a free promotion | `HETAIROI_GREAT_GENERAL_COMBAT_BONUS`, `HETAIROI_FREE_PROMOTION` |
| Toa | an enemy beside it has 5 less, as beside a Varu | `TOA_NEGATIVE_COMBAT_MODIFIER` |
| Samurai | its wounds take nothing from its strength | `SAMURAI_NO_REDUCTION_DAMAGE` |
| Impi | twice the Flanking bonus, +25% experience | `IMPI_INCREASED_FLANKING_BONUS`, `IMPI_FASTER_COMBAT_XP` |
| Okihtcitaw, Nau, Janissary | a free promotion, trained or upgraded into | `OKIHTCITAW_FREE_PROMOTION`, `NAU_FREE_PROMOTION`, `CORBACI_FREE_PROMOTION` |
| Voi Chiến | moves after attacking | `VOI_CHIEN_MOVE_AND_ATTACK` |
| Mamluk | heals every turn, whatever it did | `MAMLUK_HEAL_EVERY_MOVE` |
| Mandekalu Cavalry | a kill pays the loser's strength in Gold | `MANDEKALU_POST_COMBAT_GOLD` |

How each is read:

- **The ground is the tile under attack, for the attacker too**: Hills, Woods,
  coast, Ocean, continent and territory. Parks, the border a Cossack stands
  beside and most neighbors are the unit's own tile's. "Whose tile a combat row
  asks about" has the list and how each was read.
- **An embarked unit defends with all of it**, whatever the preview says ("A unit at sea
  keeps every bonus").
- **A Carolean fights by the Movement it has before the blow**, so the strengths
  of a melee attack are read before the attack is paid for. Fortifying takes a
  unit's Movement here and not in the host: a Carolean that dug in without
  moving counts all of it. A rival's Movement is not known on a live board, and
  it is taken as full.
- **An "opponent is wounded" or "fortified" row is for attacks alone (2026-12-25).**
  The library's `OPPONENT_IS_WOUNDED` and `OPPONENT_IS_FORTIFIED` read the defender
  when the row's owner attacks and fail otherwise. The Hul'che's text says "when
  fighting a wounded opponent" and CIVVIS paid it both ways. The logs quote 100 blows
  by a Hul'che with it and none at one, because the host quotes only our attacks. The
  other opponent rows (class, domain, tag, stronger, district, religion, Barbarian)
  read whoever is across.
- **The sea is on no continent, so it is never home (2026-12-25).** The Redcoat's row
  is the home-continent test turned round, and it compares two numbers. CIVVIS gave
  nothing against a target on water. The Royal Navy Dockyard's 2 Gold abroad asks
  where its city is; CIVVIS asked about the Dockyard's own tile, which is water, and so
  never paid it.
- **Tegh is for a Nihang that is flanked (2026-12-25)**: +7 in every fight while two
  or more fighting units of other players stand beside it, at war with it or not
  (`PLOT_UNIT_FLANKED`). CIVVIS paid it for a Nihang whose own side flanked its target.
- **A unit's `Percent` adds to its promotion's**: a Hypaspist cannot take
  Square, but a unit with both would have 2.5 times the Support bonus.
- **An enemy's Varu or Toa now weakens a unit in every exchange**: against a
  city, and under a city's or an aircraft's fire. The modifier names no
  opponent. Only a fight with another unit asked before.
- **The Hetairoi's +5 needs a general on the map**. A simulated game has had
  them there since #10610.

The Conquistador's conversion of a captured city came later: "Which religion is a
player's" below. So did four abilities that are not strength (2026-12-26):

| Unit | What it is given | Shipped modifier |
|---|---|---|
| Garde Impériale, Hetairoi | 10 and 5 Great General points for each kill, a Barbarian's too, and the same at every game speed | `GARDE_GREAT_GENERAL_POINTS`, `HETAIROI_GREAT_GENERAL_POINTS` |
| Malón Raider | pillages for 1 Movement, not 3 | `MALON_RAIDER_LESS_MOVEMENT_PILLAGE` |
| Jong | what sails with it goes as far as it does, a soldier at sea too | `ESCORT_MOBILITY_SHARED_MOVEMENT` |
| Okihtcitaw, Nau, Hetairoi, Janissary | the free promotion also for a unit upgraded into one | the four `_FREE_PROMOTION` rows |

- **The points for a kill** are in the log on the turn of the kill: 10 in 21 of 21
  for the Garde and 5 in 46 of 48 for the Hetairoi, 30 of those from Barbarians.
  All of these games were on Online. The game adds the row's number as it stands
  (`GameCore_XP2.dll` 0x36bdf8), so other speeds have the same. 🟡 A kill made while
  defending goes through the same code; no log shows one.
- **A formation's Movement** is that of its slowest member, or of the member that
  shares its own if that is more (0x5518f8). 🟡 Two that share, a Jong with a
  Keshig at sea, would have the better of the two; here each keeps its own.
- **All 18 logged Naus that had been a Galley** had 15 experience and no promotion on
  the turn they appeared. What the unit had learned before counts toward it: the row
  asks for what is missing to the next level.

This page also called three abilities missing that CIVVIS had: the Redcoat's free
landing, the Berserker's 2 Movement in enemy land and the Mandekalu Cavalry's guard
over Traders. And it gave the Impi cheaper Corps and Armies, which no row does: that
discount is the Ikanda's.

## Whose tile a combat row asks about (2026-12-25)

A modifier's requirements are tested on its owner, the unit that has it, or on
its subject, and in a fight the subject is the tile under attack. Which of the
two a requirement asks is in the installed library, one test a requirement. We
had asked the tile under attack of nearly all of them.

| asks the tile under attack | asks the unit's own tile |
|---|---|
| `UNIT_IN_OWNER_TERRITORY` | `UNIT_ADJACENT_TO_OWNER_TERRITORY`, which its owner's own land fails |
| `UNIT_ON_HOME_CONTINENT` | `NEAR_RELIGIOUS_CITY` |
| `UNIT_ON_COAST` | `UNIT_PLOT_HAS_NATIONAL_PARK` |
| terrain, feature and Hills | `UNIT_IN_ENEMY_TERRITORY` |
| `PLOT_ADJACENT_FRIENDLY_TERRITORY` | `UNIT_IN_FORMATION` |
| `PLOT_ADJACENT_FRIENDLY_UNIT_TYPE_MATCHES` | `PLOT_ADJACENT_FRIENDLY_UNIT_TAG_MATCHES` |

*Friendly* territory and units are the player's, its allies' and those of the
city-states it is Suzerain of. *Owner* is the player alone.

What the logged previews of our own strikes say, by the tile the unit stood on
when it was ordered to strike and the tile it struck:

| strikes | stood on | struck | bonus |
|---|---|---|---|
| Cossack, 3 | own land | own land | +5 |
| Cossack, 4 | own land | off it | none |
| Cossack, 1 | beside own land | off it | +5 |
| Cossack, 21 | farther out | off it | none |
| Finest Hour, 2 | own land | own land | +5 |
| Finest Hour, 1 | own land | off it | none |
| Digger, 19 | own land or not | off it | +5 |
| Digger, 2 | own land or beside it | own land | none |

A Digger had its +10 in 49 of 49 previews of a fight on coastal land, 41 of them
struck, and in none of 39 farther inland or beside a lake. The 7 struck while
embarked had no bonus of any kind in the preview, which leaves out all of theirs ("A unit
at sea keeps every bonus"). Defender of the Faith was in 163 strikes from
its owner's land, 62 of them at targets off it.

What changed:

- **A Cossack that strikes out of its own land has nothing**, and one standing
  just outside the border has its 5 against anything. We gave both by the tile
  struck and its neighbors.
- **Finest Hour is the Cossack's rule** (`border_combat`), and now counts for
  Ranged and Bombard Strength too, where it was in melee strength only.
- **Global Coalition is another rule** (`friendly_ground_combat`): its row allows
  a distance of 0, so the tile struck must itself be friendly land. We paid it a
  tile beyond the border and left out allies and city-states.
- **A Malón Raider** counts an ally's and a client city-state's land, **a
  Conquistador** their religious units, and **a siege gun** their Observation
  Balloons and Drones.
- **A Mountie's park** is within 2 of the Mountie. **A Hetairoi's Great General**
  is within 1 of the tile struck.
- **Coast is one test for every unit**: a Digger or a land unit of Hojo's has its
  bonus against a ship in shallow water, and his ships against a unit ashore.
- **Crusade and Defender of the Faith** ask whether the city is the unit's
  owner's. An ally's, a declared friend's or a client's city is foreign: Crusade
  counts there, as in the 4 logged fights on a city-state's land, and Defender of
  the Faith does not. We had both the other way round.

Not seen in a log, and from the library alone: a Mountie beside a park, a
Hetairoi with a general near, an ally's land or Balloon, and Global Coalition.

## Mother Russia (2026-12-23)

`src/game/city/mother_russia.rs` and Peter's row above. Read in five Deity games
of 2026-12-23, Russia under Peter:

- **Tundra.** 83 bare Tundra plots of ours pay 1 Food, 1 Production and 1 Faith,
  14 on Hills 1, 2 and 1; the 38 nobody or somebody else owns pay neither. A City
  Center on flat Tundra pays 2 Food, 2 Production and 1 Faith: on top of the
  center's minimum.
- **Land.** All 56 cities opened on eleven tiles beside the center: the first
  ring and five of the second, or six where a neighbour held one of the first.
  In the capitals they were the second-ring tiles border growth prices lowest.
- **Peter's routes.** Over 5,182 changes of lead or pay from one turn to the next,
  a part of three counted as three explains 5,154; rounding down, 1,786.

The Blizzard rows of Gathering Storm are in "Whose units a storm leaves alone".

## Fallout on the live board (2026-12-23)

The ground a nuclear strike hits stays contaminated for 10 turns, or 20 after a
thermonuclear device (`WMDs.FalloutDuration`), and a unit that ends its turn
there loses 50 (`PLOT_CONTAMINATION_DAMAGE_BASE`). The simulator and the
planner's movement risk have both, but the live board never heard of any: the
control mod exported nothing about it, and the import cleared the field.

In the 17 logged games with strikes on our cities, 97 units of ours lost 50 in
the zone and were gone the turn after: 39 Builders, 20 Traders, 38 others. In 51
of them the last three readings are 100, 100, 50.

The mod now sends `fo`, the turn a plot's fallout is gone, read from
`GetFalloutTurnsRemaining` as `PlotToolTip.lua` does. That turn does not move
from one export to the next, so a plot crosses once when it is hit and once when
it is clean. It is read in sight only; fog keeps the last reading until its time
is up. The board writes it to `Tile::fallout_until`.

Knowing is not enough. The passes that price a route avoid contaminated ground,
but a unit with no route to walk stayed on it: a Builder holding its decision
because a raider might reach the next tile, a garrison at its post. The last
step of the unit pass now walks whoever is left standing there to clean ground
(`advanced/leave_the_fallout.rs`).

The host applies no Production to anything on contaminated ground, so a ruined
City Center cannot be repaired until its fallout is gone: in 80 logged strikes
the repair was first on offer after nine turns, or 19 for the larger device, and
32 cities fell before that. A Builder or Military Engineer cleans the tile it
stands on for one build charge (`UNITOPERATION_CLEAR_CONTAMINATION`). The engine
has the action, the mod sends it, and the nearest one goes to each contaminated
City Center of ours (`advanced/clean_the_city_center.rs`). One that is trapped
and would not survive the turn cleans the ground under it.

Replayed on 47 logged turns with the fallout put on the board, units that end
the turn in it with 50 health or less drop from 46 to 18, and Builders among them
from 12 to none.

Not covered: the battle plan fortifies soldiers to hold a city without asking
whether they survive the turn, which is most of those 18. The host walks Traders
along their routes by itself. Contaminated
districts and worked tiles are not cleaned, only City Centers. The Civilopedia
also says units that can clean take less damage; how much is unknown, and the
Builders in the logs lost the full 50.

## The "only in Civ VI" column, and what is actually left in it

The audit's divergence count answers "is every number CIVVIS carries right?".
Its `Only in Civ VI` column answers a different question — "what does the
shipped game have that CIVVIS does not model at all?" — and that column is the
one that still has entries. This section is the standing triage of it for
Units, Promotions, Projects and Policies, so the next agent inherits the
worklist rather than re-deriving it from the install.

⚠ **Three things in that column are not gaps at all**, and each cost real time
to discover:

1. **A row Gathering Storm deletes.** `Types` is the parent table of the whole
   gameplay database; every content row's key column is declared
   `REFERENCES Types(Type) ON DELETE CASCADE`. A pack that retires content
   therefore ships a single `<Types><Delete Type="…"/>` and **no**
   `<Policies><Delete>` beside it. The loader now applies that cascade, which
   took five rows out of the column at once: `POLICY_MERITOCRACY` and
   `POLICY_SACK` (retired by both expansions), and the three Mars projects
   `PROJECT_LAUNCH_MARS_HABITATION`, `_HYDROPONICS` and `_REACTOR`, which
   `Expansion2_Projects.xml` deletes when it replaces the Mars space race with
   the Exoplanet Expedition. CIVVIS is right not to carry any of them. Four
   Beliefs and Genghis Khan leave the column the same way.
2. **A row CIVVIS spells differently.** A rename shows up as the *same content*
   appearing in both "only in" columns at once, and the two rows then compare
   against nothing at all. Read the two columns together before modelling
   anything: that check is what found the Nau, Toa, Oromo Cavalry and Nihang.
3. **A row that looks like the UI's own.** The nine `POLICY_GOV_*` rows carry
   `RequiresGovernmentUnlock="True"` and a `LOC_GOVT_INHERENT_BONUS_*`
   description. This list used to call them the government screen's way of
   drawing a bonus. They are cards, and real games offer them: see "The card a
   government leaves behind".

### Units

Fifty-four rows, in five groups that need five different decisions.

| group | rows | what it needs |
|---|---:|---|
| Great Person units | 9 | a decision, not content: CIVVIS models Great People as `data/great_people.json` entries with charges, not as map units, so `UNIT_GREAT_GENERAL` and its eight siblings have no `units.json` shape to take. Owned by the Great People roster, not by `units.json`. |
| Barbarian-only units | 2 | closed. `barbarian_horseman` (Combat 20, 3 Movement, cost 40) and `barbarian_horse_archer` (Combat 10, Ranged 15, Range 1, 3 Movement, cost 35) are raised by horse camps, see "Closed: Barbarian camps belong to their tribes". ⚠ That changed what every camp spawns, so barbarian screens recorded before it do not compare. |
| Alternate-leader uniques | 6 | leader-gated content. The Hetairoi (Alexander), Longship (Hardrada), Black Army (Matthias Corvinus), Janissary (Suleiman), Rough Rider (Teddy Roosevelt) and Redcoat (Victoria) hang off a `LeaderTraits` row, not a `CivilizationTraits` one. `unique_to` names a civilization, so these need a leader-scoped gate first. |
| Civilization uniques, civ shipped | 36 | ordinary content work, and the largest reachable block. Each needs a `units.json` row with `unique_to` and `replaces`, its numbers from `Units`, and its ability expressed with a **live** effect key. ⚠ The ability is the whole risk: a unique unit added with correct stats and a silent ability is a build option that does nothing. Check the key against the ninety live promotion/unit effect keys before adding the row, and ship a test that the effect fires. |
| Unresolved trait | 1 | `babylonian_sabum_kibittum` hangs off a trait that does not resolve to a plain `CivilizationTraits` row, so which gate it needs has to be settled before it is modelled. |

Of the 36 reachable uniques, the ones whose whole ability is already a live
effect key are the place to start. An ability is a live effect key in
`data/units.json` (the Domrey's move-and-shoot is `attack_after_move`) or, for a
Combat Strength that depends on where or whom the unit fights, a row of
`src/game/unit_abilities.rs`. "What unique units fight with" has the units that
carry one or the other, and what each still lacks.

### Promotions

Nine rows, and neither group should be added as it stands.

- **Four Giant Death Robot promotions.** `PROMOTION_GDR_AA_DEFENSE` (+40
  anti-air), `_SIEGE_LASER` (ignores the ranged-vs-district penalty, +30
  strength), `_BONUS_MOVEMENT` (+3 Movement, jump 5) and `_ARMOR_UPGRADE` (+10
  strength) are **granted by technologies**, not chosen: `Expansion2_Technologies`
  attaches each one to a tech through a `GRANT_PROMOTION` modifier. CIVVIS
  offers promotions through the XP tree only, and `giant_death_robot` carries
  `earns_xp: false`, so all four would be unreachable the day they landed.
  They need a `granted_by_tech` surface first, and the GDR's `promotion_class`
  would have to move from `melee` to its own class.
  *Since then:* the technologies grant them (`contextual_modifiers` in
  `data/techs.json`), the Robot has its own class, and it jumps ("The Giant Death
  Robot jumps").
- **Five Nihang promotions.** These are already modelled, under CIVVIS' own
  Punjabi names: `tegh` is `NIHANG_FLANKED_BONUS`, `trehsool_mukh` is
  `_FAITH_FOR_VICTORIES`, `jangi_mojeh` is `_MOVEMENT_BONUS`, `sanjo` is
  `_NO_WOUNDED_PENALTY` and `jangi_kara` is `_SUZERAIN_COMBAT_BONUS`. They are
  deliberately **not** aliased: CIVVIS gives the class a seven-node tree with
  two nodes of its own (`chakram`, `dumalla`) and tiers that do not match the
  shipped five-node graph, so aliasing them would trade a coverage entry for
  five divergences. Aliasing is for a rename, not for a redesign.

### Projects

No project is missing. The game has two rows where CIVVIS has one, for a project
of two districts: `water_bread_and_circuses` is in `bread_and_circuses`
(`alternate_districts: ["water_park"]`), and `water_carnival` in `carnival`
(`["copacabana"]`). The audit cannot see such a merge and may report either.

### Policies

No row remains. The file that deletes the Dark Age cards Letters of Marque and
Twilight Valor loads only in the Dramatic Ages mode
(`DramaticAges_Expansion2_Mode` in `Byzantium_Gaul.modinfo`), so an ordinary Dark
Age offers both: 43 and 54 of 241 logged seats had them on the menu.

**Letters of Marque** has its rules since 2026-12-25: twice the Production for
naval raiders, 2 more Movement for them, twice the Gold for every unit that
plunders a Trade Route, and half of all six yields from our own routes. The
percents on a route add up (`Game::with_leader_route_yields`), so João III's +50%
abroad cancels it. 🟡 No logged seat has slotted it, so the sums are the rows'.

**Twilight Valor** has its rules since 2026-12-24
(`Game::attack_card_strength`, `Game::unit_heal_rate`). It gives +5 Combat
Strength to melee, anti-cavalry, cavalry, naval melee and recon units, and to the
Nihang, when they attack, whatever they attack. The War Cart carries none of
these class tags and gets nothing. Its owner's units do not heal outside their
own territory. The game's text says "your territory" and its two modifiers name
foreign and neutral land; that a suzerain's units do not heal in the land of
their city-state either is our reading and has not been seen in a game.

## Running the audit without an install

`tools/civ6_fidelity.py --cache` reads the compiled gameplay database directly
instead of replaying the install's XML load order, so the ratchet runs on a
machine where Civilization VI is no longer installed. It finds the file at the
usual Cache path on macOS and Windows, or takes one: `--cache <path>`.

The two routes are not guaranteed identical. The XML route reconstructs a
specific content set in a specific order; the cache is whatever the game last
compiled for itself. **Where they disagree, that disagreement is itself a
finding** — see the Cartography note below.

### Aliases decide what is audited at all

`ALIASES` maps the game's spelling onto CIVVIS'. An entry the map does not cover
is not reported as wrong — it is reported as *absent from the other side*, and
compared against nothing. The nine unique units the game prefixes with their
civilization (`UNIT_ROMAN_LEGION`, `UNIT_GREEK_HOPLITE`,
`UNIT_EGYPTIAN_CHARIOT_ARCHER`, …) sat in that blind spot, so the `Units` table
audited 73 of 82 rows and looked clean. Aliasing them surfaced four real
divergences immediately, all now fixed:

| Unit | Field | was | shipped |
|---|---|---|---|
| Maryannu Chariot Archer | cost | 120 | **90** |
| Maryannu Chariot Archer | maintenance | 2 | **1** |
| Roman Legion | build charges | 0 | **1** (its Roman Fort) |
| Anti-Air Gun | range | 0 | **1** |

Egypt's unique was a third overpriced and cost twice the upkeep, which is a
direct distortion of that civilization's strength. **When a table reports
"Only in CIVVIS", check the alias map before concluding anything** — a nonzero
count there means rows are going unaudited.

### First cache run: 15 divergences, 5 fixed

The install-based audit last reported zero unwaived divergences. The cache run
reported fifteen. Five are fixed here; the rest are triaged below.

- **`Adjacency` / `industrial_zone` mine — FIXED here.** CIVVIS paid 1.5
  Production per adjacent Mine. The shipped `Minel_HalfProduction` row is
  `YieldChange` 1 with `TilesRequired` 2, i.e. **0.5 per Mine** — three times
  too generous on a core production adjacency, in a district built beside hills
  by every civilization that industrializes. Every other Industrial Zone source
  matched exactly (quarry 1, lumber mill 0.5, district 0.5, aqueduct/canal/dam
  2, government plaza 1, strategic 1), which is what makes the one outlier
  convincing rather than a projection artifact.

- **`Buildings` — the manifest-ordered Gathering Storm rows match the cache.**
  The effective load order ships the Prasat with Faith **6** and one Relic
  slot, the Sukiennice with **2** Gold, and the Tlachtli with **2** Culture;
  CIVVIS matches all three. The earlier XML route applied content-pack files
  alphabetically, so an expansion overlay ran before the base row and was
  silently overwritten. The cache exposed the ordering error.
- **`Improvements` / `sphinx` terrain.** CIVVIS allowed Snow;
  `Improvement_ValidTerrains` lists Desert, Grassland, Plains and Tundra with
  their Hills variants, and no Snow.

- **`Improvements` placement rows.** The Nubian Pyramid ships `TERRAIN_DESERT`
  *and* `TERRAIN_DESERT_HILLS`, so it is not flat-only, and `FEATURE_FLOODPLAINS`
  is a valid host — CIVVIS had neither. Gathering Storm's Volcanic Soil is a
  valid Beach Resort host; CIVVIS had no feature list at all.
- **`Resources` / `niter`.** CIVVIS listed the generic `floodplains` alongside
  the two typed ones. `Feature_ValidTerrains` settles what that generic feature
  is: `FEATURE_FLOODPLAINS` is Desert-only, and `Resource_ValidFeatures` for
  Niter names only the Grassland and Plains variants. Removed, with
  `every_strategic_resource_reaches_a_playable_supply` standing guard — plain
  Desert is still a valid Niter terrain, so only Desert *floodplains* are
  excluded and supply is unaffected.
- **`Boosts` / `near_future_governance` — waived, not a divergence.** The shipped
  trigger is `BOOST_TRIGGER_HAVE_GOVERNMENT_TIER` at `Tier4` with no `NumItems`,
  so the projection reads 0 against CIVVIS' ten Government slots. Those are
  exactly equivalent: `Government_SlotCounts` totals 2/4/6/8/10 for
  Chiefdom/Tier1/Tier2/Tier3/Tier4, so ten slots is reached by the Tier 4
  governments and by nothing else. The 90% boost matches. (A slot from a Wonder
  or a leader broke that equality: since 2026-12-26 the trigger is the tier
  itself. See "What a boost counts".)

Still to triage, listed so they are not lost:

| Table | Entry | CIVVIS | cache DB |
|---|---|---|---|
| Technologies | `cartography` requires | buttress, shipbuilding | buttress |
| Technologies | `mass_production` requires | …, shipbuilding | (no shipbuilding) |
| Boosts | `near_future_governance` count | 10 | 0 |
| Resources | `niter` feature | + generic floodplains | only the two typed floodplains |
| Resources | `pearls`/`turtles`/`whales` improvement | fishing_boats | industry |
| Improvements | `corporation`/`industry` resources | 3 luxuries | 28 luxuries |
| Wonders | `biosphere` yields | science 8 | none |

`niter` and `biosphere` are deliberately left alone. CIVVIS' generic
`floodplains` is the Desert variant the game calls `FEATURE_FLOODPLAINS`, so
dropping it from Niter is a map-placement change dressed as a data fix, and it
needs checking against where Niter actually spawns rather than against the
feature list alone. The Biosphere is settled, and my earlier reason for
leaving it was wrong: its shipped effect is not Culture but +1 Appeal to Marsh
and Rainforest, +100% renewable-power Tourism and +200 free Power — and CIVVIS
already models all three, as `rainforest_marsh_adjacent_appeal`,
`renewable_power_tourism` and `renewable_power_pct`, all live in the engine. The
`science: 8` was invention layered on top of a correct wonder, so removing it
costs the Biosphere nothing.

**Three of the fifteen were the tool's fault, not CIVVIS'.** The
resource-to-improvement projection prefers a land improvement over a sea one, so
that Oil keys on Oil Wells rather than Oil Rigs — and the Industry and
Corporation of Monopolies & Corporations are *land* improvements that sit on top
of an already-improved luxury. That preference reported Pearls, Turtles and
Whales as improved by `industry` instead of Fishing Boats. `Improvements_MODE`
names the game-mode improvements, so the projection skips them and the rule stays
data-driven; their own luxury lists are waived, because CPL's lobby disables all
game modes. **A divergence is a claim about two sides, and the projection is one
of them** — check what the tool did before changing what CIVVIS says.

**The Cartography pair contradicts this document's own history.** The first-wave
install audit lists "Cartography and Mass Production both require Shipbuilding"
as a *fix it applied*, and the cache says the opposite. One of the two reads is
wrong, and settling it needs an install — do not "correct" CIVVIS from the cache
alone. The `pearls`/`turtles`/`whales` rows look like a projection artifact
(harvest improvement versus Corporation improvement) rather than a CIVVIS defect,
and should be checked before being treated as one.

## Closed: civilization start bias

Civilization VI ships four `StartBias*` tables — 132 rows across
`StartBiasTerrains`, `StartBiasFeatures`, `StartBiasRivers` and
`StartBiasResources` — that decide *which* start a civilization is given. A
lower `Tier` is a stronger pull. **CIVVIS applied none of it**: seat `i` simply
took `spawns[i]`, so which civilization landed on which start was an accident of
seat order.

Five of the eight shipped civilizations have a bias, and it is most of what
makes two of them what they are:

| Civilization | Shipped bias |
|---|---|
| Egypt | Floodplains (Tier 2, all three variants), River (Tier 5) |
| Greece | Hills — Grass, Plains, Desert, Tundra (Tier 3) |
| Sumeria | River (Tier 3) |
| Nubia | Desert and Desert Hills (Tier 2), plus ten strategic and luxury resources (Tier 5) |
| Scythia | Horses (Tier 2), Grassland and Plains (Tier 5) |

Rome, China and the Aztecs have no bias, which is correct — they have none in the
shipped tables either.

An Egypt that does not start on a river or floodplains is not the Egypt the
tournament drafts, and a Scythia away from Horses is a different civilization.
CPL allows duplicate civilizations, so drafting depends on each performing the
way its bias implies.

**Fixed**, and since 2026-12-24 dealt as the script deals it. The rows are
carried in `data/civs.json` for 34 civilizations and in `data/city_states.json`
for Nan Madol, Rapa Nui and Nazca, one tier for each terrain and one for the
features, the resources and the river. The deal is `crates/civvis-mapgen/src/mapgen/starts/bias.rs`:

1. Every seat opens with the whole list of starts.
2. Tier by tier, the seats with a row in that tier take turns in a shuffled
   order. Each keeps only the starts that answer the row, if any does. So a
   Tier 1 row is served before a Tier 2 row has a say.
3. A seat left with one start owns it, and it comes off the other lists. When a
   tier ends, each of its seats reserves the first start left on its list.
4. After the last tier, everyone takes the first start left.

| Row | Where a major looks | A city-state |
|---|---|---|
| Resource | within 2 | within 1 |
| Feature, terrain | within 3, the start with the most first | within 2, the same |
| River | within 1, then within 3 if no start has one | within 1 |

CIVVIS had weighed each start by the biases it met, `6 - Tier` for each, with one
matching tile as good as ten and every kind looked for within 3, and gave the
city-states no bias at all.

## Closed: the shipped world types are drawn by the shipped scripts

Read against `DLC/Expansion2/Maps` and `Base/Assets/Maps/Utility` on 2026-11-22.
CIVVIS drew Continents, Pangaea, Small Continents, Islands, Inland Sea and
Lakes with generators of its own that shared only the names. `crates/civvis-mapgen/src/mapgen/shipped`
is now a port of the six scripts and the three utilities they call, on a port
of the engine's fractal, and it draws every board from Duel (44x26) up, flat or
globe. Boards under Duel are not maps the game makes and the scripts do not
scale down to them; they keep the compact generators.

| Rule | Shipped | CIVVIS before |
|---|---|---|
| Continents land (`Continents.lua:114`) | a rifted fractal cut at 62% water (`:119`), redrawn until no landmass holds over 64% of the land (`:230`); `floor(H/13)` polar rows always sea (`:172`); the emptiest columns turned to the seam (`ShiftPlotTypes`); then a centre rift whose two sides slide 3 plots apart (`:332`, `:570`) | two blobs grown in two boxes, 21% of the map each |
| Pangaea land (`Pangaea.lua:118`) | fractal at 58% water (`:123`), redrawn until one landmass holds 84% of the land (`:190`) | an oval with a roughened edge |
| Small Continents land (`Small_Continents.lua:116`) | grain-3 fractal at 69% water until no landmass holds over 34% (`:186`), then island layers at 85% and 95% (`:199`, `:214`) kept one plot clear of standing land | one blob in each cell of a grid of four to eight |
| Island Plates land (`Island_Plates.lua:121`) | island layers at 65% and 95% water, then a 90% layer cut back out (`:149`, `:163`, `:177`) | blobs of 8 to 24 tiles scattered to 22% land |
| Inland Sea (`InlandSea.lua:148`) | a map that does not wrap (`:142`); a fractal sea at 60% of the middle 64% by 44% (`:164`) and an oval over its centre (`:193`) | a wrapping map; an oval sea with a roughened edge |
| Lakes land (`Lakes.lua:121`) | three layers at 81, 88 and 95, land where the field lies *under* the cut (`:291`) | one cut at 81 |
| Hills and Mountains (`MountainsCliffs.lua:8`) | two ridged fields cut at percentiles of the whole map: Mountains from `97 - age - extra`, passes and foothills from `91 - 2*age - extra`, Hills in two bands `age` either side of 28 and 72; nine in ten coastal Mountains lowered (`:151`); then lone peaks up to one Mountain in `8 + 3*age` land plots (`:167`) | the same shape cut at percentiles of the land only, 9 plates, no lone peaks, Continents alone at the 92nd |
| Plates in the continental field (`Continents.lua:304`) | 4 on every size: the lookup is keyed by size name and asked by size number, so it always falls back | 9 |
| Climate (`TerrainGenerator.lua:72`) | Snow from latitude 0.8, Tundra from 0.65, Grass under 0.1, Desert on the top quarter of its field between 0.2 and 0.5, Plains on the top half of its field | the same bands on a different fractal |
| Shallow water (`TerrainGenerator.lua:244`) | Coast beside land, then three passes at one in four | the same |
| Cliffs (`MountainsCliffs.lua:276`) | every water edge of a Hills plot that touches the sea, no ice and no plot on a river, on a landmass with flat coast; never flat ground | 35% of every coastal edge, flat or not |

The port is held to the scripts by running them. `tools/civ6_map_script_golden.py`
loads the shipped Lua unmodified under Lua 5.1, gives it CIVVIS's dice and a
second copy of the fractal, and writes down the world each script draws, rivers
and all. 396 of 396 worlds over eleven scripts matched the port plot for plot and
river edge for river edge (2026-12-26), and 55 of them are committed as fixtures
that `the_port_draws_the_world_the_shipped_script_draws` reads on every run.

Some of what the scripts do is not what they say, and the port follows what
they do. Pangaea's shift toward a pole compares an area object with an area id
and never fires (`Pangaea.lua:230`). `IsAdjacentToRiver` (`MapUtilities.lua:46`)
asks the six plots around a plot and never the plot itself, so a Hill whose own
river touches no other plot still gets its cliff. The
64% test reads the land before the shift and the centre rift, and the rift
drifts three plots a side at any width: about one Duel world in fourteen, one Tiny
world in forty and one in three hundred from Small up rejoins round the seam. `Lakes.lua` declares its own
`world_age` of 1 over the one it is handed (`:133`).

What the scripts draw on the Small map, over 200 seeds each, before the seam
relief and the lakes:

| Script | Land | Biggest landmass | Second | Mountains | Hills |
|---|---|---|---|---|---|
| Continents | 34.6% | 53% of the land | 39% | 6.6% of the land | 24.3% |
| Pangaea | 39.9% | 98% | 2% | 4.3% | 25.0% |
| Small Continents | 36.0% | 27% | 20% | 6.0% | 29.3% |
| Island Plates | 32.3% | 38% | 18% | 11.5% | 19.4% |
| Inland Sea | 84.1% | all of it | | 6.6% | 22.0% |
| Lakes | 87.5% | all of it | | 9.1% | 13.7% |

On finished 84x54 Continents worlds the generator now gives 9.2% Mountains,
25.5% Hills and 174 land plots per volcano. The 64 recorded live games show
8.2%, 26.3% and 198, over revealed plots only. The generator before this change
gave 9.8%, 24.3% and 204 (`a_standard_continents_world_has_the_live_games_relief`).

🟡 `Fractal.Create`, `CreateRifts`, `BuildRidges` and `GetHeight` are compiled.
The port follows Civilization V's public `CvFractal.cpp`, which takes the same
arguments in the same order, and the ridges the installed game's own library:
which way one plot lies from another, and how often a rift or a peak is drawn over. 🟡 The engine's random stream is not exposed, so a
seed is not the same world here and there; the worlds come from the same rules.
Rivers, sea ice, coastal lowlands and resources followed on 2026-12-06 (next
section). Floodplains and start positions are still CIVVIS's own passes.

## Closed: rivers, sea ice, lowlands and resources follow the shipped utilities, and a globe reads its script off a Mercator chart

Read against `DLC/Expansion2/Maps/Utility` on 2026-12-06. The 2026-11-22 port
drew a stock world's land, relief and climate by the script and left what the
script does next to passes of CIVVIS's own. Those passes now follow
`RiversLakes.lua`, `FeatureGenerator.lua`, `CoastalLowlands.lua` and
`ResourceGenerator.lua`, on every world type and every shape.

| Rule | Shipped | CIVVIS before |
|---|---|---|
| River course (`RiversLakes.lua:96`, `DoRiver`) | each step turns left or right to the lower plot ahead, valued with a fresh 0 to 9 roll (`:76`); a step against the river's first direction is never taken (`:254`) and a step along it costs a twelfth less (`:266`); the river ends at water or another river and every segment is kept | no direction rule, so an inland slope and a sunk valley were added to stop a river wandering; one roll per tile; rivers under 4 segments discarded |
| River count (`RiversLakes.lua:300`, `AddRivers`) | four passes in plot order; the first two are held apart by spacing alone and only the last two ration edges by landmass (`:319`, `:324`) | the ration applied to every pass, a fifth held back, and a fifth pass of CIVVIS's own for tributaries |
| Sea ice (`FeatureGenerator.lua:253`, `AddIceToMap`) | 15% of the map (`ICE_TILES_PERCENT`) as a target: a permanent share on the first and last rows, then seven layers grown on water touching ice at `percent + 10 per ice neighbour` (`:375`), a fifth of that beside land | every sea tile past 82% of the way to the pole, at up to 72% |
| Open land (`FeatureGenerator.lua:134`) | `iNumLandPlots` counts passable land with no feature, which is what the Marsh, Woods and Oasis shares are measured against | counted land under features too |
| Oasis (`FeatureGenerator.lua:167`) | rolled after the Natural Wonders, one in four (`:183`) on each legal site | rolled with the Woods, then removed where a later feature made it illegal |
| Floodplains | flat ground only | hills too |
| Coastal lowlands (`CoastalLowlands.lua:19`, `:100`) | every flat coastal plot scored (Marsh 1000, else 500, +200 on a river, +50 per Marsh, Floodplains or water neighbour, -50 per Hills or Mountain, 0 beside a Volcano or Lake); the top 45% (`CLIMATE_CHANGE_PERCENT_COASTAL_LOWLANDS`) marked in thirds as 1, 2 and 3 m | a hash of the tile's position against a 9%, 18% and 27% threshold |
| Land luxuries (`ResourceGenerator.lua:159`) | one shuffled list drawn down four to a continent, so a type grows on one continent; each takes `30% x plots x 19.33% / 4` plots (`:261`), scored `500 / ((neighbours + 1) x 3.75) + 0..99` | every tile rolled 13% for any resource at all, by `Frequency` |
| Sea luxuries (`ResourceGenerator.lua:331`) | `Resource_SeaLuxuries` types for the script and size, a cold band and a warm one (`:429`), each plot rolled against `85 + 5 x occurrences` (`:498`) | the same 13% roll |
| Strategics (`ResourceGenerator.lua:508`) | every continent gets every type by its `Frequency`, out of `30% x 21.7%` of its plots (`:603`) and never fewer than one; offshore Oil by the sea rule (`:674`). The shipped weight table stops at eight continents, the most a Huge map has, and gives the eighth nothing; a CIVVIS world past Huge with more than eight shares evenly | the 13% roll, then a quota of `max(players + 1, land / 90)` of each |
| Bonus resources (`ResourceGenerator.lua:849`, `:973`) | `30% x (100 - 21.7 - 19.33)%` of the plots that can hold one, split by `Frequency`, and by `SeaFrequency x 1.25` at sea; one with two of its kind beside it is removed (`:1098`) | the 13% roll |

A globe has no rows for a script to band its climate, ice and resources by,
and no rectangle for it to draw on. Before this change each tile read the plot
under its longitude and latitude, which squeezes a rectangle's top and bottom
rows into the poles: land at the poles, continents pinched toward them, and a
Tundra belt a few tiles round. A stock globe now reads its script as what a
Civilization VI map is, a Mercator chart of its world. The script draws on a
chart as many plots wide as the globe has tiles round its equator and five
eighths as tall, the proportion every shipped size has, which reaches 69
degrees north and south. Each tile reads the plot under it on that chart, so
shapes keep their angles and a continent is the size the script drew it. The
two caps past the chart are open sea on the four scripts whose world lies in
an ocean, since a stray island on the chart's last row would otherwise run on
to the pole; Inland Sea and Lakes, which are land to their edges, read the
last row there. Rows, latitude and scan order for every later pass come from the same
chart (`crates/civvis-mapgen/src/mapgen/rows.rs`), so a globe's ice grows from its two caps, its
rainforest and reefs band its equator, and its sea luxuries split into cold
and warm water as a flat map's do.

🟡 The dice are CIVVIS's, and Lua's `table.sort` leaves equal scores in an
order of its own, so a seed is not plot for plot the game's world. Rivers run by
`RiversLakes.lua` itself since 2026-12-26, by compass point and with the plot each
of the six directions really asks for; `GetInlandCorner`, `FindWater` and the areas
they count in are read in the installed game's library ([below](#rivers-lakes-and-what-lies-by-them-2026-12-26)).
A globe and CIVVIS's own world types, which have no compass to steer by, keep the
older walk. `StampContinents` has
[its own section](#how-land-becomes-continents-2026-12-25).
The division of the land among the starts, and the score that puts a part's
plots in order, have [their own section](#how-the-land-is-dealt-among-the-starts-2026-12-25).
What a site has to pass is the script's ([start sites](#closed-the-tests-a-start-site-has-to-pass)).

## Closed: continent seams, volcanoes, fissures, lakes and the Woods roll

Read against the shipped `DLC/Expansion2/Maps` scripts on 2026-11-10, and checked
against 64 recorded Continents games. Live figures cover revealed plots only.

| Rule | Shipped | CIVVIS before |
|---|---|---|
| Volcano budget | land `/ ((8 - world_age) * 50)`: 250 per volcano at the normal age of 3, 300 on Island Plates | a flat 180 |
| Volcano sites | two thirds rolled along continent seams, spaced over 3, then lone mountains by continent, spaced over 4 | any mountain with open land at its foot, spaced 4 |
| Seam relief | Mountains 42/24/6% and Hills 50/40/30% at one, two and three plots from a second continent; a Hill roll also lowers a standing Mountain | one seam-wide lower cutoff, on Continents only |
| Volcanic Soil | never placed by a script: 0 of 17 live volcanoes seen by turn 30 had any | one or more beside every volcano |
| Fissure budget | open land `/ 200`, unspaced, near seams first, after the Natural Wonders | land `/ 140`, spaced 3, beside a mountain |
| Marsh and Woods | roll against 450 | against 300 |
| Spread lakes | `4n` Lakes, `ceil(1.5n)` Pangaea, `n` Continents and Small Continents, `ceil(n/2)` Inland Sea and Island Plates | `4n`, `n`, `n/2`, none on Small Continents and Island Plates, `n` on Inland Sea |

On 84x54 Continents worlds the new generator gives 204 land plots per volcano,
9.8% Mountains and 24.3% Hills. The live games show 198, 8.2% and 26.3%.

`Map.FindSecondContinent` is compiled, and is read in
[the next section](#how-land-becomes-continents-2026-12-25). Earth maps place these features by hand, so they keep their
own density and no seam pass. `CAPABILITY_MEGADISASTERS` doubles the volcano
budget under Apocalypse, and map generation does not yet see game modes here.

## How land becomes continents (2026-12-25)

`TerrainBuilder.StampContinents` and `Map.FindSecondContinent` are compiled. Both
were read in the game's own library. The code is `crates/civvis-mapgen/src/mapgen/continents.rs`.

An *area* is land joined without crossing water or a mountain. The number of
continents is `Maps.Continents`, as before.

| Rule | The engine before |
|---|---|
| An area gets a continent of its own when it has more tiles than the land divided by the number of continents and by three | half an even share, and mountains did not part areas |
| If none has as many, the measure is the size of the *n*th largest area | the largest areas until there were enough |
| The rest are dealt one at a time to the area with the most tiles for each continent it has | largest remainders |
| An area is parted by growing all its continents at one pace. The first starts from the tile farthest from the edge of the area, each other from the tile farthest from the edge and from all before it | the first from a tile drawn at random, each other from the tile farthest from those before it, out on the coast |
| Any other area goes whole to the continent nearest to the mean of its tiles' coordinates | the nearest starting tile of a continent to its closest shore |
| Mountains and lakes go to the nearest continent, tile by tile | mountains with their area; lakes to none |

A seam is land with land of another continent within three tiles. Water is on no
seam. CIVVIS counted straits too, and since `AddTerrainFromContinents` divides the
number of seam plots by the volcanoes it wants there, it rolled too few of them
along the seams.

🟡 On a globe an island goes tile by tile, because its tiles' coordinates have no
mean. 🟡 Which tile is taken among equally far ones depends on the order the game
walks the map in, and is ours.

## Rivers, lakes and what lies by them (2026-12-26)

A visitor compared CIVVIS's map generator with the shipped scripts and listed
where they part (#10727). Each point below was read in the scripts and in the
installed game's library, and counted in 650 recorded games.

| Rule | Shipped | CIVVIS before |
|---|---|---|
| River walk (`DoRiver`) | steered by six compass points. For four of them the plot it values lies one farther than the edge it lays | counted in turns, each edge valued by the plot at its far end |
| River ground (`GetRiverValueAtPlot`) | 4 more for each flat Desert plot beside it; 40 for each side off the map | Desert Hills counted too |
| River source (`GetInlandCorner`) | a corner of the plot drawn at random from those that touch no river and no water | the first such corner |
| River ration (`AddRivers`) | land is counted by area, and a Mountain parts areas | by landmass |
| Coastal land | beside a body of `OCEAN_MIN_WATER_SIZE` (10) plots or more, so a pond's shore is inland | any water |
| Lakes (`AddLakes`) | a plot by no river and off the coast, one in `LAKE_PLOT_RANDOM` (40). So a pond the land came with may grow; two that this pass makes never touch | no lake beside any water |
| Cliffs (`AddCliffs`) | none on a Hill with a river on a plot beside it (`IsAdjacentToRiver`) | rivers not asked after |
| Oases, Reefs, wonders with `NoRiver` | no river on the plot or on any beside it. Live: 0 of 718 Oases and 0 of 13,003 Reefs | the plot alone |
| Resources in a lake | whatever lies on Coast, but Whales (`Resources.LakeEligible`). Live, over 6,784 lake plots: Fish 256, Crabs 241, Amber 131, Pearls 104, Oil 70 and no Whales | none |
| Amber at sea | beside land (`AdjacentToLand`). Live: 1,503 of 1,533 | anywhere |
| Beside Torres del Paine | no resource (`Features.NoResource`). Live: 0 on 450 plots, but for four Antiquity Sites | as anywhere |

What it comes to, over every recorded map seen whole (115 and 74) and 200 worlds of
each generator. The figure after ± is the standard error.

| | Continents, Small: live | before | now | Pangaea, Duel: live | before | now |
|---|---:|---:|---:|---:|---:|---:|
| Land on a river | 27.7% ± 0.3 | 20.1% | 28.4% ± 0.3 | 22.1% ± 0.6 | 17.0% | 22.7% ± 0.4 |
| Hills on a river | 24.6% ± 0.4 | 11.8% | 24.7% ± 0.3 | 18.6% ± 0.6 | 8.6% | 19.0% ± 0.4 |
| Mountains on a river | 28.6% ± 0.6 | 8.0% | 27.8% ± 0.4 | 30.2% ± 1.8 | 8.3% | 30.8% ± 1.0 |
| Flat Desert on a river | 18.8% ± 0.8 | 10.3% | 20.1% ± 0.6 | 17.1% ± 1.4 | 9.7% | 15.7% ± 0.9 |
| Shore on a river | 11.7% ± 0.2 | 6.5% | 11.6% ± 0.2 | 9.1% ± 0.3 | 5.6% | 9.5% ± 0.2 |
| Lakes a map | 7.6 ± 0.3 | 10.6 | 7.5 ± 0.2 | 3.9 ± 0.2 | 4.8 | 3.6 ± 0.1 |
| Resources in lakes, a map | 2.8 ± 0.2 | 0 | 2.7 ± 0.1 | 1.6 ± 0.1 | 0 | 1.4 ± 0.1 |
| Oases a map | 2.1 ± 0.2 | 3.7 | 2.2 ± 0.1 | 0.8 ± 0.1 | 0.9 | 0.8 ± 0.1 |
| Reefs a map | 40.1 ± 0.6 | 44.1 | 39.3 ± 0.5 | 14.4 ± 0.4 | 15.2 | 14.1 ± 0.2 |
| Floodplains a map | 86.3 ± 1.8 | 84.6 | 91.2 ± 1.5 | 29.6 ± 1.2 | 30.1 | 30.6 ± 0.8 |

## Nuclear accidents, and an audit that had never run (2026-12-24)

`tools/civ6_fidelity.py` reported no divergence in RandomEvents because it never
loaded the file: `Expansion2_RandomEvents.xml` was missing from its
`FILE_PATTERN`, and a table with nothing to compare printed 0 divergences. The
tool now loads it, compares 16 rows (all agree), and fails when a table CIVVIS
has rows for meets none of the game's.

The three accidents were not in that table at all, and were invented here. They
now follow `RandomEvents` and `RandomEvent_Damages`
(`src/game/disasters/reactors.rs`):

| | Steam Venting | Radiation Leak | Meltdown |
|---|---|---|---|
| `MinTurnAtRisk`, Standard speed | 10 | 20 | 30 |
| ... Online speed | 5 | 10 | 15 |
| Fallout on the plant's tile, turns at every speed | 2 | 10 | 20 |
| The Nuclear Power Plant pillaged | always | always | always |
| The dearest other building pillaged | 20% | always | always |
| The district pillaged, with every building in it | - | 50% | always |
| Citizen lost | - | - | 80% |
| Civilian unit on the tile killed | - | 50% | always |
| Soldier or ship on the tile: 20 to 50 HP | - | 50% | always |

What the rows leave open was read on 2026-12-25 from the installed game's own
library, `GameCore_XP2`, whose dice rolls carry labels. Its older Windows build
does the same.

- **An accident is a slice of the disaster wheel**, so the world has at most one
  disaster a turn. For each plant the slice of each severity is the reactor's age,
  times `OccurrencesPerGame` (1, or 2 at the lowest setting), less `MinTurnAtRisk`,
  in tenths of an occurrence a game. A plant 60 turns old in a Standard-speed game
  of 500 turns has 5.0 + 4.0 + 3.0 = 12 accidents a game ahead of it, 2.4% a turn.
  CIVVIS had a flat one a game for each severity, 0.6% a turn, however old it was.
- **It stays on the plant's own tile.** `Hexes` is 0 and the library adds nothing
  to it. CIVVIS reached 1 tile with a leak and 2 with a meltdown. The
  `CITY_GARRISON` rows never act, because the tile is no City Center.
- **Nothing is destroyed.** The library does not know the row's
  `BUILDING_DESTROYED`, by text or by hash. CIVVIS removed every building of the
  district.
- **A pillaged plant grows older and has no accidents.** An accident does not make
  the reactor new. Recommission Reactor does, and repairs the plant.
- Reinforced Materials spares the district and its other buildings, not the plant.

Twenty logged games on Online speed had a plant of ours, 724 plant-turns in all.
Seventeen times one was newly pillaged. Six of those were nuclear strikes, which
took four to nine citizens as well. Two took all three buildings and left the
district, as a Spy's sabotage does, and one came a turn after the plant was built.
The other eight are accidents:

| Taken | Times | Reactor age |
|---|---|---|
| the plant alone | 4 | 16, 21, 52, 64 |
| the plant and the Factory | 1 | 46 |
| the district with all three buildings | 3 | 25, 42, 50 |

The slices above come to 7.3 accidents over those plant-turns, the flat odds to
5.1. In all eight every other district stood and the City Center, one or two tiles
off, took no damage. One of the three district falls cost a citizen, as a meltdown
may. No building was destroyed.

## Closed: what one pillaging roll takes (2026-12-25)

Floods, storms, eruptions and accidents roll `BUILDING_PILLAGED` and
`DISTRICT_PILLAGED` once for each tile they strike. The library gives:

| Roll | It takes | CIVVIS before |
|---|---|---|
| `BUILDING_PILLAGED` | the dearest building that stands, and only that one | each building, on a roll of its own |
| `DISTRICT_PILLAGED` | the district and every building in it | the district; its buildings kept standing |

A district with hit points of its own (an Encampment) loses no single building. It
falls whole, to a disaster or to the unit that storms it. When a unit stormed one,
CIVVIS pillaged the district and left its Barracks and Armory standing.

In 330 logged games, districts of ours other than City Centers:

- fell 1,170 times with no building pillaged before: all 2,376 buildings in them
  were pillaged that turn;
- lost buildings and stood 946 times, Industrial Zones aside (a Spy's sabotage
  takes all of theirs): 938 times it was one building. Of all 1,105 one-building
  falls, 554 had a choice, and the dearest that stood went every time;
- Encampments fell with a building standing 71 times and lost every one of them
  each time; none lost a building and stood;
- were repaired 752 times: every building that was pillaged with the district was
  still pillaged after it. So the flag is each building's own.

The logs do not say what struck. The first figure holds disasters, stormed
Encampments and nuclear strikes together.

## Closed: what a pillaged district is still worth (2026-12-25)

The library's own tests say when a bonus wants a district or a building that works:

| Test | A pillaged one |
|---|---|
| `CITY_HAS_DISTRICT`, `PLOT_DISTRICT_TYPE_MATCHES` | fails, unless the row sets `MustBeFunctioning` to 0 |
| `CITY_HAS_BUILDING` | fails |
| `PLOT_ADJACENT_DISTRICT_TYPE_MATCHES`, `PLOT_ADJACENT_BUILDING_TYPE_MATCHES`, `PLOT_ADJACENT_IMPROVEMENT_TYPE_MATCHES` | fails |
| `Improvement_Adjacencies` | pays nothing: it is the routine that pays a district for its neighbours |
| `PLAYER_HAS_BUILDING` | passes |
| `DISTRICT_TYPE_MATCHES` (Tata's Campuses, Ibuka's Industrial Zones, Holy Waters) | passes: it reads the type alone, once |

CIVVIS asked only whether the district or building was there in these, and now asks
whether it works:

- improvements beside a district: the Mission, Mahavihara, Pairidaeza, Stepwell, Nubian
  Pyramid, Batey, Golf Course, Ice Hockey Rink, Monastery, Mound and Terrace Farm;
- farms and mines beside a Seowon or an Observatory, and Khmer farms beside an Aqueduct
  or a Holy Site;
- God of Healing beside a Holy Site, and God of War within 8 tiles of one;
- Preslav's Loyalty for a Barracks or Stable, an Armory and a Military Academy;
- the Stadium and Aquatics Center in the Tourism of a World Games host;
- the boosts Macedon takes from a captured city's districts.

Two of the rows were read wrongly in another way as well:

- `FUTURE_VICTORY_SCIENCE` (Aerospace Contractors) attaches to every city with a
  Spaceport. Each pays 3 Aluminum and 3 Power; CIVVIS paid the Aluminum once.
- Stockholm and Bologna name one building for each kind of Great Person: Barracks or
  Stable, Lighthouse, Workshop, Market, Shrine, Library, Amphitheater. CIVVIS took any
  building of the district, so a University paid while its Library lay pillaged.

The logs export each plot's yields. In 330 games a district was pillaged or repaired
beside an improvement of ours that its row names 37 times, with nothing else about the
tile changed. The improvement lost the row's yield and got it back each time. In four of
them the tile was logged without it before the district was logged as pillaged. These were
Farms and Mines beside a Seowon or Observatory, Mahaviharas, Pairidaezas, Missions and a
Golf Course; the other rows rest on the library alone.

## Closed: a pillaged building still helps its specialists (2026-12-25)

A Research Lab adds 1 Science to every Campus specialist (`Building_CitizenYieldChanges`),
and so do Power Plants, Stock Exchanges, Broadcast Centers and the worship buildings in
their own districts. CIVVIS took that away while the building was pillaged. The host does
not. Its ledger has a line for worked tiles, specialists included, and in 400 games such a
building was pillaged or repaired 82 times while the same citizens worked the same tiles:

| Building | Line unchanged | Line changed |
|---|---:|---:|
| Worship buildings (Mosque, Gurdwara, Synagogue) | 39 | 0 |
| Research Lab | 19 | 0 |
| Stock Exchange | 13 | 0 |
| Coal and Oil Power Plants | 9 | 0 |
| Broadcast Center | 2 | 0 |

The building's own specialist slot does go. In 300 games, districts with a pillaged
building held no more specialists than the others leave room for in 8,194 readings of
8,201.

## Closed: who buys soldiers with Faith (2026-12-24)

The base game's Theocracy buys land combat units with Faith. Gathering Storm's
does not: `Expansion2_RemoveData.xml:354-365` deletes `THEOCRACY_FAITH_PURCHASE`
and its ten `THEOCRACY_FAITH_PURCHASE_*` unit rows. `Expansion1_Governments.xml`
puts back only the first, as 15% off every Faith purchase. The unit rows hang on
the Grand Master's Chapel instead (`GOV_FAITH_PURCHASE_*` on
`BUILDING_GOV_FAITH`), which works under any government.

CIVVIS let Theocracy do it as well. The logs of 2026-12-23 and 24 hold 36,447
city purchase menus read in Theocracy, from 26 games, and not one prices a
soldier in Faith. No other government's menu does without the Chapel. With it,
`civvis-20261025T112746Z` (Monarchy) was quoted Knights, Crossbowmen,
Trebuchets and more in Faith from turn 146, the turn its Chapel stood.

## Closed: ten city rules that name their own plot or city

Each of these had the right amount and the wrong place, buyer or condition. The
rows were read from the installed files on 2026-12-24.

| Rule | Shipped row | CIVVIS before |
|---|---|---|
| Spaceport | `Districts.OnePerCity`, left at its default of 1 | any number to a city |
| Palgum | `Buildings.RequiresAdjacentRiver` | a lake or an Oasis would do |
| Navigation School | half a Science for each Coast plot, a quarter off ships | also paid its Harbor's adjacency again, as Science |
| Mausoleum at Halicarnassus | `TERRAIN_COAST` and `PLOT_IS_LAKE` inverted | paid on lakes too |
| Amundsen-Scott Research Station | `REQUIREMENT_CITY_HAS_X_TERRAIN_TYPE`, five Snow plots by the row and text, asked of each city. 🟡 The game's library starts that count at one, so four are enough, and CIVVIS follows it (which plots: "What a city has about it") | counted Snow round the station and doubled every city |
| Colosseum | 2 Loyalty within six plots of the wonder | measured from the City Center (until 2026-12-25 a page or a plan that asked one city still did) |
| Capital's Citizens | press for 1 more in the Capital, which moves with the Palace | nobody did once the first Capital fell |
| Vietnam | `TRAIT_PLANT_MEDIEVAL_WOODS`, Medieval Faires | Conservation, like everyone |
| Ethiopia | `TRAIT_FAITH_ARCHAEOLOGIST`, `TRAIT_FAITH_MUSEUM_ARTIFACT` | neither for sale for Faith |
| A district bought with Faith | `GOLD_PURCHASE_MULTIPLIER` 2 is Gold's alone | charged Faith at the Gold rate, twice too much, and never rounded down to 5 |

🟡 No recorded game has sold a district for Faith, so that price rests on the
rule units and buildings follow, which recorded games do show.

## Where the Palace goes when a Capital falls (2026-12-25)

The rule is compiled. It was read in the game's own library and checked against 330
logged games.

| | The game | CIVVIS before |
|---|---|---|
| A Capital is lost | the Palace goes to the most populous city left (161 of 162 losses, 131 with one largest city) | to the oldest city left |
| Two are as large | the first in the player's list (31 of 31) | the oldest |
| A city is occupied | passed over; if all are, there is no Palace | could get it |
| The first Capital is taken back | the Palace stays where it went | went back |
| The only city of its owner | has the Palace, unless they are the Free Cities | same, the Free Cities too |
| "The Capital" in a leader's rule | the city with the Palace | the first city, in a rival's hands too |
| The home continent | the first city's, for good (`m_eHomeContinent`) | followed the Palace on a live board |

The one loss that differs is a city that lost most of its people the same turn. Six
Sky, Tokugawa, the Apadana, the spies' and the Great People's "Capital" all ask for
the city with the Palace. What Domination counts is still the first Capital
(`City::is_capital`), which never moves.

"On your home continent" and "not on your Capital's continent" are one number in the
library, set when a player's first city stands. Spain's Missions, the Royal Navy
Dockyard, Colonial Offices, Redcoats and Phoenicia's loyal coast all read it.

**Phoenicia's Move Capital** (`PROJECT_COTHON_CAPITAL_MOVE`) puts the Palace in the
city that finishes it, and is the one thing that moves the home continent. In the five
logged games as Dido it was on the menu in 6,827 of 6,830 readings of a city with a
standing Cothon, in none of 959 of a Capital with one and in none of 79 of a pillaged
one, at four times the cost of the Harbor's project. CIVVIS did not have it. 🟡 The three
are one reading of one game, right after its Capital fell: no city was offered it. Its row allows one at a time (`MaxSimultaneousInstances`), taken
here as one to a player. No AI starts it: nobody has priced a new seat.

🟡 Ties go to the older city here; the game's list reuses the places of cities that
are gone. 🟡 A player who loses every city and founds again gets a new home continent
in the game and keeps the old one here. 🟡 With no Palace at all, the game's cities
abroad stop being paid for it.

**The Audience Chamber's 2 Loyalty** (`GOV_TALL_LOYALTY_DEBUFF`) go when the Governor
is established. The 8 a Governor brings come on arrival: in both clean cases logged,
the city gained 8 that turn, not 10. CIVVIS gave 10.

**Its Housing and Amenities go to every governed city (2026-12-30).** `GOV_TALL_HOUSING_BUFF`
and `GOV_TALL_AMENITY_BUFF` are paid to all of the player's cities
(`COLLECTION_PLAYER_CITIES`) with an established Governor. CIVVIS paid them only in the city
with the Plaza, and took the 2 Loyalty from every city without a Governor. Games played
before this say nothing about what the building is worth. In a league game it pays
3 Housing, 1 Amenity and 3 Food, the Foreign Ministry adds 2 Envoys and 2 Influence Points
a turn, and the Intelligence Agency trains Spies 50% faster.

## A soldier in the Encampment garrisons the city (2026-12-25)

"Cities with a garrisoned unit" is `REQUIREMENT_CITY_HAS_GARRISON_UNIT` for
Retainers, Limitanei, Martial Law and the Zulu's Isibongo. Its test is compiled. Read
in the game's own library, it walks every defended district of the city that is not
pillaged, and stops at the first with a unit of any strength on it. The Loyalty a
garrison brings an occupied city (`IDENTITY_PER_TURN_FROM_MARTIAL_LAW`) walks the same
list. So a soldier in the Encampment, or in Gaul's Oppidum, counts. CIVVIS looked at the
City Center alone.

The live logs agree. With Retainers in place, the Amenities a city has from policies
moved like this from one turn to the next, over 26 games:

| the only soldier in the city | one more | the same | one or more fewer |
|---|---|---|---|
| steps into the Encampment | 39 | 6 | 0 |
| steps out of it | 0 | 2 | 9 |

`Game::garrison_plots` and `Game::garrison_formation` hold the rule. A step onto a
defending district or off it now drops the kept city yields, as one at a City Center does.

## What a city has about it (2026-12-25)

`REQUIREMENT_CITY_HAS_X_TERRAIN_TYPE` and `REQUIREMENT_CITY_HAS_X_FEATURE_TYPE` count
the plots within three tiles of the City Center that the city's owner holds. The
Research Station's text says as much: "within 3 tiles of a city and owned by this
player". A plot that belongs to a neighbour city of the same player counts. One the city
holds four or five tiles out does not. Two rules ask, and CIVVIS counted the city's own
plots at any distance for both:

- the Amundsen-Scott Research Station, which doubles its yields in a city with five
  Snow or Snow Hills plots (four are enough: the game starts this count at one);
- Hungary's Thermal Bath, which gives 2 more Amenities and 3 Tourism to a city with a
  Geothermal Fissure. The Tourism is one modifier and comes once. CIVVIS paid it for
  every fissure.

## A Stadium in a city of 20 (2026-12-25)

`STADIUM_10_POPULATION_TOURISM` gives 2 Tourism and `STADIUM_20_POPULATION_TOURISM` 5.
They are two modifiers, and a city of 20 meets both, so its Stadium draws 7. CIVVIS paid
the larger alone. In the live logs (67 games with a Stadium) Tourism rose by at least 5
each of the 13 times a city with one grew from 19 Citizens to 20, and by at least 7 each
of the 7 times one was finished in a city of 20 or more. The Prasat's rows are 10 and 10
for a text of 10 and 20, and that total was right.

## Closed: where the Natural Wonders stand (2026-12-24)

Read against `DLC/Expansion2/Maps/Utility/NaturalWonderGenerator.lua` and the
Natural Wonders of 210 different maps in the live event logs (499 wonders,
1,022 hexes).

| Rule | Shipped | CIVVIS had |
|---|---|---|
| Ground under a wonder | `ResetTerrain` (`:533`) turns Hills and Mountains into flat ground of the same climate. Live: 0 of 1,022 hexes are Hills or Mountain | the Hills or Mountain stayed, so Everest also paid Campuses and Holy Sites as a Mountain, and a fifth of the Chocolate Hills could not be worked |
| Crater Lake, the Dead Sea, Lake Retba | `Features.Lake`. Live: all 82 hexes are water | dry land |
| Fresh water | `Features.AddsFreshWater` on Crater Lake, Ik-Kil, Pamukkale and the Fountain of Youth as on the Oasis. Live: 384 of 384 river-less land hexes beside them read `IsFreshWater()`; beside the two salt lakes 17 of 290, and all but one of those touch other water (the last has a neighbour nobody saw) | none of the four, so a city there had 2 Housing for 5 |
| A wonder that fits nowhere | gets no roll (`:123`); one whose best site is taken is skipped (`:152`) and the map ends one short | drawn like any other, and the land rewritten to hold it |
| Distance between two | more than `MinDistanceNW` 8, never less. Live: the nearest of any pair in 650 games are 9 apart, 15 times | 8 where it could, then down to 3, then to 1 |
| Choice of site | 100 points a hex up to 10 hexes from the nearest wonder, 1 a hex beyond, plus 0 to 99 (`:204`) | any site far enough away |
| Torres del Paine, Yosemite, Eyjafjallajökull | the second hex lies due east. Live: 51 of 51 | any heading |
| Païtiti | a triangle pointing north. Live: 16 of 16 | any heading |
| The Cliffs of Dover, the Giant's Causeway | the sea around the first hex names the second (`:258`, `:293`) | any heading |
| Coastal wonders | `SetNaturalCliff` (`:550`) cuts a cliff on every shore | none |

Two readings come from the live maps alone. Coast under Sea Ice is no coast to
`NoCoast`: Crater Lake, the Pantanal and Eyjafjallajökull each stand beside
some. And a wonder without a `CustomPlacement` opens north-east when it can,
which 52 of 93 pairs, 29 of 44 triangles and 26 of 50 rhombuses do.

A globe has no side that faces the camera, so a wonder may lie in any heading
there. A map of Earth still seats each wonder at its real address, and is the
only one that may change the climate of the ground or shrink a wonder.

The script asks `TerrainBuilder.CanHaveFeature` about each hex, and what that tests was
read in the game's library (`b3d2c0`, 2026-12-27). It confirms the list above and adds:

- **Far from Ice.** `Feature_NotNearFeatures` names Ice for the Great Barrier Reef, the
  Galápagos, Hạ Long Bay and the Bermuda Triangle, and "near" is a distance: the map's plots
  times `AVOID_FEATURE_MAX_MULTIPLIER` (0.004, which its fixed point makes 1/256), and
  `AVOID_FEATURE_MAX_THRESHOLD` (24) at most. That is 4 hexes on a Duel map, 13 on a Small
  one and 17 on a Standard one. In 660 logged games the nearest of their hexes to any Ice
  seen was 14 on Small maps (315 hexes) and 5 on Duel ones (108). On Small maps all four
  came that close, while Reefs and the four wonders of the shore came within 1 to 3. CIVVIS
  only kept them from touching it.
- **A lake beside no lake.** The three wonders that are lakes may not stand beside one. None
  of their 225 logged hexes does; of 773 hexes of eight wonders without the rule, 99 do.
- **A lake may become Crater Lake**, though its rule names Plains and Tundra: a wonder that
  is a lake may take over one. With the rule before, only a lake of a single hex will do. 2
  of 58 logged Crater Lakes still count as a lake, which one laid on dry land does not.
- **Nothing is cleared.** A hex that holds any feature is refused, so no wonder replaces
  Woods or Rainforest, which CIVVIS had right. The script's third argument says only to test
  the one hex and not the whole footprint.

## Closed: one disaster roll a turn, by river and by volcano

Civ VI logs its disasters (`Game_RandomEvents.csv`) and every random roll
(`RandCalls.csv`). Six games of 2026-12-24, all on Small maps at Moderate, give
the whole rule (`src/game/disasters.rs`, `Game::disaster_wheel`):

- **One "Random Event Roll" a turn**, so at most one new disaster a turn. It is
  drawn from ten times the game's turns: 2,500 at Online, 5,000 at Standard.
- Each disaster has a slice, ten to an occurrence of its
  `RandomEvent_Frequencies` row, and the slices lie in the table's order.
- **A flood's row counts for every known river and an eruption's for every
  active volcano**, not for the map. Both are 30% wider at a place until that
  severity first strikes there (`RANDOM_EVENT_FIRST_TIME_OCCURRENCE_BOOST`).
- Storms, droughts, meteors and fires go by the map's tiles: 0.75 of the row on
  these 3,404, which is their share of a Standard map's 4,536.
- `ChanceIncreasePerDegree` widens a slice by that percentage for each degree,
  and a degree is two climate points of CO2. When the slices outgrow the wheel,
  the wheel grows with them.
- **Every slice is a whole number**, rounded down before the warming and again
  after it: a river's floods take 26, 19 and 13 until each first strikes, where the
  row times 1.3 is 26, 19.5 and 13. The climate screen's own chances, logged each
  turn, say so (2026-12-25). While the wheel is less than 60% full, storms read what
  these slices give on 24,696 of 24,711 turns on Small maps and 16,631 of 16,641 on
  Duel ones, and droughts on 24,706 and 16,628. Before the first flood, 67 games read
  6% with three rivers known and 85 read 13% with six; none ever read the 7% and 14%
  of unrounded slices.
- On a turn that gains a climate point the roll is out of 1 and nothing strikes.
- The mild tornado has a slice and never happens: none in eleven games. A storm looks for a
  start with room for its radius in plots (`577cf8`), and a storm of one plot has none.

With no number fitted, the roll alone names 242 of the 265 disasters before the
first climate point, and the other 23 all fell in the slice next to the right
one. It gives none, or one the game can fail to place, on 206 of the 207 turns
without a disaster. The 74 turns with only a forest fire are left out: the log
does not tell a new fire from one that spread.

CIVVIS read the rows as budgets for the whole map and rolled each class apart.
Real games had 183 floods in 522 logged disasters, 24 simulated ones 60 in
2,250.

**Volcanoes** all start asleep. A roll of 0 in `turns / 2 / volcanoes` wakes one
that a civilization has seen, or puts one to sleep once `PercentVolcanoesActive`
of them are awake. The three volcanic Natural Wonders have rows of their own and
are always awake. The percentage counts them, and the range of the roll does not.
A world far behind wakes its volcanoes sooner: take the percent still missing
times the volcanoes seen, and from 200 on the range is divided by that number's
hundreds. With 5 volcanoes seen, none awake, 500 turns and Moderate's 70% that is
350, and the range is 16 and not 50. This is the "sometimes halved" range of the
logs, read in the library on 2026-12-26 (`6454d0`, `f92c20`) after a visitor
reported it. CIVVIS never divided it, put a volcano to sleep only above the
percentage, and counted the wonders in the range and not in the percentage.

**Storms** last three turns. On the second and third each spends its `Movement`
of 8, one at sea and two on land, with its `Hexes` of ground under it at each
step. It strikes a tile once, however often it passes, over the two turns it
moves; the ground it formed on it can strike again. The game rolls every damage
row of the event once a tile struck, and in 102 of the 104 logged turns whose
only disaster was one storm the rolls come to exactly that. Of 74 hurricane turns
41 covered eight tiles; a storm on land mostly covers four. The way is
the Earth's wind belts: west in the tropics and past the sixtieth parallels, east
between, each step drawn 2:2:1 between the belt's wind, the one leaning to the
pole (to the equator past the sixtieth), and the third. Within five degrees of the
equator there is no third and the two are even, by the `PrevailingWinds` rows. All
930 logged steps away
from the rows where belts meet go the belt's way. CIVVIS moved a storm one tile a
turn on a heading drawn at random.

On its last turn a storm strikes with half its chances, in whole percents rounded
down: a Category 4 hurricane pillages an improvement 25% of the time and not 50%,
a district 7% and not 15%. That holds for every row of `RandomEvent_Damages` and
`RandomEvent_Yields` and for all four storms; the HP a unit loses is the same. The
one chance left whole is `CoastalLowlandPercentage`. (Library, `57ba70` and
`5783d8`, 2026-12-26.) CIVVIS struck at full strength on all three turns.

A storm starts on any plot of its `RandomEvent_Terrains`. A hurricane's one row is
Ocean, and on two maps seen whole the roll for its start is out of 1,585 and
1,674, their deep Ocean plots exactly. CIVVIS let one form on the Coast too. A
drought's rows are Grassland and Plains; ours could start on any open land.

**A storm of nineteen plots asks for two plots of its ground together**, off the top and
bottom rows of the map (`577cf8` with `57c4f4`): the game looks for room for the storm's
radius in plots, which is 2 for those and 1 for the storms of three and seven. A Category 5
had 129 and 145 places fewer than a Category 4 on those two maps, and on 60 others seen
whole 132 to 163 plots of Ocean lie on an edge row or alone. CIVVIS let every storm start on
one plot.

**A flood covers its river's whole floodplain**, so the map now keeps which
floodplain belongs to which river (`WorldMap::floodplains`). One game's 14
rivers made eight patches of touching floodplain.

**A drought** lies on a plot and the six around it, and starts only where all seven could
hold it ("Pick Drought Start Plot", `5791e4` in the library, and `579108`): Grassland or
Plains, flat or Hills, with no feature, no river along it and no sea beside it. A lake is
no hindrance. The logs show it since a drought's plots lose 1 Food together and get it
back together. Of 245 such falls 222 have seven open plots of Grassland and Plains, and on
210 of those no plot had a river or the sea at the end of the game. On 53 maps seen whole
29 to 193 plots have seven open ones and only 4 to 48 keep clear of river and sea as well.
CIVVIS let a drought start on any open plot of the two, and laid it on whatever land
without a feature was around.

- **Nobody builds or repairs a Farm in a drought**, nor any other improvement a drought
  plunders: both orders ask (`573934`), with texts of their own ("This improvement cannot
  be built while a drought is in progress"). CIVVIS allowed both.
- Two droughts may share ground: the library does not look for one that is already there.
- It leaves out plots a storm lies on. 🟡 Whether that is where the storm stands or all it
  has covered is not read; CIVVIS takes the first. `Spacing` 15, of droughts and of storms,
  goes into a number that nothing reads.

**Meteors are on the wheel too**, with `OccurrencesPerGame` for a Standard map's tiles, so
at Moderate a whole game has 4.5 on a Small map and 1.5 on a Duel one. CIVVIS dropped
exactly six in every game, on a roll of its own. 1,200 logged games, 1,176 of them on these
two maps, for the turns each ran:

| Map | Games | Meteor Sites seen | Due, on the part of the map seen | At six a game |
|---|---|---|---|---|
| Small | 769 | 1,487 | 1,702 | 2,268 |
| Duel | 407 | 365 | 325 | 1,290 |

A site someone took before the seat saw it is missing from the count. One falls on any plot
of its `RandomEvent_Terrains` in nobody's land that a unit could walk on (`579f9c`):
27 of these stood on a Geothermal Fissure, 13 on Volcanic Soil, one on the Chocolate Hills,
and four took the place of a Tribal Village and two of a Barbarian Outpost, where CIVVIS
let none fall.

## Closed: one floodplain to a river

`FeatureGenerator.lua:96` calls `TerrainBuilder.GenerateFloodplains` with a
least size of 4 and a most of 10. The call is compiled, so the rule was read off
the maps of 80 recorded six-player games on 2026-12-24. The code is
`crates/civvis-mapgen/src/mapgen/floodplains.rs`.

- List a river's banks from its source down, each plot where the river first
  meets it, and read the list from the mouth up. At the source, where both banks
  are new, the plot north or west of the edge is first.
- The first four or more plots in a row that are flat Grassland, Plains or Desert
  are the floodplain. It stops at ten plots.
- A river has one floodplain or none. A tributary is a river of its own, and
  ground its main river has flooded counts towards its stretch.

| Recorded rivers seen whole | laid by this rule, plot for plot |
|---|---:|
| no tributary | 628 of 634 |
| one tributary | 70 of 78 |

CIVVIS flooded every flat Desert plot on a river, and 18% of the Grassland and
Plains with no regard to the river.

| Flat ground on a river | Live | CIVVIS before |
|---|---:|---:|
| Grassland | 48% | 21% |
| Plains | 39% | 14% |
| Desert | 46% | 100% |

## Closed: a Dam holds its whole river, and the first one finished takes it

A Dam's text: "Prevents damage from flooding of this river", and "only one may be
built along each river's floodplain (whichever player completes one first)". The
Great Bath's: "The Floodplains tiles along the river containing the Great Bath
are now immune to Flood damage". Read against 330 logged games on 2026-12-25.
The code is `src/game/city/rivers.rs` and `Game::resolve_flood`.

**What it protects.** 9,189 tiles of a city's floodplains that held an improvement
or a finished District when the river flooded. A patch of touching Floodplains
stands in for the river, which the logs do not name:

| A finished Dam or the Great Bath | tiles | pillaged |
|---|---:|---:|
| none on the patch | 6,520 | 10.1% |
| none on the patch, one elsewhere in the same city | 735 | 6.4% |
| on the patch, same city | 660 | 0.8% |
| on the patch, same player | 919 | 1.3% |
| on the patch, another player's | 355 | 2.3% |

CIVVIS kept a city's floodplains whole by the city's own Dam or Bath, on whatever
river, and left the rest of the river to the flood. The river now keeps all of its
floodplain, whoever owns it. All of it takes half the silt too, which the texts
say and no log tested. The Bath's Faith goes to its own city's tiles, as its text says.
A Spy who breaches a Dam sends no flood: see "What a Spy's mission leaves behind".

**How many.** 185 pairs of finished Dams stand on rivers that join. For 176 of them
a tributary ends on the way from one to the other or beside one of the two, and a
tributary is a river of its own (above). CIVVIS took every river that joined for
one and refused all of these.

**Who gets it.** CIVVIS gave the river to the first foundation. The menu of each
city of ours names every tile the game lets it lay a Dam on. Over all games, on
floodplains with two sides on a river and no resource:

| Dams on the patch | tiles | offered |
|---|---:|---:|
| none | 1,088 | 987 |
| another player's foundation | 68 | 60 |
| a foundation of our own | 19 | 2 |
| another player's, finished | 66 | 28 |
| our own, finished | 17 | 2 |

So a rival's foundation takes nothing, and a player's own keeps their other cities
off the river. (A patch can hold several rivers, which is why a finished Dam leaves
some of its tiles open.) On civvis-20261223T073909Z two players had foundations on
one patch of eight tiles from turn 113. On turn 125 the second one's Dam was
finished, and the first one's foundation was gone.

**Two sides.** Of 470 such tiles with one side on a river or none, one was offered.

Not known: what becomes of the work in a foundation that lost (CIVVIS: gone; a lost
Wonder leaves half).

## Closed: the tests a start site has to pass

Read against `AssignStartingPlots.lua` on 2026-12-24 and checked against the
first turn of 665 recorded games, all of them different starts.

`__SetStartMajor` walks a region's plots best first and takes the first that
passes every test below, in this order. Where none does, it takes the best of
those that got furthest. CIVVIS took bare Grassland and Plains by its own score
and asked none of it. The code is `crates/civvis-mapgen/src/mapgen/starts/sites.rs`.

**What "best" means** is `StartPositioner.GetPlotFertility`, which is read in
[the next section](#how-the-land-is-dealt-among-the-starts-2026-12-25). CIVVIS
does not move a start afterwards to even out the regions, which the game's
Standard start positions do not do.

| Test | Major | City-state |
|---|---|---|
| A luxury | within 2, unless the map holds more seats than its size is made for | none |
| Water | a river, a lake, an Oasis beside it, or the sea | none |
| Poles | not in the top or bottom 15% of rows | not in the southernmost row |
| Impassable plots beside it | at most 1 | at most 3, or 5 on a water map |
| Water plots beside it | at most 2 | at most 4 |
| Water and impassable together | at most 3, not asked on a water map | at most 5, the same |
| Desert and Snow, its own plot included | at most 2 and 1 | Snow at most 2 |
| Natural Wonder | none within 2 | none within 3 |
| Its own resource | none, or a bonus resource, which is removed | the same |
| Its own feature | anything but an Oasis | the same |

The water maps are Small Continents and Island Plates, and Fjords and Water
World here, which the game does not have.

| Major starts | Live | CIVVIS before | CIVVIS now |
|---|---:|---:|---:|
| no fresh water and no coast | 0 of 982 | 8% | 1 of 720 |
| 2 or more impassable neighbors | 0 | 4% | 1 |
| no luxury within two plots | 16% of 528 | 31% | 12% |
| no luxury within the script's square | 1% of 528 | | 0 of 718 that pass |
| on Hills | 55% | 21% | 60% |
| on Woods, Rainforest, Marsh or another feature | 63% | 0 | 67% |

CIVVIS now is 120 worlds of Continents at Small; before it was six stock scripts, 12
worlds each. Of those 720 starts 718 pass every test, and so do 1,006 of 1,008 on
Pangaea, Small Continents, Island Plates, Inland Sea, Lakes, Seven Seas and Water
World, 24 worlds each.

**"Within 2" is not two plots.** The scripts walk `dx` and `dy` from -2 to 2 and hand
`Map.GetPlotXY` the range as well, and the library does not read it
(`GetPlotXYWithRangeCheck` does). The walk is over a slanted square of 25 plots, two
corners of which lie four plots off. Luxuries, Natural Wonders, start biases and the
gifts of Balanced and Legendary are all looked for that way (2026-12-26). In 77 of 528
recorded starts the only luxury of the square is in those corners, and 5 have none in
it at all. (The 2% this table gave for no luxury within two plots does not come out of
the same logs: it is 14% of the 350 starts whose surroundings were all seen on turn 1.)

**A start that fails is left as it lies.** `return pFallback` gives the best plot of a
region with none that passes, and neither removes the resource under it nor adds
Production. CIVVIS did both. `Tilted_Axis.lua` hands over no polar rows, and the test
compares with nothing, so there no plot passes and every start is one of these.

**Production is topped up and Food is not.** A major that passed every test, and
whose six neighbours pay less than 5 Production between them or 2 at best, is
given one Stone, Deer or Copper beside it. The script means to do the same for
Food under 7, or 3 at best. It never does: `__AddFood` compares a row's `Index`
with a `Hash`, so its list of resources is always empty. The recorded starts say
the same.

| Recorded starts | with such a resource beside them |
|---|---:|
| short of Production | 125 of 143 |
| not short of it | 19 of 158 |
| short of Food | 89 of 238 |
| not short of it | 26 of 89 |

🟡 The Secret Societies mode puts a Ley Line within two plots of each major
(`__AddLeyLine`). CIVVIS does not.

## How the land is dealt among the starts (2026-12-25)

`StartPositioner` is compiled, and is read here in the installed game's own
library. The order `table.sort` leaves equals in is read in its executable, and
the rest in `AssignStartingPlots.lua`. CIVVIS grew one region a seat out of each
landmass and drew a plot by odds taken from recorded starts. The code is
`crates/civvis-mapgen/src/mapgen/starts/regions.rs`.

The library finds the edges of a stretch of land in one pass over its plots, row by
row, and lets each plot move one edge at most, the western or eastern one first
(`b089c8`). So a last row whose every plot also makes the land wider is counted in
its worth and stays outside its edges. CIVVIS follows that since 2026-12-26. It
changed one of the 54 worlds the tests pin.

The land itself is this engine's own on purpose: its numbers come from another
random generator (xoshiro256++, the game has a linear congruential one), so a Civ VI
map seed gives another map here. Nothing in the rules hangs on it.

**What a plot is worth.** Two for each point of its own yields and one for Gold,
its resource's yield counted, seen or not. On top: 2 for fresh water, 1 for a river, 1
for each Mountain beside it, 1 beside a Natural Wonder, 5 for a luxury and 5 for a
strategic resource that shows within one era of the start (Horses and Iron in an
Ancient one). Tundra takes 5 off. Snow, a Mountain and any plot beside Ice are
worth nothing.

**How the land is cut.**

1. Plots are added up by continent and landmass. Land under a floor is no
   civilization's: 300 on Pangaea, 200 on Inland Sea, 175 on Primordial, 150 on
   Continents and most others, 110 on Small Continents and Seven Seas, 85 on
   Island Plates. City-states take land from 50 up, 25 and 5 on the last three.
2. Each seat goes to the land with the most worth for each seat it would hold.
3. Land with more than one is cut across its longer side in two or three, and so
   on by a fixed table until no part holds more than one. Five seats are cut six
   ways, seven eight, and ten to twelve twelve.
4. The richest parts get the civilizations. The poorest of those settles first.

**Which plot of its part.** The best, by worth less up to a tenth for its rows
from the middle and a tenth for its columns, that passes
[the tests](#closed-the-tests-a-start-site-has-to-pass). Nothing within four plots
of a cut is worth anything. For a cut between west and east the library compares
the plot's *row* with the cut's column, so on most eastern parts no plot is worth
anything, and the first in the sort's own order that passes is taken. CIVVIS does
the same.

**City-states** are dealt every part over again and the poor land besides, by
what it is worth once ground near a civilization is written down. The library
halves that zone again for each start it asks after: 3 plots about the first, 1
about the second, none from the third on. They take the plot that is worth most
in itself. On a water map they may stand 6 plots from a civilization, not 7.

| Continents, Small, six civilizations and nine city-states | Live | CIVVIS |
|---|---:|---:|
| Worlds | 228 | 120 |
| No better ground within three | 52% | 57% |
| Nearest rival Capital: 10%, median, 90% | 11, 13, 18 | 11, 13, 18 |
| Nearest city-state: median, 90%, most | 8, 10, 19 | 7, 10, 19 |
| City-states 5 plots or less from another | 2.7% of 1,538 | 2.8% of 1,080 |
| City-states 6 plots or less from a civilization | 5.2% of 1,543 | 0.6% of 1,080 |
| Civilizations that are the nearest to no city-state | 16% of 504 | 16% of 720 |

The best-ground row asks whether any plot within three that passes the same tests
is worth more. By chance it would be 15%. The distances live are between Capitals,
and between starts here; a Settler that walks before it founds is the likely cause
of the 5.2%. The live rows about the nearest city-state are from the 84 games with
all fifteen seen. CIVVIS used to promise every civilization its share of the
city-states, which the game does not.

🟡 On Island Plates, Small Continents and Water World about a quarter of the
city-states stand at the 6 plots that a water map allows.

🟡 A site under four plots from another start is never taken, as no city could be
founded there; the game takes one where a part has nothing better. 🟡 More than 24
seats on one land are cut in thirds, where the game's table ends. 🟡 A globe with no
chart has no rows to cut by, and keeps CIVVIS's own division with the plots ranked
by worth.

**Kupe opens at sea** (`Leaders_XP2.OceanStart`): all 9 of his recorded starts.
Eight of them have open water three plots every way. The ninth map, a Pangaea, had
no such place. CIVVIS dealt him land. Now he takes no part in the
division, and is placed last (`PlaceOceanStartCivs`, `crates/civvis-mapgen/src/mapgen/starts/at_sea.rs`):
of the plots with open Ocean three plots every way, the one farthest from every
other civilization. City-states are not asked after. A map with fewer than eight
such stretches of Ocean gives him land, and so do CIVVIS's own Tenins Ball with
four seats, a globe with no chart and a board smaller than Duel. True Start Earth
keeps him in New Zealand. 🟡 Of plots equally far the library's sort may take
another than the first. That he goes farthest from the others was read in the library
and not checked against the logs.

## Seven Seas, Continents & Islands and Primordial (2026-12-25)

Three more of the game's map types, each of them in the league's pool
([COMPETITIVE.md](COMPETITIVE.md#the-leagues-maps)), drawn by their own scripts
from `DLC/Expansion2/Maps` on the same port (`crates/civvis-mapgen/src/mapgen/shipped`).

| Script | Land | After it |
|---|---|---|
| `Seven_Seas.lua` | a grain-3 fractal at 56%, land where the field lies *under* the cut, then an island layer at 85% | as Small Continents |
| `Continents_Islands.lua` | Continents' own land, rift and all, then island layers at 82%, 87% and 95% | relief one step younger than the World Age asked for |
| `Primordial.lua` | a rifted fractal at 72% with lone peaks and hills in its sea, then island layers at 72%, 81%, 90% and 99% | its own World Age numbers, climate, volcanoes, lowlands and features |

Primordial changes what the shared passes do, and those changes are ported too:

| | Shared | Primordial |
|---|---|---|
| Land plots for each volcano, at New, Standard, Old | 150, 250, 300 | 25, 37.5, 50 |
| Marsh, of land; Rainforest, of the tropics; ice, of the map | 3%, 40%, 15% | 9%, 60%, 10% |
| Snow, Tundra and all-Grass latitudes; Plains | 0.8, 0.65, 0.1; 50% | 0.85, 0.75, 0.05; 56% |
| Coastal lowlands | 45% of the flat coast; none beside a lake | 68%, and a lake's shore counts and is preferred |

What they come to at Small and Standard World Age, over 20 worlds each, flat then
globe. Continents is there to compare with:

| | Land | Hills, of land | Mountains, of land | Volcanoes a world |
|---|---:|---:|---:|---:|
| Seven Seas | 60%, 58% | 30%, 30% | 11%, 12% | 10, 9 |
| Continents & Islands | 45%, 46% | 31%, 30% | 8%, 9% | 8, 8 |
| Primordial | 47%, 46% | 39%, 39% | 8%, 9% | 28, 25 |
| Continents | 34%, 39% | 26%, 27% | 8%, 9% | 6, 7 |

A flat Seven Seas world has 5 to 13 separate seas.

Two things the scripts do not say. Seven Seas asks for its layer of tiny islands
at `95 + water_percent`, where Small Continents adds a modifier of the same name;
that is the 151st percentile, so the layer never lays an island. Primordial adds
its High sea level modifier at Standard and leaves it out at High. Both are ported
as they run.

The shipped Lua drew 324 further worlds of all nine scripts, over four sizes and
the three World Ages, and the port drew each of them plot for plot
(`tools/civ6_map_script_golden.py sweep`). The committed fixtures now hold every
script at New and Old as well.

On a globe the polar caps of all three are open sea. Seven Seas is the one where
that is a choice: two plots in five of its first and last rows are land.

## Tilted Axis (2026-12-25)

`Tilted_Axis.lua` draws a flat map with four edges and a pole in its middle.
CIVVIS builds it flat whatever shape is asked for: a globe tipped over is the
globe it was. The script brings its own copies of most shared passes, and each
measures from the middle plot instead of from the middle row
(`crates/civvis-mapgen/src/mapgen/shipped`, `Rows::round_a_pole`). `H` is the map's height:

| | Tilted Axis | Shared |
|---|---|---|
| Open sea | within `H / 8` of the pole, but for small islands | the first and last rows |
| Equator | the ring `H / 2` from the pole; cold inside it, and again in the corners | the middle row |
| Rainforest | within `H / 9` of that ring, 42% of the ground there | the same reach of the middle row, 40% |
| Woods, Marsh | 20%, 2% of the land | 18%, 3% |
| Reefs | 8% of shallow water, thinning out away from the pole | 9%, thinning out away from the equator |
| Ice | open water within four plots of the pole; none of it melts | a band along both edges, in eight layers |
| Oases, Geothermal Fissures | none | by the land |
| Starts | on any row but the first | not in the 15% of rows at each edge |

Two of those rows are slips in the script, ported as they run. It counts the land
in a variable of its own, so the shared pass that lays Oases and Fissures by that
count finds none. And in the seven layers of ice that would melt it never sets
which plot to freeze. What the engine does with the empty number cannot be read;
if it takes it for zero, the south-west corner plot freezes, and CIVVIS leaves
that out.

One difference is deliberate, on every script (2026-12-30): the seventh rise of
the sea melts all the ice that is left. The game stops at `IceLoss` 85, so a
seventh of its ice outlasts the climate, and so does all of a Tilted Axis
world's.

So is the order (2026-12-30). The game melts its layers in the reverse of the
order it froze them, and a gap the freezing left at the pole then opens outward.
Here each rise takes as much ice from each pole as its layer had there, and
takes it from the equator's side: whatever is nearer the equator goes first.

And so is what the ice may cover (2026-12-30). The game's ice lies on the sea
and nothing else. Here each pole of a generated world has an even chance of a
landmass under its ice, from 30% to 70% of the cap in size. It is not on the
map, in the page or in what an agent is told until the ice above it melts, and
it keeps a tile of water from all other land, so no coast gives it away. Then it
is bare tundra of no continent, with a coast round it, open to walk on and to
settle. The Earth maps have none, for what is under their ice is known, nor do
mirror worlds. The land is drawn last and from a copy of the random stream, so
a seed makes the world it always made.

Over 20 Small worlds at Standard World Age, as the script hands them over: land
46% of the map (Continents 35%), Hills 27% of the land (24%), Mountains 6% (7%),
Snow and Tundra 20% (13%). Volcanoes, lakes, rivers, cliffs, coastal lowlands and
resources are the shared passes'.

The shipped Lua drew five fixtures and 36 further worlds, over four sizes and the
three World Ages, and the port drew each of them plot for plot.

## Highlands, and rivers walked up from the sea (2026-12-25)

`Highlands_XP2.lua` (the Byzantium & Gaul Pack) is land from edge to edge, cut
from three fractals: one for lakes and small seas, 15% of the map, one for
heights, whose top quarter is Mountain and next third Hills, and one that opens
the ranges with passes of Hills. No plate is laid and no lone peak raised. The
script never reads World Age. Majors keep off the 5% of rows at each pole, where every
other script keeps them off 15%, and the sea is dealt as few luxuries as Inland
Sea's.

It lays its rivers with functions of its own, and `InlandSea.lua` carries the same
ones. CIVVIS had given Inland Sea the rivers every other map has:

| | Every other script | Inland Sea and Highlands |
|---|---|---|
| Starts | in the hills, 4 plots clear of any river | where it meets the water, 5 plots clear of any other mouth and not beside a Mountain |
| Runs | down to the sea or into another river | inland, for `8 + 3 * map size` sides and on to a Mountain, or half as long again |
| Faces | any way | south in the west half and north in the east, west in the south half and east in the north |
| Ends | one mouth to a river | at any water it meets, so some have water at both ends |

(`crates/civvis-mapgen/src/mapgen/shipped/sea_rivers.rs`.) What that comes to at Small, flat, over 20
worlds each:

| | Land | Hills, of land | Mountains, of land | Volcanoes | Rivers | River sides | Land beside a river |
|---|---:|---:|---:|---:|---:|---:|---:|
| Highlands | 86% | 51% | 14% | 22 | 33 | 418 | 15% |
| Inland Sea | 82% | 25% | 11% | 14 | 10 | 158 | 6% |
| Inland Sea before | 83% | 25% | 11% | 14 | 11 | 1,021 | 35% |
| Continents, to compare | 34% | 27% | 10% | 7 | 13 | 234 | 21% |

`InlandSea.lua` is also the one script that never marks coastal lowlands, so a
rising sea takes nothing there. CIVVIS had marked them and no longer does.

Three slips in those functions are ported as they run: a turn is judged by a plot
the river has left behind, the first river of a world is not one the others keep
clear of, and the Mountains it heads for are the script's own and not the ones
raised along the continents' seams. Where a river runs into water from behind, the
script also marks one side of the water; CIVVIS leaves that side off. 🟡 The order
Lua walks its table of directions in decides which plot gets which dice, and is
read off Lua 5.1.

The walk goes by the points of the compass, which a globe does not have, so on a
globe and the other shapes both maps keep the rivers every other map has.

The shipped Lua drew ten fixtures and 72 further worlds of the two scripts, over
four sizes and the three World Ages, with their rivers, and the port drew each of
them plot for plot and side for side.

## World Age (2026-12-25)

CIVVIS rolled every world at Civ VI's Standard World Age. `--world-age
new|standard|old` now gives each script the number its own file gives it:

| | New | Standard | Old |
|---|---:|---:|---:|
| Island Plates | 3 | 2 | 1 |
| Continents, Pangaea, Small Continents, Inland Sea, Lakes, Seven Seas, Continents & Islands, Tilted Axis | 5 | 3 | 2 |
| Primordial | 7 | 5 | 3 |
| Highlands, for its Volcanoes alone | 5 | 5 | 5 |

What that number does was already here (`crates/civvis-mapgen/src/mapgen/shipped/mod.rs`), held at the
middle column. It widens the two bands of the hills field and lowers the cuts for
Mountains and their foothills, multiplies the tectonic plates by 1.5 on New and
0.75 on Old, and sets land for each lone peak (`8 + 3 * age`) and each Volcano
(`(8 - age) * 50`). Lakes sets its own age for the ground, so there only the
Volcanoes follow the setting.

20 six-player worlds for each, flat; a globe reads alike:

| | Hills, of land | Mountains, of land | Volcanoes a world |
|---|---:|---:|---:|
| Continents: New, Standard, Old | 33.8%, 25.2%, 21.0% | 8.1%, 8.4%, 9.4% | 9.3, 6.2, 5.5 |
| Pangaea: New, Standard, Old | 36.8%, 27.5%, 22.4% | 8.4%, 8.3%, 8.1% | 10.5, 7.1, 6.2 |

A new world has no more Mountains than an old one: it has more ranges and fewer
lone peaks.

CIVVIS's own world types take the same changes to their own cuts. Earth's ranges
are real and an arena has none, so neither follows the setting. The lobby's fourth
choice, Random, is not offered. Standard is the default and its worlds are the same
as before, seed for seed. No recorded game was played on New or Old, so those two
rest on the scripts.

## Balanced and Legendary starts (2026-12-25)

Civ VI's Start Position has three settings, and CIVVIS played only Standard.
`--start-position balanced|standard|legendary` now takes all three, by
`AssignStartingPlots.lua` (`crates/civvis-mapgen/src/mapgen/starts/sites.rs`, `starts/gifts.rs`).
Standard is still the default, and its worlds are the same as before, seed for
seed.

**Balanced** asks more of a major's site (`__GetValidAdjacent`) and changes the
ground around it (`__AddResourcesBalanced`):

| | Standard | Balanced |
|---|---:|---:|
| impassable plots beside it, at most | 1 | 0 |
| water plots beside it, at most | 2 | 1 |
| water and impassable together, at most | 3 | 2 |
| Desert, Snow, its own plot included, at most | 2, 1 | 1, 0 |

- **One resource within three plots is taken away.** `__RemoveBonus` means a bonus
  resource, but it searches the list of all of them in table order. So a start
  with no bonus resource in reach loses a luxury. Bananas, the first row, are
  never taken, because `ipairs` starts at the second.
- **Each strategic resource of the opening era and the eras beside it is laid,**
  within two plots where one of them can take it, or else three. From the Ancient
  era that is Horses and Iron (`RevealedEra` files Iron under Classical). One that
  is there already makes no difference: `__FindSpecificStrategic` compares a
  `Hash` with an `Index` and never finds it.
- **No luxury and no bonus resource is added.** The script has a loop for each,
  which runs while the fertility of the start's own plot is at least 250 or 75.
  A plot's fertility is [twice its yields and at most 15 more](#how-the-land-is-dealt-among-the-starts-2026-12-25),
  so it never comes near either. This is not checked against a recorded Balanced
  game.

**Legendary** keeps Standard's tests, asks for no distance from a Natural Wonder,
lays the same strategic resources, and means to share out three luxuries and five
bonus resources. No luxury is ever laid: `__AddLuxury` draws from the luxuries
nearby, lists them with the same mistaken comparison, and so has an empty list. The
script counts both over all the starts together and turns every luxury still to give
into two bonus resources, for each start again. So the first gets eleven and every
other six. A start with two continents within four plots takes one off the luxuries,
for itself and all after it; water counts as another continent there
(`GetContinentType` is -1). CIVVIS had laid the luxuries (2026-12-26).

Neither setting reaches a True Start, a mirrored world, a Portals world or an
arena, which place their starts by rules of their own. A globe has no west to
walk from, so its plots are tried in the order of its lattice.

Over 360 starts on six-player Continents, Horses and Iron are both in reach of 7%
at Standard, 96% at Balanced and 94% at Legendary. The rest have no plot that can
take one.

## Closed: Tribal Villages and the wonder buffer

Read against the shipped `DLC/Expansion2/Maps` scripts on 2026-11-09.

`__NaturalWonderBuffer` refuses a site with a wonder within
`START_DISTANCE_MAJOR_NATURAL_WONDER` 2 or `START_DISTANCE_MINOR_NATURAL_WONDER`
3, that distance included. CIVVIS allowed a wonder at exactly that distance. The
Legendary Start setting skips it, here too.

**Tribal Villages** now follow `AddGoodies` and `CanPlaceGoodyAt` in
`MapUtilities.lua`, run last as the scripts run them. CIVVIS had rolled 2.5% of
land before resources and starts existed, and refused rivers.

| Rule | Shipped | Live (193 villages, 47 games, revealed plots) |
|---|---|---|
| Density | `TilesPerGoody` 128 over every plot walked, water included, then a coin flip | a floor only, the export is revealed plots |
| No resource | `plot:GetResourceType() ~= NO_RESOURCE` refuses | 0 on a resource |
| Features | `Improvement_ValidFeatures`: Woods, Rainforest, Marsh, the three Floodplains | those, plus 1 on Volcanic Soil an eruption left later |
| Rivers | no rule | 34 on a river |
| Other villages | `GoodyRange` 3, walking `dx` and `dy` from -3 to 2, so some plots at 3 are not checked | nearest neighbour never under 3, 14 at exactly 3 against 60 at 4 |
| Starts | `dx` and `dy` from -3 to 3 with a range of 4, every start plot | not censused |

### What a village gives (2026-12-24)

The game logs two rolls for each village, "Choosing a Goody Hut Type" and
"Choosing a Sub Type", with the range of each. CIVVIS drew the seven kinds of
reward evenly every time. In two logged games 20 villages have a known finder,
and all 20 pairs of ranges follow from these rules:

| Rule | In the log |
|---|---|
| A kind weighs 800, and half as much each time that player has had it | first villages 4,000 to 5,600, then 400 less for each kind had; no player of eight got one kind twice |
| A kind with nothing to give today is left out | 800 less while no city-state is met, before the Governor and Favor rewards open |
| No healing for a healthy finder | kind Military out of 75, not 100 |
| No Trader without a free Trade Route slot | kind Survivors out of 75 for two players whose one route was running |
| A village swallowed by borders has no finder | kind Military out of 20, no Survivors |

**No strategic resources before one is revealed** (2026-12-25). The two columns of
`GoodyHutSubTypes_XP2` are `CityState`, set for the Envoy, and `StrategicResources`,
set for the resources. We had the first and rolled the second for a player with
nothing revealed, who then got nothing. 🟡 The logs lean this way and do not prove
it: in 306 villages of 330 games the state one turn later shows nothing gained in 4
of the 106 found before any was revealed, where about 8 would show nothing if the
roll were wasted on them; and Horses came in 5 of the 200 found after.

The rest is read in the library (`985080`, `985618`, `986088`; 2026-12-26), since no
logged kind weighs less than 200:

| Rule | CIVVIS had |
|---|---|
| The halving goes on to a floor of 1 and rounds at the end: 800, 400, 200, 100, 50, 25, 13, 6, 3, 2, 1 | cut each half down: 25, 12, 6, 3, 1 |
| Healing is offered to a finder that lacks 25 hit points or more | to any that was hurt |
| Experience is offered to a unit that can still earn it and has no promotion waiting | to any fighting unit |
| A Trader is offered with fewer routes running than the player may run. One standing idle does not count | idle ones counted |
| A Relic is offered with a free place for it | always |
| Strategic resources need one that is revealed and not at the stockpile's cap, and are of the latest era among those | the cap was not asked |

The Epic Quest's reward for a cleared camp is taken to count like a village.

## Closed: major start spacing

`START_DISTANCE_MAJOR_CIVILIZATION` is **12** with `START_DISTANCE_RANGE_MAJOR`
**2**, so Civilization VI aims major civilizations 10-14 tiles apart (minors use
`START_DISTANCE_MINOR_MAJOR_CIVILIZATION` 6 and
`START_DISTANCE_MINOR_CIVILIZATION_START` 5, and there is a
`START_DISTANCE_FERTILITY_EXCLUSION_ZONE` of 6).

CIVVIS does not target a distance at all. `balanced_major_spawns` maximizes
spread — farthest-point layouts scored on separation, coverage, territory
balance and site quality — which on the tournament lobby's Standard 84x54 map
with 8 majors puts every civilization far outside the shipped band:

    major-major nearest-neighbour separation, 20 maps, 160 measurements
    min 17  max 23  mean 18.3  median 18
    within the shipped 10..14 band:  0 / 160  (0%)

Every single measurement is above the band; CIVVIS spreads civilizations about
50% farther apart than the game does. That changes the whole early game —
settling races, border friction, early aggression, and the Loyalty and religious
pressure that depend on how close neighbours sit. It is measured with
`mapdump --width 84 --height 54 --players 8 --city-states 0`, whose
nearest-neighbour separations are major-only when no minors are requested
(minors are appended after majors are placed, so major placement is identical
either way).

**Fixed.** `targeted_layout` now picks each start by how well its
nearest-neighbour distance fits the shipped band rather than by how far away it
can get, scoring the miss with `start_distance_miss` — zero inside 10..=14,
growing outside it, and counting crowding double, because two civilizations on
top of each other is a worse start than two a little too far apart. Measured the
same way afterwards:

    n = 160  min 10  max 15  mean 11.83  median 12
    within the shipped 10..14 band:  153 / 160  (96%)
    below 10: 0     above 14: 7

Zero crowded starts, a median of exactly the shipped target, and the seven
strays one tile over. `stock_map_profiles_produce_spread_and_complete_spawn_sets`
now asserts the band per start rather than a floor of six, and was confirmed to
bite by restoring the old maximizing rule (`Duel places a start 27 from its
neighbour`).

This changed every generated map, so layouts and league snapshots from before it
are not comparable.

**Where the Civilopedia and the database disagree, the database wins.** The
prose goes stale across rebalances and has been observed to be flatly wrong:
the Loyalty entry describes two penalty steps (below 75, below 25) where
`LoyaltyLevels` ships four, one per display band, and the Happiness entry
gives Ecstatic a +10% yield bonus where `Happinesses.NonFoodYieldModifier`
ships +20. Both readings were used to "correct" already-correct engine code.
Cite a table and a column, not a sentence.

## Closed: villages, camps and kills pay by game speed

2026-12-23, from 60 logged Online games: our Gold and Faith before and after
each reward. Online pays half, and the half is rounded down. The simulator paid
the Standard amount at every speed, except for God of War.

| reward | Standard | logged at Online |
|---|---|---|
| Village Gold | 40 / 75 / 120 | 20, 37 (no 120 seen) |
| Village Faith | 20 / 60 / 100 | 10, 30 (no 100 seen) |
| Village strategic resources | 20 | 10 Iron, twice |
| Camp, Prince / King / Emperor / Immortal / Deity | 50 / 45 / 40 / 35 / 30 | 25 / 22 / 20 / 17 / 15 |
| Kill, 50% of the dead unit's Strength | Galley 15, Musketman 27.5 | 7, 13 |

A kill's percentage is of the base Strength the host shows for the dead unit in
that fight, not the number on its card. That explains 36 of 36 logged kills: a
three-unit Artillery Army counts 77, a Battleship Fleet 70, and a Courser or
Warrior killed at sea its era's embarked Strength, 35 and 15. Terrain, wounds
and promotions do not count. `Game::strength_a_kill_pays_on` is that number and
`Game::one_time_yield` the speed and rounding. Native Conquest and the Boarding
and Trehsool Mukh promotions use the same modifier effect as God of War, so
they follow it; no log shows them.

Paid in full, as before: Favor, experience, Envoys and Governor titles, which
carry no speed marker. Initiation Rites' 50 Faith carries none either, and no
logged seat of ours has held it.

## Closed: Barbarian camps belong to their tribes

`Base/Assets/Gameplay/Data/Barbarians.xml` ships three tribes: `TRIBE_NAVAL`
(`IsCoastal`), `TRIBE_CAVALRY` (`RequiredResource="RESOURCE_HORSES"
ResourceRange="3"`) and `TRIBE_MELEE`. Each names the unit class it raises per
role in `MeleeTag`, `RangedTag` and `ScoutTag`. CIVVIS had one pool of every
land unit and one of every ship, so horse camps did not exist and a foot camp
could raise Heavy Chariots. `Game::barbarian_camp_tribe` and
`barbarian_tribe_pool` now apply the rows.

Measured on the 45 newest live games on 2026-11-09, 1,186 Barbarian units, by
the camp within 6 tiles of each unit's first sighting:

| | camp with Horses within 3 | camp without |
|---|---:|---:|
| horse units | 27 | 2 |
| foot units | 3 | 287 |

Horses count only once revealed, which is the likely source of the few
disagreements. Heavy cavalry was 1 of the 1,186. All 113 camps seen were clear
of resources, on open ground or on the Forest, Jungle, Marsh and Floodplains
that `Improvement_ValidFeatures` allows, so camp placement now requires both.

**Which tribe a camp gets (2026-12-25).** The game's own library asks the three
rows in turn when a camp is founded, rolls nothing, and never asks again
(`Game::founding_tribe`):

1. Naval on a landmass of fewer than 15 tiles, inland too. Elsewhere, Naval on a
   tile with more than three water neighbours that a ship can enter (Sea Ice is
   none), at least one of them not a lake.
2. Cavalry with Horses within 3 tiles that nobody owns.
3. Melee otherwise.

CIVVIS rolled one in six for any camp beside water, the shipped
`BARBARIAN_CAMP_COASTAL_SPAWN_ROLL`, which the choice does not read. It also counted
Horses that had an owner. The 831 camps in 330 logged games, by the units first seen
within 2 tiles of them (142 showed only guards and Scouts, or units of two tribes, and 4
stood on land only partly seen):

| Ground | Naval | Cavalry | Melee |
|---|---:|---:|---:|
| Landmass under 15 tiles | 6 | 0 | 0 |
| More than three open waters, one of them sea | 129 | 0 | 3 |
| Fewer, with Horses nobody owns | 1 | 65 | 2 |
| Fewer, all Horses owned | 0 | 1 | 3 |
| Fewer, no Horses | 2 | 3 | 470 |

`CityAttackBoldness`, the *Attack* bands of `BarbarianAttackForces` and the
`Barbarian City Assault` operation follow in the next section.

## What a Barbarian camp does with a report (2026-12-25)

`BehaviorTrees.xml`, `Operations.xml` and `Barbarians.xml` say what a raid and an
assault are, and the game's own library says when a camp starts one. Both were
read here. The code is `src/game/barbarians/scout_reports.rs` and `raids.rs`.

**The Scout.**

| Rule | The engine before |
|---|---|
| It reports land of a full civilization's city that holds an improvement or a district, and the city is what gets raided | the nearest city, Settler or lone unit it saw, and the raid went there |
| A Settler, a Builder or a soldier is no news, wherever it stands | each was |
| A civilization it has seen is not reported again, by any camp, for `BARBARIAN_MAX_THROTTLE_PER_RAID` 18 turns less `BARBARIAN_LOWER_THROTTLE_PER_DIFFICULTY` 3 for each level of that civilization: 9 at Prince, 3 at Emperor, none from Immortal | no pause |
| Its report waits on the camp's list until the camp can act on it, the last one first | the Scout waited beside its camp |
| A camp without a Scout raises one on the fifth turn it waits, at any speed, up to two tiles away; a new camp's first starts up to three away | a roll of one in five each turn, beside the camp |

**The camp.** Its boldness is as the section on raids says. A camp with nobody out
looks at two lists each turn:

1. Cities a raid has come home from. At a boldness of 25 (`CityAttackBoldness`) it
   sends an assault to the last of them. A camp that is not that bold does nothing,
   even with other cities to raid.
2. Cities its Scout has reported. At 10 (`RaidingBoldness`) it sends a raid.

A city that has changed hands since is struck off.

**The party.**

| | Raid | Assault | The engine before |
|---|---|---|---|
| Tree | "Raid City" | "Barbarian City Attack" | raids only |
| Melee, ranged, siege, support: to Chieftain | 1, 0, 0, 0 | 2, 1, 1, 0 | |
| Warlord to Emperor | 2, 1, 0, 0 | 3, 2, 1, 1 | |
| from Immortal | 3, 2, 0, 0 | 4, 3, 2, 1 | |
| Time to raise it, at Standard speed | 10 turns | 15 | |
| Who goes | exactly these; the camp's spare soldiers fill places and the others stay | the same | every soldier the camp had |
| At the city | until more than 10 turns have passed, at any speed, or until it has pillaged twice (each scores 5, "Barbarian Raid Check" wants 10) | until it or the city falls | 10 turns |
| Then | walks home; once one of them is beside the camp and all are within 4 tiles, the city goes on the first list | | ended at the city |

The siege place is a Catapult or its successors for a Melee tribe, heavy cavalry for
a Cavalry one and a ranged ship for a Naval one. Only the Melee tribe has a support
unit, the Battering Ram. A class the Barbarians have no unit of yet is left out.

The level is that of whoever owns the city: a person's own, a computer player's the
game's (`Game::barbarian_level_against`). A raid that sets out on the Scout's word at
once is sized at Prince if a computer player owns the city; one off either list is
not. A game nobody sits at plays the Barbarians' own level (`barbarian_difficulty`)
against everybody, because its seats all play Prince, and so does a tournament.

Different Barbarian units one seat has seen, live / simulated: 196 logged games on six-player
maps, one seat each, against 24 simulated ones on the same setting (144 seats,
Continents, Online, Deity):

| By turn | Land soldiers | Ships | Scouts and their successors | Seats that met siege, support or heavy cavalry |
|---|---:|---:|---:|---:|
| 20 | 1.8 / 2.2 | 0.3 / 0.3 | 1.3 / 1.8 | 0% / 0% |
| 60 | 9.0 / 9.7 | 2.0 / 1.4 | 3.0 / 5.1 | 4% / 0% |
| 100 | 14.6 / 15.0 | 3.8 / 3.7 | 4.2 / 7.0 | 12% / 6% |
| 150 | 22.9 / 20.5 | 6.3 / 7.4 | 5.6 / 9.6 | 24% / 6% |

🟡 A seat still meets more Scouts here than in the game, and fewer city assaults reach
it. Neither has been explained.

One thing is ours. A party still on the road, or still on its way home, after 15
turns is given up, because the trees set no limit.

## What a Barbarian camp raises, and when (2026-12-28)

Read in the game's own library (`Barbarian::Instance::OnTurnActivate`,
`CreateUnits`, `SetWarriorSpawnRate`, `OnUnitDied`; `Barbarian::Manager::DoTurnActivate`,
`AcquireTechsAndCivics`, `OnCombatOccurred`) and held against 117 logged games. The
code is `src/game/barbarians/camp_recruits.rs` and `src/game/barbarians.rs`. Reported
in #12155.

| Rule | The engine before |
|---|---|
| A camp has one clock. Its count goes up by one a turn; when it reaches the camp's rate it starts again and the camp raises one unit at most | one clock for spare soldiers and one for a raid, so two soldiers could come on one turn |
| The unit is somebody the party lacks, melee before ranged before siege before support, the next role if one cannot be raised; failing all, a spare, if the camp has fewer than five | the first role short, or nobody; the spare came besides |
| A raid sets the rate to two turns and the end of the gathering sets it back. The count stays, so a camp that raised nobody for two turns is ready at once | the raid's first soldier came on the next turn |
| Of the class it wants it raises the unit of the highest Combat Strength. Ranged Strength is not asked | the best of three draws, by the higher of the two strengths |
| The guard is the strongest anti-cavalry unit the Barbarians know | the strongest of the world's era |
| What half the living civilizations know the Barbarians learn at the start of their turn, civics too, and keep | counted again each time, so a death could take it back; no unit that needs a civic (the Privateer) |
| Boldness moves when a unit dies: -10 for any of the camp's but a Scout, -5 for a Scout, +15 for one it kills. The guard counts as any other | a blow on the guard that killed nobody cost 30; the guard's own kills and death counted for nothing |
| A world three camps short of its number has none yet: a third of three is rounded down | one |

In the logs, 9,835 units of 117 games: none is weaker than one of its class the same
game raised before, and 549 are stronger than the last. `BARBARIAN_NUM_RANDOM_UNIT_CHOICES`
3 and `BARBARIAN_BOLDNESS_PER_CAMP_ATTACK` -30 are shipped, and nothing in the library
reads either.

🟡 Two of the game's named tribes differ from the rest and here all are alike:
`BARBARIAN_NAVAL_2` raises only ranged ships, and `BARBARIAN_NAVAL_3` raids from a
boldness of 100.

## What the guard of a Barbarian camp does (2026-12-28)

`Defend Camps` stands third on the Barbarians' list of tactics, above every ordinary
attack, and it is the guard's alone (`AI::Tactical::PlotCampDefenseMoves`,
`ExecuteCampDefense`). CIVVIS had the guard fortify and never strike. The code is
`src/ai/camp_guard.rs`.

- It minds soldiers the Barbarians see within `BARBARIAN_DEFENSE_ALL_UNITS` 4 tiles of
  a camp, and those that shoot also up to `BARBARIAN_DEFENSE_RANGED_UNITS` 1 tile
  beyond their own range (`AI::Targets::PrioritizeUnitsNearCamps`).
- It weighs up to six places to strike each of them from, no farther than its next
  turn. A blow is out of the question if what it costs the guard, with what the enemy
  would do to it there in turn, is all the health the guard has.
- From the camp itself it takes any blow left.
- It comes out for a kill it can make this turn, if that is the only enemy in reach.
- When somebody in reach shoots, it goes for the shooter, or strikes wherever that
  costs it no more than being struck there would.
- Of several it takes the one that does the most damage, or the first from the camp.
  With none it walks back to the camp.

🟡 In the game the guard also joins an ordinary attack that another soldier of the
Barbarians has opened. Here it does not.

## How a Barbarian Scout looks for cities (2026-12-25)

The Scouting tree of `BarbarianTribes` only takes a Scout home with its news. Until
it has any, it moves by the exploring every computer player's units share, which is
compiled and was read in the game's own library. CIVVIS sent it straight to the
nearest city of a full civilization, wherever that was. The code is
`src/game/barbarians/scouting.rs`.

- It weighs the tiles it can stop on this turn, and takes the one from which it would
  see the most tiles no Barbarian has seen. A tile that overlooks a road goes before
  the first that does not. If it has movement left it chooses again, three times at
  most.
- It never stops on a player's land, because Barbarians are at war with every owner.
  Nor does it stop where a unit it sees could attack next turn, within reach of
  standing walls it sees, or where another Scout is going.
- With nothing new in reach it makes for the nearest tile no Barbarian has seen.
- With more than half its health gone it stays where it is.

🟡 The game looks for that nearest tile region by region, its own first. Here it is
the nearest of the landmass, or of the sea for a Galley.

The same 24 simulated games beside 299 logged ones, for Scouts seen on two turns
running:

| | Live | Simulated |
|---|---:|---:|
| Stays where it is | 37% | 42% |
| Moves 1, 2, 3 tiles | 32%, 24%, 6% | 31%, 21%, 5% |
| 4 to 8 tiles from the seat's nearest city: comes nearer | 31% | 32% |
| keeps its distance | 54% | 52% |
| goes farther off | 15% | 16% |

🟡 A Scout is seen on somebody's land 15% of the time in the logs and 6% here, nearly
always within 2 tiles of a city of ours. It is seen within 3 tiles of one 54% of
the time there and 28% here, so the game's Scouts stay about a city that ours leave.

## Where a Barbarian camp stands (2026-12-25)

`GlobalParameters` holds the distances and the opening share. How one plot is
weighed against another, and which plots are out, is in the game's own library
alone, and was read there. The code is `src/game/barbarians/camp_places.rs`.

A plot is out when somebody owns it, when anybody alive sees it, when a feature or
a resource forbids the improvement, or by one of these:

| Rule | The engine before |
|---|---|
| nearer than 4 tiles to a full civilization's City Center (`BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY`) | the same, and as far from a Settler |
| a person's City Center, one tile more for each level below Prince that the game is played at (`BARBARIAN_CAMP_EXTRA_DISTANCE_PER_LOW_DIFFICULTY`) | no such rule |
| within 7 tiles of a standing camp (`BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP`), so that two stand 8 apart at the least | 7 apart |
| on a continent of 10 tiles or fewer that is a landmass of its own | no such rule |

Of the others, the camp takes the one with the highest sum, by lot among equals:

- the tiles to the nearest standing camp, to the second nearest, and to the nearest
  camp there has ever been;
- the tiles to the farthest City Center of a full civilization within 7 tiles, or 0
  without one.

CIVVIS counted the nearest camp there has ever been and nothing else.

**Whose sight counts** (corrected on 2026-12-26 after a visitor's report). *How
many* camps the world wants goes by the land the full civilizations and the Free
Cities do not see (`a88c2c`). *Where* one may stand is asked of every living
player, city-states and Barbarians among them (`1c4d8`). This engine asked the
full civilizations both times, because 6 of 32 logged camps had risen two or three
tiles from a city-state's city. Over all 330 games, without the cities that broke
away after the camp rose:

| Tiles from a city-state's city | open land plots | camps |
|---|---:|---:|
| 1 and 2 | 9,988 | 0 |
| 3 | 5,431 | 31 |
| 4 to 6 | 13,816 | 176 |
| 7 to 9 | 10,931 | 214 |

**The first camps.** They come in the Barbarians' first turn, when everybody has
moved and most capitals are founded: `BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD`
33% of the camps wanted, rounded down. All are weighed before any stands, so the
highest sum is the 7 tiles from a capital. Each comes to another continent, and
one drawn within 7 tiles of the last is dropped. CIVVIS put them down at setup, on any
legal plot.

**Live.** 330 logged games show 984 camps:

| | |
|---|---|
| Two camps at once, 7 tiles apart or nearer | none |
| 8, 9 and 10 apart | 11, 15 and 18 pairs |
| First seen by turn 12, from our capital: 4, 5, 6, 7, 8 tiles | 20, 13, 17, 44, 1 |
| First seen later | 32, 26, 50, 189, 14 |

A capital founded on turn 1 (237 games) has by turn 12 shown 42 camps for each
thousand free land tiles 7 tiles away, 6 to 12 for the rings of 4 to 6, and none
at 8 or 9.

A game for one civilization gets one camp at the start here. The real game has no
such game.

## Closed: Barbarian camps are as sparse, and raids as small, as in live games

Counted on 120 live King games to turn 80 and on 246 simulated ones (six
players, Small, Online, our Religion seat), each unit only on the turns our seat
sees it:

| King, turns 1 to 80 | Live | Before | After |
|---|---:|---:|---:|
| Different Barbarian soldiers within 5 tiles of our cities | 10.0 | 25.8 | 11.0 |
| Turns 10 to 45 with one within 3 tiles | 37% | 65% | 39% |
| Waves, and soldiers in each | 4.5 of 2.7 | 4.4 of 5.9 | 3.4 of 3.2 |
| Different Scouts within 6 tiles | 3.2 | 3.2 | 2.4 |
| Camps known per 100 explored land tiles, turn 20 | 0.49 | 0.78 | 0.38 |
| turn 40 | 0.39 | 1.04 | 0.37 |
| turn 60 | 0.29 | 0.93 | 0.31 |

The two draws, one party and one-in-eight Scout were fitted at King and then
held at Deity, on 89 maps they had not seen: 8.7 different soldiers against 9.7
live, one within 3 tiles on 30% of turns 10 to 45 against 32%.

The Barbarians had been costing our seat a quarter of its economy. On the same
maps before and after, a Deity Religion seat won 13 and then 29 of 89, a Deity
Science seat 2 and then 7 of 89, a King Religion seat 72 and then 80 of 88. At
turn 50 the seat's cities and Science are nearer to live than before, and its
Production is now 14% to 27% above it, where the two errors had partly hidden
each other.

Three rules changed, all in `src/game/barbarians.rs` and all fitted to those
counts, because the shipped rules live in the compiled game:

- A try for a new camp draws plots from the whole map
  (`BARBARIAN_CAMP_PLOT_DRAWS`) and gives up when none can hold one. It used to
  search on for a legal plot, which kept 17.8 camps standing.
- One Scout's report raises one party. A camp used to replace its dead raiders
  for the whole fifteen-turn alert.
- A camp without a Scout raises another, one turn in a few. It used to go without
  for good.

The "After" column is two draws and one turn in eight, with raids that had no
end. The next section gives raids theirs and sets six draws and one in five.
Since then the game's own logs have given the rule for new camps, and the draws
are gone: "Barbarian camps and soldiers, as logged". A new Scout comes on the
fifth turn, by the library: "What a Barbarian camp does with a report".

## Closed: a Barbarian raid ends

A raid that nobody called home kept a raider near our cities for 9.0 turns, live
5.4. The shipped raid is one operation with an end. `BehaviorTrees.xml`, "Raid
City", runs in this order: the party recruits at the camp (`Turn Limiter` 10),
marches while fighting what it meets, pillages at the target for at least 10
turns, goes home, and tells its owner it is over. What the camp makes of that is
in "What a Barbarian camp does with a report", with when a raid leaves early.

| Rule | Shipped source | Where |
|---|---|---|
| gather, march, ten turns at the target, go home | `BehaviorTrees.xml`, "Raid City" | `barbarians/raids.rs` |
| boldness: +2 a turn, -10 a lost soldier, -5 a lost Scout, +15 a kill; a raid needs 10 | `BARBARIAN_BOLDNESS_*`, `RaidingBoldness` | `barbarians/raids.rs` |
| a spare soldier every 10, 15 or 25 turns at Standard speed, up to five | `TurnsToWarriorSpawn` | `barbarians/camp_recruits.rs` |
| a party asks for no advantage before it attacks, and a city only from Immortal | `Operations.xml`, `Barbarian Raid`, `StrengthAdvantage` -1; "Raid City", `In Difficulty Range` | `ai/unit_turn.rs` |

Two parts are not shipped data. A party still on the road after 15 turns is
called home, because the files give the march no limit and a target nobody can
reach needs one. And the two constants of the section above are read again: with
raiders that go home, two draws leave our cities too quiet.

Per game, live against 192 simulated games on maps the constants were not fitted
to. Live is the Deity Russia seat (11 games; 28 for camps):

| | Live | Before | Now |
|---|---:|---:|---:|
| New camps seen within 12 tiles of a city, turns 1-20, 21-40, 41-60, 61-80, 81-100 | 0.58, 0.46, 0.50, 0.38, 0.21 | 0.35, 0.22, 0.32, 0.23, 0.15 | 0.46, 0.40, 0.39, 0.39, 0.27 |
| Barbarian soldiers within 3 tiles of a city, a turn, turns 21 to 60 | 1.25 | 1.18 | 1.24 |
| New ones within 3 tiles, every 10 turns, turns 21 to 60 | 2.2 | 1.3 | 1.9 |
| Turns a raider is seen near a city | 5.1 | 7.9 | 6.0 |
| Blows on our units, turns 21-40 and 41-60 | 4.5, 3.6 | 2.5, 2.1 | 6.3, 6.3 |
| Our blows on them, turns 21-40 and 41-60 | 8.3, 9.9 | 6.8, 8.5 | 8.3, 10.4 |
| Different Scouts and soldiers seen by turn 60 | 3.6, 12.2 | 1.7, 9.9 | 2.7, 11.9 |
| Turn of the first raid | 18 | 28 | 28 |

**Camps known is the wrong count to fit.** It asks for two draws, but simulated
camps stand too long: of the camps first seen near our cities by turn 80, live
games know 56% gone 20 turns later (50 camps) and simulated ones 24%. The same
number of camps on the map therefore takes more new ones. Why our own units clear
them later (median 36 turns after first sight, live 14) is still open, and so is
the first raid, which comes at turn 28 against 18.

## Closed: Barbarians know what half the majors know

`Base/Assets/Gameplay/Data/GlobalParameters.xml:68` ships
`<Replace Name="BARBARIAN_TECH_PERCENT" Value="50" />`. CIVVIS read it as
"half the leading civilization's technology": it ranked the tree in research
order and gave the camps the first half of the leader's technology *count*.
The live games say the 50 is a share of the *majors*: a technology is the
Barbarians' once half the major civilizations know it.

Measured on 90 live Deity games of 2026-12-08..13 (six majors, Continents,
Online; `python3 tools/civ6_barbarian_field.py <run-dir>...`). Each Barbarian
military unit is counted once, at its first sighting, and only on a turn when
our seat had met all five rivals, so every major's technologies are on the row
(`rivals[].tech_names`):

| the unit's technology was known by | of 392 sightings |
|---|---:|
| at least 2 of the 6 majors | 391 (99.7%) |
| **at least 3 (half)** | **387 (98.7%)** |
| at least 4 | 326 (83.2%) |
| at least 5 | 249 (63.5%) |
| all 6 | 127 (32.4%) |
| the old rule: within the first half of the leader's count | 83 (21.2%) |

The step between three and four majors is the rule; five sightings in 392 fall
under it, and a unit first *seen* on a turn can have been raised earlier, which
only ever moves a sighting up this table. (Sailing, Bronze Working and
Shipbuilding are theirs from the start: `BarbarianFree`.)
`Game::barbarians_learn` counts the living majors who know each technology and
teaches it to the Barbarians at `BARBARIAN_TECH_PERCENT`, for good;
`barbarian_tribe_pool` reads what they know. City-states, the Free Cities, the
Barbarians and dead majors are not counted.

What the old rule cost: a live camp raises Men-at-Arms, Crossbowmen and
Skirmishers by Online turn 50-74 and Musketmen and Line Infantry by 75-99,
units of the leaders' own era. Half of a leader's count, in research order,
is always an era behind that.

### A tournament's Barbarians keep a live Deity field's clock

The game has no such clock, and since 2026-12-28 (#12155) an ordinary game has none
either: only a measured table does (`Game::fixed_barbarian_level`, which every
tournament and every `--barbarian-difficulty` sets).

On a live Deity table the three majors who decide that are AIs with Deity's
bonuses, whatever our seat knows: half the rival majors read on those 90 games
know 18 technologies at Online turn 50, 39 at 100 and 57 at 150, while our own
seat knew 10, 25 and 40 on the 30 newest. A board whose majors do not play the
rung has no such field. Every self-play tournament is one (six of our seats at
Prince, `docs/GENE_SCREEN.md`), so under the shipped rule alone its Barbarians
would know only what our own seats do, an era behind the Barbarians the live
seat meets.

`DifficultySpec::barb_field_techs` is that field's clock: per technology, the
first Online turn on which half of the pooled rival rows knew it
(`civ6_barbarian_field.py --table`; a turn counts from 10 rows, the reading
stops at the median game's last turn, 180, and a technology is never read
before one it requires). 68 of the 77 technologies have an entry. The barbarian
seat's rung (`Game::barbarian_spec`) brings its clock with it: at the Deity
rung a listed technology is the Barbarians' from its turn on, beside what half
the board's own majors know. A slower speed reaches each entry proportionally
later. Only Deity is measured, so no other rung carries a clock, and a normal
game, whose Barbarians play Emperor, is unchanged by it. This is a measurement
standing in for five opponents the board does not have, not a shipped table.

On 24 tournament games played on the same seeds before and after
([DEITY_FIELD.md](DEITY_FIELD.md)), a seat took 18% of the Barbarians' blows
from a unit ten or more points stronger and lost 0.08 units a blow; it now
takes 51% and loses 0.18. Live, on those games, it is 63% and 0.18 to 0.23. A
seat's units lost to Barbarians by Online turn 150 went from 2.9 to 6.7; the
live seat loses 6.7.

## Tourism, city by city (2026-12-25)

Read from the shipped library, `GameCore_XP2.dll`: a city's Tourism at `2dc458`, a
civilization's at `a2dfc0`, what reaches one rival at `8e8694`. `src/game/tourism.rs`
follows them.

**A city pays whole numbers.** Its sources are added, the empire's percentages
(Computers, Environmentalism, Synthetic Technocracy) taken of the sum and the fraction
dropped, for the religious part and for the rest. In live games Computers' 25% brought 145
to 176 and not 181, 190 to 232 and not 237, 60 to 73.

| Source | The game | CIVVIS had |
|---|---|---|
| a Great Work, `2a2448` | every percentage is of the printed Tourism and they add up: Curator with Heritage Tourism 300%, Reliquaries with St. Basil's Cathedral 400%, a theme or the Congress 100% more | 400%, 600%, twice all the rest |
| the Holy City, `2dc488` | 8, for the Holy City of the owner's own religion; the Cathedral doubles it | 8 for any founder's Holy City; the Cathedral left it alone |
| an improvement, `2dc7b8` | within three tiles of the City Center | any tile of the city |
| a Seaside Resort | its tile's Appeal, pillaged too | nothing while pillaged |
| a National Park, `63cbb8` | nothing if its four tiles come to 0 or less; Wish You Were Here's 100% and then the Golden Gate Bridge's of the result, four times in all | below 0 as well; three times |
| Kenzo Tange's city | each yield of a district's adjacency in whole numbers, with the card that doubles it; both charges in one city pay twice (14 Tourism each time in Aduatuca on T174 and T175, and in Ancyra on T183 and T184) | fractions, no card; the second charge paid nothing until 2026-12-26 |
| a Marae, `2dc9f0` | each tile with a feature within three tiles | no impassable feature, any distance |

**A Wonder in ruins pays no Tourism** (`2a28cc`). In one logged game nuclear strikes
ruined the nine Wonders a civilization of ours held, over turns 185 to 222, and its
Tourism fell with each: 71, 56, 49, 36, 28, 14, 8. CIVVIS went on counting them.
The Aquatics Center's 2 for a coastal Wonder stay: they sit on the Wonder's district, and the
city adds its districts' Tourism without asking whether they are pillaged (`2dc598`).

**Against one rival**, for each city: The Enlightenment there halves the religious part, a
religion other than ours halves what is left, and the Film Studio doubles the city's sum
from the Modern era on, each time without the fraction. "A religion other than ours" is
the one that more than half of its cities follow, against the one we founded. Trade
Routes, Open Borders and governments are added up and taken of the total. Governments
differ only where both sides have one. The share of a Cultural Alliance comes after the
percentages, whole, against every rival.

CIVVIS added the two halves to the other percentages, which left religious Tourism
nothing, and compared the religions the two had founded.

**A pillaged tile has 1 less Appeal itself**, as each tile beside it has. In the last 90
long logged games 767 improvements were pillaged with none newly pillaged beside them
and nothing else changed there: 646 lost 1, 37 nothing. Of 257 districts 202 lost 1. CIVVIS took it from the
neighbours alone. A resort's Tourism went down by 1 in 6 of 14 such turns and by 2 or 3
in 3.

**An improvement that draws by its Culture** pays all the Culture its plot has beyond the
bare land's (`2de630`). `Improvement_Tourism` names sixteen such
improvements, and CIVVIS guessed them from their effects:

| Improvement | The game | CIVVIS had |
|---|---|---|
| Pasture, Plantation | from Flight, like the Sphinx and the rest | nothing |
| Open-Air Museum | from the day it is built: its row names no `PrereqTech` | from Flight |
| Seastead | the same: 1 for each Reef beside it | that, and once more from Flight |

A Pasture has Culture with God of the Open Sky. In five logged games that had it and
nothing else new, Tourism rose with Flight by the Culture of the Pastures and of the
unique improvements together: 6 (4 and 2), 7 (4 and 3), 4, 3 and 2. In 175 of 179 turns
when Sweden finished a museum before Flight, Tourism rose by its Culture or more.

The bare land (`af53b4` with its last argument set) is terrain, feature, a resource we can
see, the soil of a disaster and a Natural Wonder beside. No modifier is in it, so what a
Wonder, a building, a leader or a pantheon adds to the tile draws visitors through the
improvement on it. CIVVIS took such yields off again, as the tile has them without the
improvement too (2026-12-26). With Flight, Tourism rose from 75 to 77 for one Plantation on
Rainforest in the city with Chichen Itza (`civvis-t12-20261215T174136Z`), from 47 to 53 for
three (`civvis-t11-20261215T172910Z`) and from 58 to 60 for the Pasture Roosevelt gives 2
Culture (`civvis-t12-20261217T004857Z`), each 0 before in CIVVIS. Of 32 leaders' games with
such an improvement and no Kampung or Kurgan, Tourism rose with Flight by exactly this in
22; counting the land's own Culture as well fits 12. In seven of the other ten it rose by
more, with other sources on the same turn, and in three by 1 or 2 less, 🟡 unexplained. A
Kampung draws by its Food in the same way, a Lighthouse's included, and a Kurgan by its
Faith.

**Sweden's Open-Air Museum** has 2 Culture for each kind of ground (Snow, Tundra, Desert,
Plains, Grassland) that her cities stand on, the same in every city. CIVVIS counted the
kinds of terrain in the museum's own city's land, sea included. Of 9,006 readings of a
museum the cities' ground gives 8,903 and the city's land 2,800. The page's text says "in
which at least one Swedish city is founded".

- 🟡 A captured city counts as well: the library (`a2b840`) walks the cities Sweden holds
  and asks nothing of who founded them. No logged Sweden held one on ground of its own kind.
- 🟡 The percentages of the Monopolies and Corporations mode are kept with the empire's.
- 🟡 The library keeps the total against a rival in 1/256ths. CIVVIS keeps the fraction.

## Tourism of a civilization's own (2026-12-23)

Three civilizations' Tourism rules were in the shipped database and not in the
engine. `src/game/tourism/leaders.rs` has them.

| Trait | Rule | What the logged games showed |
| --- | --- | --- |
| France, `TRAIT_WONDER_DOUBLETOURISM` | a Wonder of any era pays double | the Great Library, four eras old when it was finished, added 12: twice 2 + 4 |
| Tokugawa, `TOKUGAWA_TOURISM_DISTRICTS` | with Flight, 1 from every district within 6 tiles of the Capital | the shortfall was exactly the number of such districts on 54 of 63 turns between Flight and Computers; the other nine were off by 1 to 8 |
| Tokugawa, `TOKUGAWA_NEGATIVE_INTERNATIONAL_TOURISM` | 25 less over a Trade Route, which cancels the ordinary 25 | from the database; no logged game separates it |
| Canada, `TRAIT_TOURISM_INTO_FAVOR` | 1 Diplomatic Favor a turn for each whole 100 Tourism | the game lists it by name: exact on 51 of 51 turns with 100 Tourism or more, up to 7 for 727 |

Tokugawa's districts are every one the host lists: City Centers, Wonders and
pillaged districts pay like the rest. The host lists the site of a Wonder that
was started and never finished as well, and the board does not keep those, so
his Tourism still reads a few points low where he has some.

Ludwig II's Culture from the districts beside his Wonders is under "Ludwig's
Wonders and Choral Music", and Kristina's themes are the next section.

## Measured: Kristina's halls theme themselves (2026-12-25)

`TRAIT_LEADER_KRISTINA_AUTO_THEME`: a building with at least three slots for
Great Works and a Wonder with at least two are themed once every slot is
filled, whoever made the works. A themed hall pays each work in full, repeated
artists too, and doubles all of its yields and its Tourism.

Every hall that filled in the one logged game she led for us far enough:

| Hall | Works | Culture before the last work | after |
|---|---|---|---|
| Queen's Bibliotheque (6 slots) | 2 writing, 2 music, 2 art by one artist | 15 | 36 |
| Art Museum | three by one artist | 4 | 18 |
| Art Museum | three by two artists | 6 | 18 |
| Amphitheater (2 slots), three cities | two by one writer | 2 | 4 |

- 🟡 That her own Wonders, Archaeological Museum and National History Museum double goes by
  the rows alone; no logged game of hers filled one. So does the doubled Faith of the
  Relics in Mont St. Michel and St. Basil's Cathedral, which we take on the
  printed 4, before Kandy's or a belief's share.
- **For everybody else a full Mont St. Michel is not a theme (2026-12-27).** Its two Relics
  paid Simon Bolivar 8 Faith, 4 each, and under Kandy 12. Three in St. Basil's Cathedral paid
  Eleanor what her Palace's and Temple's did, 6 each under Kandy.
- 🟡 Whether a museum that also meets the usual theme pays more than double is
  not known; we pay double.
- In a simulated game works fill the cities in order, and a city gives its
  works to the halls with the most slots first.

## Policy cards, read row by row (2026-12-25)

Every row of `PolicyModifiers` in the base game and Gathering Storm, less what
`Expansion1_RemoveData.xml` deletes and with the later `<Update>` rows, beside
the effects in `data/policies.json`. Of the 140 cards three were short:

| Card | Row | Here |
|---|---|---|
| Rabblerousing | `FUTURE_COUNTER_DIPLOMATIC_REFUND_VP_RESOLUTION`: half of the Favor back for a vote that takes Diplomatic Victory Points from a player | pays it since this date (`src/game/congress.rs`); it paid only its +1 Favor a turn |
| Military Organization | `MILITARYORGANIZATION_GREATGENERAL_MOVEMENT`: Great Generals +2 Movement | pays it since 2026-12-26, when Generals came onto the map ("Generals and Admirals stand on the map"); a live board takes the Movement the host prints |
| Communications Office | `COMMUNICATIONS_OFFICE_GOVERNOR_IDENTITY_PER_TITLE`: +1 Loyalty for each title of the city's Governor | pays it since 2026-12-26 (`governor_loyalty_per_title`); it paid a flat 1. The library adds the card to the 8 a Governor brings once for each promotion held (`7099e0`). The sum of that count over all Governors is what it holds against the titles earned (`989c18`), so the appointment is one. In the 8 logged games that played it, Governors of 3, 4, 5 and 6 titles gave their cities 3, 4, 5 and 6 more, one not yet established included |

## A Guru does not hurry in an evangelists' age (2026-12-26)

Exodus of the Evangelists, in a Golden Age, gives +2 Movement to the units of
`UNIT_IS_RELIGIOUS`: Missionary, Apostle and Inquisitor. CIVVIS gave it to every
religious unit, the Guru too. In 24 logged games with such an age, over 1,648 turns
with a Guru on the map, the Guru had 4 Movement and the other three 6.

The +5 of Theocracy and of Religious Orders stays with all of them. By `TypeTags` it
would miss the Inquisitor, which has no `CLASS_RELIGIOUS`. The game's own lists name
it for the Inquisitor all the same: Theocracy in all 8 fights that have such a list,
Religious Orders in all 4.

## Measured: what a Corps keeps (2026-12-25)

The Civilopedia says a Corps or Army keeps the promotions of the more
experienced unit. The game keeps those of both. In 330 logged games we formed
1,774 with one partner that can be named. In 627 of those at least one unit had
a promotion, and in four each had one the other lacked: the result had all of
them. Experience and level are the higher of the two. The engine does the same
(`do_combine_units`).

## Diplomatic Favor a turn, source by source (2026-12-26)

The host's own list of what earns Favor (`favor_sources`), read against the rules
on every turn of 160 logged games (300 for the last row, 34 for America). None ran
a mod that changes the rules. All of it was already right here:

| Source, as the host names it | Rule | Fits |
|---|---|---|
| from Government | `Governments_XP2.Favor`: 0 to 4 by government | 21,621 of 22,296 turns; the other 675 are America's |
| the same, America | 1 more for each Wildcard slot, the Diplomatic slots it turns into one and the Potala Palace's among them | every turn with a slot count: 3 in a Classical Republic, 5 in a Monarchy, 6 with the Palace |
| from Suzerain | 1 for each city-state, 2 with the Országház | 22,294 of 22,296 |
| from Alliances | the level of each | 22,296 of 22,296 |
| from Tourism | Canada alone | 22,296 of 22,296 |
| extra Diplomatic Favor | 1 a Pagoda, 3 for the Foreign Ministry, and in a Monarchy 2 for each city with a Star Fort or Georgia's Tsikhe | 2,048 of 2,048 |

34 of those turns paid nothing for a pillaged Foreign Ministry. Repairing its
Government Plaza is not enough: the Favor comes back on the turn the building itself
is repaired (four games).

## Measured: England, Workshop of the World (2026-12-23)

From the rows of `TRAIT_CIVILIZATION_INDUSTRIAL_REVOLUTION`, read against one
live game led by Victoria (Age of Steam).

| Rule | Shipped | Ours before | Seen in the game |
|---|---|---|---|
| Production toward buildings | +20%, Industrial Zone only | +20%, every building | not logged |
| A powered building | 4 more of each yield Power adds | nothing | Factory 3 dark, 10 powered (3 + 3 + 4) |
| Iron and Coal | 2 more a source | nothing | first Iron source 4, a Mine 4 more; Coal under a district 5 |
| Military Engineer | twice as fast, 2 more charges | 40% of a district for each charge | not logged |
| A charge on a district | 20% (`District_BuildChargeProductions`) | 20%, England 40% | not logged |
| Victoria, Age of Steam | +10% Production for each of Workshop, Factory, Power Plant | nothing | yes, by the city's own "+N% from Modifiers" |

A simulated England is led by the other Victoria, so Age of Steam applies on
the live board alone. Her +2 Production on strategic resources is not modelled:
the live board reads each plot's yield from the host.

The gap between our city yields and the host's over her logged game falls from
248 to 45.

## Resolved: buying a tile with Gold

`BuyPlot` is a complete legal action. A city may annex an explored, unowned
plot only when it touches that city's own territory and lies through ring 3;
`CITY_MAX_BUY_PLOT_RANGE` remains the shipped **3**. Applying the action
revalidates the live state and price, deducts Gold, assigns both tile and city
ownership, and immediately exposes the tile to yields, resources, Builders,
districts and Wonders. The browser lists every affordable plot with its exact
price and yields. Both AIs value resources, Natural Wonders and raw yields;
the strategic AI also values the district/Wonder sites ownership unlocks.

The executable-only curve was settled from real-game measurements rather than
inferred from the unrelated Culture-border curve. A
[measured vanilla sequence](https://www.realmsbeyond.net/forums/showthread.php?page=2&tid=8994)
established the 1x–5x farther-tree progression, while a
[current Gathering Storm Marathon sequence](https://www.reddit.com/r/CivVI/comments/1polncr/district_discount_and_tile_price_demo/)
identifies the present 77-technology and 61-civic denominators and the
rounding/discount order. CIVVIS executes:

    progress = floor(100 × max(completed techs / 77, completed civics / 61)) / 100
    price = floor_to_5(speed × ring base × (1 + 4 × progress)) × (1 - discount)

The [observed ring bases and legal range](https://civilization.fandom.com/wiki/Borders_%28Civ6%29)
are **50** Gold in ring 2 and **75** in ring 3. The library takes
`PLOT_BUY_BASE_COST` times `PLOT_INFLUENCE_DISTANCE_MULTIPLIER` 100 over
`PLOT_INFLUENCE_DISTANCE_DIVISOR` 2 for each ring (`2e4fec`, 2026-12-26), so a tile in
ring 1 is **25**; it is normally granted at foundation, but can become neutral, and
CIVVIS asked 50 for it. A discount is cut to a whole number. Rounding to 5
comes after game-speed scaling but before Land Surveyors or Expropriation;
that otherwise easy-to-miss order is why a 20% discount produces multiples of
4 on Marathon. Regression tests reproduce the measured 8-tech/8-civic prices
of **180/272** and 8-tech/11-civic prices of **204/308**. The forged-price test
also posts a zero quote and proves the engine still charges its recomputed live
price, so the browser's quote is never trusted as authority.

## Closed: only a full civilization annexes tiles with its own yields

`CivilizationLevels` is the table that decides who may take ground, and only
one of its four rows may take it unaided:

| level | `CanAnnexTilesWithCulture` | `CanAnnexTilesWithGold` | `CanAnnexTilesWithReceivedInfluence` | `StartingTilesForCity` |
|---|---|---|---|---|
| `FULL_CIV` | 1 | 1 | 0 | 6 |
| `CITY_STATE` | 0 | 0 | 1 | 5 |
| `FREE_CITIES` | 0 | 0 | 0 | 0 |
| `TRIBE` | 0 | 0 | 0 | 0 |

A city-state's territory therefore grows **only** by one tile per Envoy it
receives from its Suzerain.
CIVVIS ran the ordinary Culture border curve for every city whatever its
owner, and `plot_purchase_cost` had no owner gate either, so a minor accreted
ground for the whole game on top of the Envoy tiles it was already paid.

Measured over four 250-turn games on the tournament lobby before the fix, a
city-state finished **larger than the average major city** — 23.8 tiles and
10.4 Population against 22.2 and 9.9 — on a mean of 8.6 Envoys from all
majors combined. Territory is the mechanism and Population is the symptom:
more owned tiles is more worked tiles is more Food.

`annexes_tiles_with_own_yields` now gates both paths.

### The land a new city opens with (2026-12-26)

The game goes round the six tiles beside the center first and looks at
`StartingTilesForCity` afterwards (library `2db4f0`, `2df250`):

1. The new city takes every ring tile nobody has, and every one another city of
   the same player has, unless a district or a Wonder stands on it. It does so
   even when its number is used up.
2. If it still has fewer tiles than its number, it takes the difference beyond
   the ring: the tiles its borders would grow to next (`2ddc74`), ties by lot.
   Russia's five and the start era's tiles are added to the number.

So a city-state's 5 does not leave a hole in its ring. It only means that the
first tile it cannot have is not made up. This section used to call the whole
ring of ours a divergence; it is what the game does.

The simulator left a ring tile with whichever city of the empire had it, and
made up nothing except for Russia. In 420 logged games, 3,693 cities of ours
were founded:

| Ring tile, before | Goes to the new city |
|---|---|
| Nobody's | 21,232 of 21,254 |
| Another city's of ours, no district | 430 of 430 |
| Another city's of ours, with a district | 0 of 35 |

107 of those cities missed one to four tiles of their ring. 91 opened with just
as many beyond it, and 8 of Russia's with just as many and five more.

Two differences stay. Where several tiles are equally cheap, ours takes the
lowest position and not one by lot, so that a turn planned on a copy of the board
finds the same land when it is played. And "a district or a Wonder" includes one
whose foundation is laid.

**Hic Sunt Dracones.** In a Golden Age this Dedication gives a city founded on
another continent 3 Citizens on top of its first
(`COMMEMORATION_EXPLORATION_GA_NEW_CITY_POPULATION`). Both logged ones opened
with 4; ours had 3.

### One city takes a tile from another of its empire (2026-12-27)

`CITYCOMMAND_SWAP_TILE_OWNER`, the "Swap" of the game's Manage Citizens screen, had no
counterpart. It costs nothing, and any number of tiles may go in a turn. The library's test
(`2dd684`) lets a city take a tile that

- another city of the same player owns, unless that city is occupied or was taken this
  moment and waits for its fate;
- lies within three tiles of its center and touches land it owns, and lies beside no other
  City Center;
- holds no district and no Wonder, finished or not, no improvement a city may have only one
  of (`OnePerCity`: the Golf Course, the Ice Hockey Rink, the Open-Air Museum), and none that
  is built from the tile beside it (`BuildOnAdjacentPlot`: the Ski Resort, the Mountain
  Tunnel, the Qhapaq Ñan).

The rule is in `src/game/tile_swap.rs`. 🟡 No order of ours ever asked a live game for it, and
our own controllers do not use it.

### Founding across a channel (2026-12-24)

`CITY_MIN_RANGE` is 3: no city within three tiles of another. That third ring
opens when water separates the two sites. The stock T11 game 125326Z shows it:
from turn 107 the cities at (42, 31) and (45, 31) both stand, three tiles apart
with water between them. The engine refused such a site, so its Settlers left
islands beside their own coast to rivals.

- "Separated" is a question about land alone. Two plots share a landmass when a
  chain of non-water plots joins them, Mountains included, whichever continent
  names they carry and whether or not a Settler could walk it.
- Two rings are always closed, across water too.
- An unseen plot counts as land that may join the two shores. A seat never takes
  fog as proof of an island.
- `src/game/city/founding_range.rs` holds the rule. The founding check, the site
  scans and the idle-Settler fallback read it there.

One game shows that such a pair can stand. It does not show how the shipped game
itself decides that two shores are separate.

## Closed: what every city-state runs

Read against the shipped rows on 2026-11-09.

| Rule | Shipped | CIVVIS had |
|---|---|---|
| `MINOR_CIV_PRODUCTION_PENALTY` | -50% Production in a city-state's cities | nothing |
| `MINOR_CIV_PRODUCTION_BUILDERS` | Builders +200% | nothing |
| `MINOR_CIV_PRODUCTION_MILITARY` | military units +200% while `PLAYER_HAS_SMALL_MILITARY`, an inverted "at least 10 military units" | nothing |
| `MINOR_CIV_PRODUCTION_WALLS` | `BUILDING_WALLS`, `BUILDING_CASTLE`, `BUILDING_STAR_FORT` +200% | nothing |
| `MINOR_CIV_GOLD_MILITARY_UPGRADE` | upgrades cost no Gold | full price |
| Preslav | the expansions' `RemoveData` deletes `MINOR_CIV_PRESLAV_UNIQUE_INFLUENCE_BONUS`. Its Suzerain gets +2 Loyalty per turn in a city with a Barracks or Stable, +2 for an Armory and +2 for a Military Academy | the deleted Base kit, cavalry +5 on hills |
| Foreign Ministry | "City State units gain +4 Combat Strength if you are the City State's Suzerain (including Leveraged Units)", two rows | levied units only |

## What a Suzerain is paid, measured (2026-12-26)

Every shipped row of every city-state was set beside CIVVIS, 197 in all. Those that
pay a number were then looked for in the logs: the same Trade Route or city the turn
before and the turn after our seat gained or lost the city-state.

| City-state | The game | Logged | CIVVIS had |
|---|---|---|---|
| Vilnius | World Congress Sovereignty B does not touch it: its three rows ask for a Suzerain and an Alliance, never for `PLAYER_IS_SUZERAIN_BONUS_ENABLED` | - | switched off |
| Wolin | 25% of the dead unit's Strength as it stands (`0xba8078`): a Corps' 10 counts, and a unit at sea has its embarked strength. Cut to a whole number before the game's speed and after | 42 of 42 kills, 8 of them of a Corps; nothing for 106 Barbarians | the unit's row, uncut |
| Hunza | 1 Gold for every 5 tiles of the way, the first tile counted | the line plus one in 240 of 326, more in 85 where the road bends, less in 1 | every 5 of the line between the cities |
| Ayutthaya | a tenth of the price as asked: a Granary 3.2 on Online | 8 of 9 Granaries on quiet turns | 3.25 |
| Vatican City | the faith you founded, or that of more than half your cities; a city that Citadel of God shields takes none | library, `0x9fb1c0` | the faith of the largest city, shielded or not |
| Chinguetti | Faith at home and abroad for each follower of the religion you founded, or else of the one more than half your cities follow | Faith alone in 166 of the 176 that changed, and as much as told in 224 of 298; whose followers from the library, `0xa4e9c4` | without a religion of your own, followers of the sending city's |
| Bandar Brunei | 1 Gold for each foreign Trading Post on the way | 666 of 727 | the same |
| Kumasi | 2 Culture and 1 Gold for each specialty district, city-states only | 109 of 115 to a city-state, nothing at home or to a major in 127 of 143 | the same |
| Singapore | 2 Production for each civilization a city trades with, not each route | two civilizations by three routes 4, one by four routes 2 | the same |
| Venice | Gold abroad only, for every luxury tile in reach of the city it goes to, improved or not | nothing at home in 153; the amount in 270 of 299 | the same |

- **The levy price.** The sum of what the units cost at the game's speed, a Corps or Army
  as one unit: 1,803 of the 1,815 quotes in 120 games where we saw any of the army. In
  8 of the rest part of it was out of sight, and 4 are Sumeria's. Each discount is taken off what the
  last one left (`0x9a8ec4`), and the total is cut to a whole number once (32 of 32
  quotes where that shows). CIVVIS added the discounts, so Sumeria or the Varangian
  Harald with a Foreign Ministry levied an army for nothing. They pay a quarter and an
  eighth.
- **Tamar's Envoys.** One counts for two where the city-state follows the religion of
  more than half of Tamar's cities, whoever founded it: 29 of 29 single Envoys, 12 of
  them with a religion that was not Tamar's own, and 0 of 26 elsewhere. CIVVIS asked
  for the religion Tamar founded.
- **Hammurabi**, right as it was. In 17 games the first Campus, Theater Square, Holy
  Site, Commercial Hub, Harbor, Industrial Zone, Entertainment Complex, Encampment,
  Aerodrome and Diplomatic Quarter brought their cheapest building, and the first
  Government Plaza, Aqueduct, Dam, Neighborhood and Spaceport an Envoy.
- **Cardiff**, right as it was: 2 Power for each Harbor building that is not pillaged,
  in all 367 cities that had one, two or three and nothing else changing.
- **Jerusalem**, right as it was: a Holy Site city presses with 4 a turn more on Online,
  on every city in reach but itself, and the Holy City with no more than before.
- The rest of the Bandar Brunei and Kumasi rows fall on turns when something else
  about the route changed too.
- 🟡 A Great Person has no place on the map in a simulated game, so the largest city
  stands in for where Vatican City's pressure starts.
- **Fez**, right as it was: 20 Science for each Citizen, 10 on Online (2026-12-27). In 75
  logged games in which it was ours and we had Missionaries or Apostles, one city alone took
  another religion between two looks of the same turn, with no technology finished, 306 times.
  Of the 146 that had not been seen with that religion before, 108 paid 10 a Citizen, 36
  nothing and 2 another sum; of the 160 that had, 154 paid nothing. Without Fez, 362 of 364
  paid nothing.

## A taken city waits for its religion's beliefs (2026-12-27)

A follower belief works in every city that follows the religion, but in a city that has
just changed hands it does nothing at first. Boston came back to its founder following a
Catholicism with Choral Music, was given a Shrine, and had none of its 2 Culture for the
22 turns until it was lost again (`civvis-t12-20261216T152740Z`).

The library counts a city's followers anew (`0x32db3c`) and says so to the rest of the game
only when most of them follow another religion than before, or when the number that follow
that one is different. A belief asks which cities follow it when it hears that. A city that
changes hands brings its followers along, so nothing is said.

Three beliefs show on the city screen. In 990 logged games, the turns of cities that came
to the player from somebody else, with the Holy Site and its buildings whole:

| Belief | Before any such change | After it |
|---|---|---|
| Choral Music, a Shrine's Culture | paid on 0 of 15 turns | 202 of 202 |
| Feed the World, a Shrine's Food | 4 of 38 | 204 of 204 |
| Work Ethic, a Holy Site's Production | 10 of 168 | 2,830 of 2,844 |

The 14 paid too soon are Qaraqorum and Niani, whose followers may have changed and changed
back between two rows of the log. The 14 unpaid are all Arkhangelsk and not explained.

- **It is the religion's own followers that count.** La Venta grew by a Zoroastrian and its
  Buddhist Shrine still gave no Food. It did from the turn an eleventh Buddhist became
  twelve.
- **A Holy Site finished in the meantime has its Work Ethic at once.** Caracas, Rapa Nui
  and Yaroslavl show it.
- **A pantheon does not wait.** Taken cities show the 10% growth of Fertility Rites within
  their first two turns.
- **A city its player founded does not wait.** A change of its majority switches the
  beliefs the same turn, as CIVVIS has always had it.

`src/game/waiting_beliefs.rs` keeps what a city followed on the day it came.

- 🟡 **By the same rows, not measured:** the other follower beliefs and Holy Waters. Warrior
  Monks do not wait: that belief is given to the player, not to the city.
- 🟡 **Not measured:** what India's cities have from religions that are not their majority.
  Those beliefs do not wait here.
- 🟡 **The live board does not know when a city came**, so it still expects the beliefs in
  it at once.

## A card in place when a city is taken (2026-12-27)

Rationalism, Free Market, Grand Opera and Simultaneum add half to what the buildings of
one district pay where the district earns 4 from its neighbours, and half more in a city of
15 people. When a city comes to a player who has such a card in place, and its district
already earns enough, the game adds that half, forgets it, and takes it away all the same
when the card goes. The city is short of it for as long as they hold it, with the card and
without.

Dundee fell while Simultaneum was in place. From then on its Shrine paid 2 Faith with the
card and 1 without it, where `Buildings` gives it 2. Geneva, taken under Rationalism,
had a Library at 2 and 1 Science. When it had grown to 15 people it paid 3 with the card:
those count as anywhere.

All logged games of 90 turns or more, buildings in cities taken from somebody else, read on
turns **without** the card and held against those of cities the player founded (a building
counts by most of its turns; Markets are left out, as none was taken under Free Market while
its district earned 4):

| When the city came | Half of its own yield short | The same |
|---|---|---|
| The card in place, the district earning 4 | 31 | 1 |
| The card in place, the district earning less | 0 | 349 |
| No card in place, the district earning 4 | 1 | 174 |
| No card in place, the district earning less | 2 | 2,597 |

In the library the effect writes the half into a table of the city, one entry a building
(`0xd29c58`, city `+0xca8`). We paid such a city in full.

🟡 The board read from a live game does not know which cards were in place when a city
came.

## Which religion is a player's (2026-12-26)

The game has two: the one a player founded, and the one more than half its cities
follow. A rule's text rarely says which it means, so all 34 places where the
installed library asks for the second were read, and all 15 that put Pressure on a
city. CIVVIS had asked for the first in most of them, so a civilization that never
founded a religion went without.

| Rule | The game asks for | CIVVIS had |
|---|---|---|
| Religious Colonization | the one of most of the founder's cities, whoever founded it (`0xbcbf70`). It adds the Pressure of an outright conversion twice over, 202 in a city of one Citizen | the one the player founded, 1,000 |
| Conquistador | the one of most of the new owner's cities (`0x3210a4`), the same Pressure twice over. Asked at every hand-over, of the six tiles around the city, and not whose Conquistador it is | nothing |
| Taxis, a kill's Pressure | founded, else most (`0x36bc80`) | founded |
| Taxis, Strength for Holy Cities | founded only (`0x6cea20`) | the same |
| Basil's cavalry at a wall | founded only, set beside the city's (`0xad4ed4`): none and none are the same, so before Basil has a religion a city without one takes all the damage | founded, and never without one |
| A new religious unit, a Warrior Monk | the city's, else founded, else most (`0x31fa60`) | the city's, else founded |
| Kotoku-in | may be built without any; the Monks need one of the three above | not on the menu without the city's or a founded one |
| Religious Rock, religious Tourism | founded (`0xaf26b4`, `0x8e8694`) | the same |
| Jadwiga's Culture Bomb | most (`0xae0088`), once she has founded one | without the condition until 2026-12-27 |
| Wars of Religion, Philip II | founded, else most, of both sides (`0xcefc1c`) | the same |

**Warrior Monks go by the city's religion** (2026-12-26). `BELIEF_WARRIOR_MONKS` was
the founder's here, in every city of theirs with a Temple. The library asks the
religion the city follows, whoever founded it (`2acecc`), and with Dharma any
religion with a follower there. In 400 logged games a city with a Temple whose
religion has the belief was offered them on 991 readings and not on 54; a city of any
other religion was never offered them, on 36,597.

Logged: Kotoku-in was on the menu in 3,879 readings of a city where neither it, its
owner nor most of the empire had a religion. Of 31 blows by Basil's cavalry at a
standing wall, the 18 at a city of the religion Basil founded did all their damage
to it and the 13 at a city of another did 15%.

- 🟡 The rest is read from the library alone. No logged game has Spain take a city
  with a Conquistador beside it, a colony of a player with Religious Colonization,
  or Basil without a religion at the wall of a city without one.

## Every Envoy takes the same way (2026-12-26)

An Envoy sent by hand, one a quest, a first meeting, a levy or Religious Unity
brings: one function of the game puts each of them in place (`0x9a7b48`), and
Diplomatic League, Containment and Tamar's trait are inside it. CIVVIS asked for
them only when an Envoy was sent by hand.

Logged, of the quests that brought our seat its first Envoy at a city-state: all 4
done with Diplomatic League in brought two, and all 885 without it one. The 36
quests done with the card in where we had an Envoy already brought one each.

**Papal Primacy** adds its 200 Pressure each time the number of a founder's Envoys
changes (`0x9a9774`), and each extra Envoy of a card is a change of its own. In the
logs, turns on which the number of a founder's Envoys at a city-state changed:

| Envoys | Pressure | Turns |
|---|---|---|
| +1 | 200 | 63 of 72 |
| +2 | 400 | 76 of 112; 0 in 24, which is Amani arriving |
| +3 | 600 | 35 of 38 |
| +4 | 800 | 19 of 19 |
| +5, +6 | 1,000 and 1,200 | 7 of 7 |
| +9, +13 | none, and no round number | once each |
| lost, by any number but 2 | 200 | 5 of 5 |

CIVVIS added 200 for each send, so nothing for a doubled Envoy's second, for a
quest's or for Envoys lost. When 2 are lost at once it is mostly Amani leaving, which
changes no count: 0 in 19 of 25.

- A deliberate send alone still makes the city-state's borders grow.
- 🟡 Which way the Envoys of a liberated city-state take is not read. CIVVIS lets
  each owner's count change once.

## Resolved: a city-state weighed nothing for itself

Every city-state in a 406-turn spectator game sat at exactly 100 Loyalty while
the observation reported it losing **-25 a turn**. Both halves were wrong, and
they were hiding each other.

`loyalty_change_for_city` skipped every minor-owned city when it summed
population pressure. That was meant to model the shipped rule that a minor
projects no pressure onto its neighbours — the population tooltip really does
drop the "also applies to other cities within 9 tiles" clause for minors:

> Ranges from +20 to -20, based on the comparison of pressure coming from
> nearby Citizens belonging to the city's owner and nearby Citizens belonging
> to a different civilization. 1 Pressure per Citizen normally. Increased in
> Capital.
>
> — `LOC_CULTURAL_IDENTITY_POPULATION_PRESSURE_TOOLTIP_MINOR_CIVS`

But the skip also removed a city-state's own Citizens from its *own* domestic
side. A pop-14 Kabul therefore compared **0** against its neighbours and pinned
the ratio at the -20 floor forever. `process_loyalty` then returned early for
minors, so the number was computed, published to the HUD, and never applied.
The city survived because the second bug cancelled the first.

Two shipped constants were missing beside it. `IDENTITY_PER_TURN_FROM_CITY_STATES`
is **20** and `IDENTITY_PER_TURN_FROM_FREE_CITIES` is **10** — "Base strength as
a City-State" and "Desire for independence" in the pressure breakdown. Only the
Free City half was paid.

**Superseded on 2026-12-24:** city-states did revolt, in every game, and no
longer can. See "A city-state never revolts" below.

CIVVIS now counts a minor's own Citizens as its domestic pressure while still
projecting nothing outward, pays the +20, and runs city-states through the same
`process_loyalty` as anybody else, so an overwhelmed one revolts into a Free
City. Replaying that same 406-turn checkpoint takes the count of cities that
claim to be bleeding Loyalty while pinned at 100 from **18 to 0**, and no
city-state flips: the most pressured of the eighteen still clears +15 a turn,
which is the balance the +20 base exists to produce.

The occupation term went with it. Rise & Fall charged a flat penalty between
`IDENTITY_PER_TURN_FROM_OCCUPATION_MIN` -1 and `_MAX` -5; Gathering Storm
rescaled the range to 0..10 and added `_MULTIPLIER` **25**, which the
Civilopedia reads as "Loyalty penalties based on the conqueror's Grievances
caused against the city's original owner". CIVVIS charged R&F's flat -5 and
cancelled it outright when a unit was garrisoned. It then charged 25% of those
Grievances clamped to [0, 10] whether or not anyone was garrisoned (a tenth of
that since 2026-12-25: "What a city's founder still charges" below), and a
garrison instead pays the separate `IDENTITY_PER_TURN_FROM_MARTIAL_LAW` **+8** —
so holding a fresh conquest down with troops raises its Loyalty rather than
merely stopping the bleed.

Verified unchanged in the same pass: the ±20 clamp is exactly
`LOYALTY_PER_TURN_FROM_NEARBY_CITIZEN_PRESSURE_MAX_RATIO` 3.0 against
`_NEUTRAL_RATIO` 1.0; the 10%-per-tile falloff; `CITIZEN_IDENTITY_PRESSURE_BASE`
1 with `_CAPITAL` +1 and the Golden/Dark ±0.5 per-Citizen age terms; every
`Governors.IdentityPressure` is **8**; the Statue of Liberty's
`STATUELIBERTY_CITIES_ALWAYS_LOYAL` really does pin all cities within 6 tiles;
and the `LoyaltyLevels` yield/growth bands.

## Closed: city-state kits and Holy City pressure

Read against the shipped rows on 2026-11-09.

| Rule | Shipped | CIVVIS had |
|---|---|---|
| Holy City pressure | `RELIGION_SPREAD_HOLY_CITY_PRESSURE_MULTIPLIER` 4 for every religion's Holy City | no Holy City multiplier unless the owner was Suzerain of Jerusalem |
| Jerusalem | `MODIFIER_PLAYER_TREAT_HOLY_SITES_AS_HOLY_CITIES`: "Your cities with Holy Sites exert pressure as if they were Holy Cities" | only the founder's Holy City |
| Cardiff | `ADJUST_FREE_POWER` 2 per Lighthouse, Shipyard and Seaport | +2 per Harbor district |
| Levy price | `LEVY_MILITARY_PERCENT_OF_UNIT_PURCHASE_COST` 25 of a purchase price that follows the game's speed | Standard-speed cost at every speed |
| Sumeria | `TRAIT_LEVY_DISCOUNT` Percent 50 | no discount |
| Tamar | `ADJUST_DUPLICATE_INFLUENCE_TOKEN_WHEN_SAME_RELIGION` 1: an Envoy counts double at a city-state following her religion | one Envoy |

## A city-state sees what its Suzerain sees (2026-12-26)

`IsResourceVisible` in `GameCore_XP2.dll` (`a0e9d0`) answers yes for a city-state if its
Suzerain can see the resource. So its Mine on Coal brings it Coal from the turn the
Suzerain learns Industrialization (item 25 of issue #10766). CIVVIS waited for the
city-state's own discovery. No log shows a city-state's stockpile.

## Governors, the Government Plaza, levies and walls by the game's own functions (2026-12-27)

Issue #11321 named these. Each was read in `GameCore_XP2.dll` before it was changed.

- **A Governor remembers a city for a while.** Each turn in a city counts toward being
  established there. Each turn away takes one of those back (`709f94`), and a Governor who
  returns goes on from what is left (`709f0c`). So one who was established and is away for
  two turns needs two more, not five. In 660 logged games 424 of 427 returns took as long
  as this says. Of these 185 were short enough for it to matter, and 184 of them fit. The
  same holds for a Governor a Spy has driven out. A city that changes hands is a new one.
  CIVVIS started from nothing each time.
- **The Government Plaza's buildings ask for the present government.** `2aa78c` compares the
  building's tier with that of the government in force, so none can be begun in Anarchy, nor
  one of the second tier after a return to a first-tier government. One that stands stays.
  CIVVIS took the highest tier the player had ever had.
- **A levy ends in the change that ends it (2026-12-28).** When a city-state's Suzerain is
  worked out anew and the army's holder is not it, the units go home at once, with no moves
  left that turn (`2d6bb0`, `2d5e70`). Here they stayed until the holder's next turn, and
  could be attacked as the holder's (`Game::end_broken_levies`). A levy asks for more Gold
  than its price, not for as much (`2d21b0`). The game also leaves out soldiers that began
  with somebody else (`3840c0`). No city-state here can have one.
- **A quest ends with its city-state (2026-12-28).** `5829c0` cancels what a fallen player
  asked for and was asked. Here the request stayed, and could be read again after a liberation.
- **A levy takes the support units too.** `ba6380` asks for any combat, ranged or bombard
  strength, or the class SUPPORT. A city-state's Battering Ram is priced and comes along; its
  Builders do not. CIVVIS left it at home.
- **The next Walls wait for every broken one.** `2c1588` takes the most damage to the outer
  defenses of any of the city's districts, so a breached Encampment holds up Medieval Walls
  as the City Center does. CIVVIS asked the City Center alone.

## What a city-state asks, and when (2026-12-24)

`Quests.xml` names eight quests and their reward, one Envoy. Nothing shipped says
when a quest comes or ends, so that is read from the latest 160 live games of 100
turns or more (the first three rows from 80 of them), all at Online speed.

| Rule | Live | CIVVIS before |
|---|---|---|
| The next quest comes with the next world era | 546 of 546 new ones came on an era change | at once |
| An open quest outlives the era | 725 kept over an era change, 21 gone or changed on that turn | replaced |
| War with the city-state cancels it, also a Suzerain's | 175 cancelled, none open in a war | stayed |
| The Envoy goes to that city-state | our count there rose by 1, and the free ones did not move, in 410 of the 592 paid; the rest had other Envoys sent that turn | to the free pool |
| Learning the technology or civic without its boost ends it | 247 of the 248 that ended unpaid had their target known | stayed until the era ended |
| Unlocking the unit's upgrade ends it | 47 of 52 unit quests that ended unpaid | stayed |
| Technologies and civics are of the player's own era | 573 of 601 | of any era |
| Units are too, unlocked or not | 278 of 299 | unlocked ones only |
| Districts are of the player's era or earlier, unlocked or not | 328 of 328 | unlocked ones not built yet |
| A district that already stands may be asked for: a new one counts | 98 of 328 | never |

The few technologies, civics and units of an earlier era are probably from the
turn on which the player entered a new one. The next quest is drawn evenly
from the kinds that can be done, as the live ones are.

**The Envoy comes as the thing is done (2026-12-27).** In `GameCore_XP2.dll` each kind
of quest listens for one event, and pays when it comes (`a9152c`). CIVVIS looked once a
turn, before the next one began (points of issue #11321).

- **A unit** counts as it comes into being for the player (`a94784`): trained, bought,
  given, levied, or upgraded to the kind asked for, as the game makes a new unit of
  one that is upgraded or changes hands. In 660 logged games all 454 quests to train a
  unit were done when one of the kind appeared, 117 of them by an upgrade. CIVVIS asked
  for more of them than there were when the city-state asked, so whoever had lost one
  in between had to train two.
- **A district** counts as it is complete, and so do those of a city that changes hands
  (`a97408`; the transfer at `320840` completes each anew). CIVVIS counted these too, but
  not where another had been lost.
- **The same kind is not asked for twice running.** The draw (`6c688c`) leaves out the
  kind the player last did for that city-state. One that ended undone may come again. In
  330 logged games the next quest was of the same kind after 14 of 1,027 that seemed done
  (our Envoys there rose that turn; in 10 of the 14 some were sent by hand), and after
  120 of 753 that ended otherwise. CIVVIS drew from all.

**Any Barbarian Outpost near by will do (2026-12-26).** Its quest names none. When one
falls, `GameCore_XP2.dll` (`a91e58`) looks at every quest of this kind. It is done, at
once, if the asked civilization destroyed it and it stood within 5 tiles of the
city-state's Capital. It is dropped if none is left that near. CIVVIS picked one of them
as it asked, paid only for that one, and paid at the start of the next turn (item 13 of
issue #10766). A quest to convert the city-state is done by its Capital's religion, not
by that of any city it holds.

### What is on each list (2026-12-24)

`RandCalls.csv` logs each draw with its range, which is the length of the list it
draws from. In two games with five recorded players each, 22 draws can be tied to
the one quest that appeared. The lists below have the logged length in all 22, and
the quest asked for stands at the drawn place in 20. In the other two a District
is one place off. One of the ten players was Mvemba and one was the Maori, and
their lists leave out what they may never have ("What Mvemba and the Maori never
have").

| List | Civilization VI | CIVVIS before |
|---|---|---|
| Units | of the player's era, and needing a technology or civic: 4 in all 13 draws of the first 30 turns | also Warriors, Slingers and Scouts: 7 |
| Districts | a Government Plaza or Diplomatic Quarter only while the player has none | always both |
| Great People | a class whose first person is at most one era ahead: no Engineer in the Ancient era, no Artist before the Medieval, no Musician before the Renaissance | all nine from the start |
| A Trade Route | also before the first route is open: 7 of 7 asked in the first ten turns | only with a route open |

A Warrior quest pays an Envoy for a unit everybody builds anyway, and an Artist
quest in the Ancient era cannot be done for a hundred turns.

**Every game has its own draw (2026-12-25).** The order was made from the player,
the city-state and the era, without the game's seed. So the same two seats asked
for the same things in every simulated game, and over 432 such pairs and eras a
District came first 27 times where the other kinds did 51 to 66 times. The seed is
in it now, and all eight kinds come first equally often.

## What a city's religion exerts each turn (2026-12-24)

The Holy City row above (2026-11-09) was read from the table alone. The host's own
pressure rows show two things it does not say. Read from 342 logs, all at Online
speed, 188 of which had the case: a city with exactly one city of our religion in
range and no Trade Route of ours, one turn against the next.

| The one source | Host adds | Cases | CIVVIS had |
|---|---:|---:|---:|
| City | 2 | 6,485 of 7,257 | 1 |
| City with a Holy Site | 4 | 435 of 554 | 2 |
| Holy City, no Holy Site | 8 | 7,424 of 7,826 | 4 |
| Holy City with a Holy Site | 8 | 10,140 of 11,634 | 8 |
| Trade Route, to its destination | 1 | 323 of 344 | 1 |
| Trade Route, back to its origin | 0.5 | 156 of 177 | 0.5 |

- **A Holy City's 4 takes the place of its Holy Site's 2.** We multiplied them.
- **Passive pressure follows the game speed.** The row is 1 a turn
  (`RELIGION_SPREAD_ADJACENT_PER_TURN_PRESSURE`) and an Online turn adds 2. What a
  Trade Route carries does not follow it.

The other cases are mostly a second city of the religion that we could not see
(10 is 8 and 2, 4 is 2 and 2), an established Moksha (16), and a Missionary's
spread on the same turn. Only Online was measured. The other speeds divide by the
same cost percentage, which keeps the shipped 1 at Standard.

## Whose pressure it is, and whom Citadel of God stops (2026-12-25)

What a city presses with is asked of the city's owner, not of the faith it carries.
Read in the game's own library, and compared with the host's pressure rows.

| Rule | The game | CIVVIS had |
|---|---|---|
| Scripture's 25%, and 25% more with Printing | the founder's own cities | every city of the faith |
| Moksha's Bishop, +100% | the pressure of the city | that of its Trade Routes too |
| Citadel of God, its owner founded no religion | stops nothing | stopped every faith |
| Citadel of God and a theological kill | the owner's faith never loses there and no other gains | the kill changed nothing there |
| Citadel of God and a Missionary or an Emergency's burst | not stopped | stopped |
| Citadel of God and a Great Person under Vatican City | stopped, by the function of a theological kill | stopped, then from 2026-12-25 to 12-26 not stopped |

- **Scripture.** One game. A single source of another player's gave a plain 2 in 6 of 8
  turns, where our rule wanted 2.5 or 3.
- **Citadel of God.** 35 games. Our city's owner had founded a religion: a foreign faith
  pressed in 21 of 793 rows. It had founded none: 90 of 130. After theological
  kills beside such a city our own faith gained 250 and the loser's lost 250.
- 🟡 The Bishop and Missionary rows are read in the library only.
- Itinerant Preachers and the Level 3 Religious Alliance stood in this table until
  2026-12-27, with what the city screen shows. See the next section.

The computer player skipped cities with Citadel of God when it looked for one to
convert. It no longer does.

## What a religion's pressure really is, and what its units may do (2026-12-27)

The game works out a city's pressure a turn twice, in two functions that disagree. One
fills the city screen and the logs' own column (`0x32ec0c`). The other adds the
pressure (`0x9fcf24`, on the turn of the religion's founder). Earlier readings here
took the first for the rule.

| Rule | What the game does | CIVVIS had |
|---|---|---|
| Whose turn | the founder's: each city of the religion, whoever holds it, presses on all in range | the pressed city's owner's |
| The founder is out of the game | no city and no Trade Route presses for that religion | pressed on |
| Itinerant Preachers' 13 plots | every city of the religion | the founder's own cities |
| Religious Alliance, Level 3, +20% | shown on the city screen, never added | added |
| Remove Heresy, where | an own city under the Inquisitor or one tile from it (`0xbdaa20`) | on the City Center |
| Remove Heresy, what | takes 75% of the other religions' pressure, then adds 150 of its own, less the Inquisitor's damage, by the function of a Missionary's spread (`0xbda3a4`) | took the 75% |
| Launch Inquisition | any tile its owner holds (`0xbcdac0`) | the Holy City, one tile from it, its Holy Site |
| Evangelize Belief | any tile its owner holds (`0xbca8a8`) | anywhere |
| A Guru's charge | heals every religious unit of its religion on its tile and the six around, whoever owns it (`0xbd6850`) | its owner's alone |
| World Church, Cross-Cultural Dialogue, an older ruleset's Tithe | a quarter for each follower (`0x9fe268`) | a whole one for each four |
| Jadwiga's Culture Bomb | converts to the religion most of Poland's cities follow, if she has founded one (`0xae0158`) | founded or not |
| A Culture Bomb on a National Park | leaves another player's park tile alone (`0xae00f0`) | took it |
| What turns a city, for Exodus of the Evangelists' Era Score and the two Moments of a city that changes religion | anything: the followers are counted anew after every change of pressure (`0x32db3c`, `0x5baf0c`) | passive pressure alone, so nothing for a Missionary's or an Apostle's city |
| "For the first time", for an Indulgence Vendor and Fez | the city never followed that religion before, whoever turned it (`0x32edf0`) | this player's units had not turned it before |
| Fez | any religion the unit carries (`0xfc0cac`) | the one its owner founded |

- **Itinerant Preachers.** 330 games, a city of ours whose only seen source stood 11 to
  13 plots away and belonged to another than the founder. In 331 readings the screen
  showed nothing a turn and the pressure rose.
- **A founder gone.** 330 games. Three turns or more after the founder was last seen,
  a city beside one of its religion was shown a pressure in all 252 readings and got
  none in 242.
- **World Church.** The empire's Culture above the sum of its cities' went 1, 1.25,
  1.5, 1.75 from turn 57 to turn 60 of `civvis-t12-20261220T113021Z`.
- 🟡 The other rows are read in the library only.

## Closed: what a spread and a theological kill do to a city

Read off the pressure rows of 11 live Deity games of 2026-12-23, each city the
turn before against the turn after, less its normal pressure for the turn.

| Event | Host | Cases | CIVVIS had |
|---|---|---|---|
| A theological kill, each city within 6 tiles | +250 winner, -250 loser | 105 | the same, to 10 tiles |
| ... and from 7 tiles | nothing | | +250 and -250 to 10 |
| Missionary's spread | +200, other religions keep 90% | 254 | the same |
| Apostle's spread | +220, others keep 75% | 181 | the same |
| ... with Translator, abroad | +660 | 38 | the same |
| ... with Proselytizer | +220, others keep 25% | 41 | others kept 50% |

Six is `RELIGION_SPREAD_RANGE_COMBAT_VICTORY`. The Proselytizer's row is 50 and
adds to the Apostle's own 25, as its text ("75%") says. Followers of no religion
are not reduced by any of them.

The winner of a theological fight moves onto the loser's tile, as a soldier does
after a melee kill, unless a soldier stands there. CIVVIS left it where it struck
from until 2026-12-25. In 600 live games, 1,324 of 1,437 winners moved in. For our
own 1,146 winners the export also shows who else was on the tile, in the last
frame before the fight:

| Also on the loser's tile | Moved in | Stayed |
|---|---|---|
| nobody | 934 | 3 |
| civilians or Traders only | 105 | 1 |
| a soldier at peace with us | 0 | 81 |
| a soldier of ours | 7 | 15 |

## Resolved: resource placement follows the shipped weights

`Resources.Frequency` and `SeaFrequency` weight Civilization VI's placement.
CIVVIS exports both columns from the shipped database, and since 2026-12-06
`crates/civvis-mapgen/src/mapgen/resources.rs` spends them the way `ResourceGenerator.lua` does (see
"rivers, sea ice, lowlands and resources follow the shipped utilities" above):
a class's share of the map is split among its types by weight, so Stone and
Wheat at 10 outnumber Copper, Deer, Sheep and Bananas at 4, and Fish at 23
outnumber Crabs. Before that a single lottery drew each tile's resource by the
same weights.

A resource with a zero weight is not placed by the generator. That is
intentional: Antiquity Sites and Shipwrecks are laid in play (see "Artifacts
lie where history happened" below).
The fidelity audit compares every exported land and sea weight against the
installed game data, and a mapgen test pins the full shipped table.

## Swept clean: the systematic comparisons already run

These are whole-axis comparisons, not spot checks. Each was run against every
shipped row whose owner CIVVIS models, and each came back with the divergences
listed — so re-running them is unlikely to pay unless the shipped database or
CIVVIS' content changes. Recorded here so the next pass starts somewhere new.

| Sweep | Scope | Found |
|---|---|---|
| Effect arguments | every `Modifiers` row on a modelled owner | the modifier census, see [MODIFIERS.md](MODIFIERS.md) |
| `Inverse` on effect modifiers | 809 rows, 76 inverted | Monasticism only |
| `Inverse` on `ATTACH_MODIFIER` wrappers | 2 on modelled owners | Just War and Defender of the Faith |
| `RequirementSetType` (`TEST_ANY` vs `TEST_ALL`) | 22 multi-requirement sets | none |
| `OwnerRequirementSetId` | 0 on modelled owners | not a live axis here |
| Requirements on `ATTACH` inner modifiers | 19 | none |
| `GlobalParameters` | 115 tracked of 500 shipped | see the ratchet |
| Ruleset fields with no consumer | 262 fields | `barb_force_scale` |
| `effects` keys with no consumer | 640 keys, 44 flagged | none — all read via prefix match, `format!` lookup or struct field |

Two lessons worth carrying forward.

**Read `Inverse` first.** It has produced three separate defects — Monasticism's
Culture penalty, and both army combat beliefs reaching Apostles. Every time,
CIVVIS had the elaborate part of the condition right and dropped the negation.

**A requirement can sit on either level of an `ATTACH_MODIFIER` pair.** Just War
carries its unit-class exclusions on the wrapper and its yield on the inner
modifier; a sweep that reads only the effect-bearing row sees neither.

## Measured: a strategic resource under a district (2026-12-23)

A district can stand on a strategic resource only where it was placed before
the resource was revealed. The host then works that source as if it were
improved, from the turn the district is *placed*, not finished, until it is
pillaged. We counted a source only under an improvement or a City Center.

Read from the income the live game reports for each resource, over 37 leaders'
games at five turns each (379 readings above zero on either side):

| Resource | Exact before | Exact after | Readings |
|---|---|---|---|
| Aluminum | 9 | 12 | 19 |
| Coal | 22 | 31 | 38 |
| Horses | 118 | 118 | 125 |
| Iron | 78 | 78 | 92 |
| Niter | 49 | 61 | 69 |
| Oil | 11 | 14 | 25 |
| Uranium | 4 | 7 | 11 |

The clearest single case is Jayavarman's: on the turn Oil was revealed, one
finished Holy Site and one unfinished Aerodrome stood on it, and the host paid
6 a turn, both sources in full.

**What is paid by the source is paid for these too (2026-12-27).** `a11900` in the
installed library goes through the sources of a city, those that are improved and those
under a district that is not pillaged. To each it adds the policy card's unit, the
government's or project's, England's, and the Grand Bazaar's. Only then does it apply
the percentage for the ground, which is Canada's 100% on Tundra and Snow. CIVVIS left
Corporate Libertarianism's unit out under a district, and doubled the source's own units
alone: a Mine on Iron in the Tundra brings Canada 6 with Equestrian Orders, not 5 (point
14 of issue #11321).

Hattusa's bonus (+2 of each strategic resource its Suzerain has none improved
of) asks a different question. `REQUIREMENT_PLAYER_HAS_RESOURCE_IMPROVED`, read
in the game's own library (2026-12-25), counts the plots with the resource that
hold an improvement of any kind that is not pillaged:

| On the only source | Host |
|---|---|
| A district (Tokugawa's Niter, Victoria's Aluminum) | bonus paid |
| A City Center (two games, 49 of 56 turns) | bonus paid |
| An improvement that does not work it (Victoria's farm on Niter) | not paid |
| An improvement pillaged before we became its Suzerain (one game, twice) | bonus paid |
| An improvement pillaged while we were (two games) | paid at once in one, not in 18 turns in the other |

The City Center's row is plain in one game: its Horses gave 2 a turn, and 4 from
the turn we became Hattusa's Suzerain to the turn we no longer were, three times
over. CIVVIS withheld the bonus there, and for a pillaged source. 🟡 The game does
not always ask again when a source is pillaged. CIVVIS always does.

**Taruga** (+5% Science for each kind of strategic resource improved in the city)
asks the same of one city, on a resource its player can see. CIVVIS wanted the
improvement that works the resource.

**A Sphinx's +2 Faith** beside a wonder (`REQUIREMENT_PLOT_ADJACENT_TO_WONDER`)
wants the wonder to be its own player's. CIVVIS took anyone's. What a Château and a
Theater Square have from a wonder is an adjacency row, which asks for no owner.

**One beside it, or each.** `REQUIREMENT_PLOT_ADJACENT_*_TYPE_MATCHES` is met by one
neighbour that is finished and not pillaged, whoever owns it. So these pay once however
many there are: a Stepwell's Faith from a Holy Site and Food from a Farm, and an Ice
Hockey Rink's 4 Culture from a Stadium. CIVVIS paid for each. 🟡 God of Healing's text
says "your Holy Site"; the test does not, and CIVVIS now heals beside any.

**What a religious unit heals at a Holy Site (2026-12-26).** On or beside one of its
owner's it heals 3 for each Faith the district and its buildings yield
(`RELIGION_HEALING_MULTIPLIER`, `95eb4c`), the best district counting. A district in ruins
yields none (`4e4098`), nor does a building in ruins (`4e43f4`). CIVVIS had the 3 and
counted both as if whole.

**Corporate Libertarianism** has two rows, 10% Production for a Commercial Hub and 10%
for an Encampment (`REQUIREMENT_CITY_HAS_DISTRICT`, which passes over a pillaged one).
A city with both has 20%. CIVVIS paid 10% once.

**A friendly unit beside it.** `REQUIREMENT_PLOT_ADJACENT_FRIENDLY_UNIT_TYPE_MATCHES` and
`_TAG_MATCHES` take a unit of the same player, of an ally, or of a city-state the player
is Suzerain of. So an ally's Hoplite serves a Hoplite. CIVVIS asked for one of its own
there, and had the rest right. A Llanero counts its own player's only
(`EFFECT_GRANT_STRENGTH_PER_ADJACENT_UNIT_TYPE`).

**Fighting in a district.** `REQUIREMENT_PLOT_HAS_ANY_DISTRICT`, for Urban Warfare and
Marauding, takes a City Center and any finished district that is not pillaged. A
wonder's tile is none (`InternalOnly`). CIVVIS counted a pillaged district.

The "+1 per improved source" policies and governments count such a source: see "What is
paid by the source is paid for these too", above. A newly improved source can reach the
host's income one turn after ours.

## Measured: the live economy against the host, city by city (2026-08-16)

The rules-data audit above compares CIVVIS' *tables* with the game's. This
compares CIVVIS' *derived economy* with the game's, on a live mirrored seat —
the first stage of the differential stack described under Phase 4, shipped as
`tools/civ6_yield_drift.py`.

The mirror already corrects the board to the host: every own city carries a
host-to-model delta on its yields (and now on its Housing ceiling and Amenity
count, and on every worked plot where the export names the plot's yields), so
the numbers a viewer reads beside the Civilization VI window agree by
construction, and `tools/civ6_mirror_check.py` guards that per city. What those
corrections *hide* is how far CIVVIS' own model is from the game — the currency
every "what is a Library worth here?" is priced in. The instrument rebuilds the
decider's own board for every exported state record (`civvis_orders
--dump-mirror --turn N`), reads `city_yields_model` — the figure BEFORE the
correction — and diffs it against `city:GetYield` per city and per yield,
splitting the result into episodes that persist (a rule the model has wrong)
and transients (the host publishing a change one turn before or after the
model — a policy swap, a tech, a repair — which is timing, not a rule).

    python3 tools/civ6_yield_drift.py [run-dir] [--turns LO:HI] [--city NAME]

The first run over three completed Settler games named its causes, and the
fixes below shipped with it. Numbers are `|model − host| × turns` summed over
persistent episodes on run `civvis-20260816T011314Z` (turns 1–200, 8 cities),
the decider before this change against the decider after it, on the same
recorded exports; the whole-empire figures at turn 200 moved from
Production 183.8 / Gold 124.5 / Food 227.0 modelled against 178.8 / 131.2 /
220.0 reported, to 178.8 / 130.8 / 222.0:

| Yield | before | after | What was wrong |
|---|---:|---:|---|
| Production | 334 | 149 | a District plot in the host's worked list is a **specialist**, and the mirror imported it as a worked tile too — every specialist paid its slot yield AND the ground under the district (Cumae, two Campus + one Industrial Zone specialists: +2 Food, +4 Production for twenty turns) |
| Gold | 828 | 490 | Rome had only Trajan's leader ability; All Roads Lead to Rome (`TRAIT_FREE_TRADING_POSTS`, `TRAIT_GOLD_FROM_DOMESTIC_TRADING_POSTS`) is now `free_trading_posts` / `own_trading_post_route_gold` in `civs.json`, read by `Game::trading_post_route_gold` — Antium → Rome read +1 Gold in the host and 0 in the model for the route's whole life; the base rule (`TRADING_POST_GOLD_IN_FOREIGN_CITY` 1) pays foreign posts the same way |
| Food | 517 | 338 | the specialist double-pay above; the residual is tile-level and mostly the class only the host can know (below) |
| Science | 169 | 169* | a **pillaged building** was invisible: `HasBuilding` stays true for a raided Library and the export carried no pillage bit for buildings, so Antium paid +6 Science on a Campus the host had at +0 (t147–t170); `pillaged_buildings` now crosses (`CityBuildings:IsPillaged`) and the engine's existing pillage rule finally has its input. *Unchanged in this replay by construction: the export that carries the bit is new, so the episode closes on the next game |

Two findings could not be closed from totals alone, and are why the export
grew:

- **Fertility the ground remembers.** Rome on run `civvis-20260816T003229Z`
  read +12 Food and +5 Production over the model for forty turns, all of it on
  volcanic soil an eruption had left. Gathering Storm pays for a disaster with
  permanent tile fertility, cumulative and random; no rule reproduces it and no
  tile catalogue carries it. The mod now exports every worked plot's own
  `Plot:GetYield` (`worked[].yields`, `center_yields`), the mirror pays each
  plot what the host pays it (`observed_tile_yield_adjustments`, a delta like
  every other correction), and the instrument's TILES block names the exact
  plot — terrain, feature, resource, improvement — where CIVVIS' tile model and
  the host disagree.
- **A +4 Gold step in two cities on one turn** (Antium and Ostia, t102, both
  Library cities, nothing else in the export moved) was chased through
  policies, religion, envoys, city-states and trade routes without an answer.
  The mod now exports the host's own per-yield ledger, `City:GetYieldToolTip`
  (`yield_sources`, icon markup stripped) — the "+N from Buildings / Citizens /
  Districts / Trade Routes" a player reads in the city panel — so the next such
  step names its source instead of inviting a guess.

The export also gained the rest of the host's Housing ledger
(`housing_from_water/buildings/districts/civics/great_people/starting_era/great_works`),
the rest of its Amenity ledger (`amenities_great_people/religion/national_parks/
starting_era/improvements/districts/natural_wonders`) and its growth arithmetic
(`food_surplus`, `growth_threshold`, `growth_turns`, the three growth
multipliers), for the same reason: a modelled total that disagrees must be able
to name the term. Two model-side observations already fell out of the ledgers
that were there: Firaxis does not hand a luxury to the neediest city first the
way CIVVIS' allocator does (Rome sat at 3 luxuries → 0 with a deficit of three
while smaller cities held theirs; see "Luxuries go down one queue"), and the host's `amenities_needed` is
`ceil(pop/2)` exactly as `Game::city_amenities_required` has it.

What to expect from the instrument going forward: the two `after` columns are
this replay's floor, not the model's — the pillage and per-plot fields only
exist in exports written after this shipped. Run it on the first game the new
mod plays; the TILES and SOURCES blocks are where the remaining Food and Gold
episodes will name themselves.

### Round 2: what the first per-plot game named (2026-08-16, run `civvis-20260816T040537Z`)

The first game exported with plot yields and the host's ledgers made the
remaining causes legible in one pass. Grouping the 849 worked-tile
disagreements by (terrain, feature, resource, improvement, delta) put four
signatures at the top; two were rules, two were state only the host holds:

| Signature | Count | Verdict |
|---|---:|---|
| Tundra under **Ubsunur Hollow**: host 1 Food / 1 Production / 2 Faith, model 2 Food | 389 | rule — a natural wonder's tile pays the wonder's `Feature_YieldChanges` and nothing from the terrain or hills under it (`Rules::tile_yields`) |
| Plains + Horses + Pasture: host 2/2, model 2/3 | 90 | state — the pasture was pillaged; `IsImprovementPillaged` now rides in the tiles export as `p` and the mirror sets the tile |
| Floodplains (grassland and plains, with and without farms): host +1..+3 Food, +1..+2 Production over the model, varying by tile and turn | 143 | state — Gathering Storm river floods leave permanent fertility on the tile; no rule reproduces it and the per-plot correction carries it |
| Bare Plains Hills / Grassland Hills + Iron Mine: host +1 Food, mine paying nothing | 140 | state — a pillaged mine plus storm/flood fertility on the hill; same two mechanisms |

And the host's per-yield ledgers (`yield_sources`) settled three questions
that totals never could:

- **Loyalty does not touch Food.** "from Disloyal" / "from Wavering Loyalty"
  appears on culture, faith, gold, production and science in every banded
  city-turn (59 of them) and on food in none; a city in Unrest read "+7 from
  Worked Tiles", total 7, while `city_yields_inner` multiplied its Food by the
  band's **0**. `LoyaltyLevels.YieldChange` is the non-Food factor;
  `GrowthChange` is what a disloyal city pays, and `loyalty_growth_mult`
  already applies it. Fixed.
- **The Palace sits where the host's capital is.** Rome fell at t79; the host
  moved the Palace to Aquileia (`capital: true`) and the mirror paid it in
  Antium (the first city the export listed) to the end of the game — 5 Gold,
  2 Production, 2 Science, 1 Culture wrong in two cities, the largest
  persistent gap of the run. Every mirrored city now takes `IsCapital` from
  the export, rivals and city-states included, and `city_has_palace` follows.
- **"+2 from Incoming Trade Routes"** on Aquileia from t131 was Zhang Qian,
  activated there at t130 (`GREATPERSON_GOLD_FROM_INCOMING_FOREIGN_ROUTES`) —
  a rule the engine already has (`great_person_foreign_route_gold`) but the
  mirror could not count the routes it applied to: the export carried only
  routes this seat sends. Foreign and domestic incoming counts now cross per
  city (`incoming_routes`, gathered the way the shipped Trade Overview does,
  from every other player's outgoing routes); wiring the Great Person's
  permanent city effect from the `gp` event stream is the follow-up.

The ledger also confirmed two rates the model already had: 0.5 Science and 0.3
Culture per citizen (the tooltip truncates 0.29688 to "+0.2" — read totals, not
the printed decimals), and the Monument's "+1 from Modifiers" is its
full-loyalty Culture, which CIVVIS pays as `full_loyalty_culture`.

### Round 3: the audit's blind row, and the other civilizations (2026-08-16, run `civvis-20260816T115139Z`)

The next per-plot game put a new signature on top — every worked Fishing Boat
one Production under the host from the turn Colonialism landed — and chasing it
found two defects in **this audit**, not in the engine:

- **A duplicate Id in the shipped table.** `Improvement_BonusYieldChanges` keys
  its rows by `Id`, and Firaxis ships Id 225 twice (Camp/Gold/Synthetic
  Materials and Fishing Boats/Production/Colonialism). Keyed by Id, the loader
  kept one and dropped the other, so Colonialism's grant was never compared,
  never listed as "only in Civ VI", and never modelled. The table is now keyed
  by (improvement, yield, tech, civic) and `compare` treats a grant we pay that
  the game does not as a divergence rather than an unmeasured field.
- **The XML route once ignored `<Expansion>_RemoveData.xml` and ordered content
  packs lexically.** The core directories are filtered by `FILE_PATTERN`, which
  omitted the retirement files at modinfo `Priority="1"` (394 and 572
  `<Delete>` rows), while content packs such as Byzantium & Gaul declared their
  base rows and expansion overlays in `.modinfo`, not in filename order. The
  loader now follows those manifests, including priorities, so retired rows are
  removed and later overlays update the rows they actually follow. The complete
  installed Gathering Storm audit is zero divergent fields; the effective rows
  are Pike and Shot upkeep 4, Tagma 220/4/Cuirassier, Prasat 6 Faith with one
  Relic, Sukiennice 2 Gold, Tlachtli 2 Culture, and Eyjafjallajökull adjacent
  Food 1.

Both engine-side corrections that fell out are in `tree_effects.json`:
Colonialism `fishing_boats_production: 1` (and the engine's Fishing Boats
branch reads it), Robotics loses `pasture_production`. Fingerprint re-pinned.

**The other civilizations.** The standings' rival Science and Culture were
CIVVIS's own derivation from whichever rival cities happened to be visible —
usually none — the one column of the mirror a viewer could never trust. The
host reads them for every player (its World Rankings and Deal screens call
`GetTechs():GetScienceYield`, `GetCulture():GetCultureYield`,
`GetStats():GetTourism`, `GetTreasury():GetGoldBalance` on other players), so
the rival record carries `science`, `culture`, `tourism`, `gold`,
`gold_per_turn` (net), `faith`, `faith_per_turn`, and its technology and civic
counts. The mirror puts the balances directly on the rival seat and uses the
five host yield rates as host-to-model deltas, just as it does for seat 0.

The rest of the player HUD is now an explicit fog-safe `public_stats` aggregate
for the active civilization and every met major: city count, total population,
Food and Production per turn, World Wonder count, suzerainty count, and both
nuclear-device counts. The exporter totals a player's cities but does **not**
send the hidden city identities, positions, improvements, or units that made
those totals. CIVVIS holds that aggregate apart from its reconstructed city
records, so an unseen empire can correctly read seven cities and 49 population
without inventing seven map locations. Technology/civic counts and tourism are
also surfaced in the public observation. `civ6_mirror_check.py` PUBLIC compares
every current HUD total, economy rate, research count, and tourism figure per
rival seat.

Still open on the other civilizations, in order of value: rival cities'
districts and buildings are not exported (a rival city record is name, size,
health, walls, capital), so a rival's economy and defence are modelled from
population alone — `Plot:GetDistrictType` on every revealed plot would carry the
districts at least; a rival's techs and civics cross as counts, not names;
city-state envoy totals from all players (only ours cross today).

### Round 4: the age that never crossed (2026-08-16, run `civvis-20260816T132247Z`)

The largest gaps of the next game were all Production in one Golden Age:
Cumae −10 and −13, Arretium −9.9, Rome −7, for thirty turns from t182. The
host's own production ledger named the source in one line — "+14 from
Districts: +4 Industrial Zone, **+10 from Campus**" — and the database named
the rule: `COMMEMORATION_INUDSTRIAL_GA_CAMPUS_MODIFIER`, Heartbeat of Steam's
Golden Age half, every Campus granting Production equal to its Science
adjacency. Three things were wrong at once:

- **The age itself never crossed.** `golden_age`, `dark_age` and
  `heroic_golden_age` were exported and read by nothing; `Player::age` sat at
  its "normal" default on every mirrored board, so `dedication_active` was
  false for the whole of every live Golden Age and no Dedication ever paid.
  Now set from the flags (Heroic outranks Golden), every rebuild and sync.
- **Which Dedications were active never crossed either.** The mod now exports
  `dedications` — `Game.GetEras():GetPlayerActiveCommemorations`, the accessor
  the shipped EraProgressPanel lists from — as `COMMEMORATION_*` type names,
  and the mirror maps them onto its own ids (`civvis_dedication_name`).
- **The engine had Heartbeat of Steam wrong anyway** — +1 Science per
  Industrial Zone building, which no row grants. It now pays each active
  Campus's Science adjacency as Production; Reform the Coinage pays +3 Gold per
  specialty district in the destination of an international route (it was a
  flat 3 on every route); Sky and Stars loses an invented ×1.10 (its rows grant
  tech boosts, air-unit XP and Aluminum, no yield).

And one rule the engine had that Civilization VI does not: **an age multiplies
nothing**. `city_yields_inner` scaled every non-Food yield by ×1.10 in a Golden
or Heroic Age and ×0.95 in a Dark Age; the shipped `Modifiers` carry no yield
term keyed on PLAYER_HAS_GOLDEN_AGE or a Dark Age beyond the named
commemorations (and Suleiman's trait, Tsikhe). Removed. This binds natively —
CIVVIS-vs-CIVVIS Golden Ages are now worth their Dedication and their Loyalty,
which is what they are worth in the game.

The same run's TILES block put another host-only class on top: volcanic soil
paying +2 Food, +1..3 Culture, +1..3 Science over the model — the
`RandomEvent_Yields` table (eruption fertility, by severity and volcano, with
Science and Culture terms CIVVIS's own `disaster_food/production` never
carried). Only the host knows how many times a tile has been buried; the
per-plot correction carries it. Modelling Science and Culture fertility
natively is a follow-up for the eruption code.

### Round 5: the first game with everything exported (2026-08-16, run `civvis-20260816T155856Z`)

With plot yields, pillage bits, incoming routes, the age and its Dedications
all crossing, the first full game read persistent Production 9 and Science 21
(from 913 and 279 the game before). Two classes were left, both named by the
host's ledgers in one line each:

- **The capital's Gold: 44 modelled against 17 reported for thirty turns.**
  The host's capital ledger was "+1 Harbor, +5 Palace, +11 Worked Tiles" and
  nothing else; the model's 27 was Merchant Confederation's Gold per placed
  Envoy (7 + 6 + 13 + 1 Envoys at four city-states). The card is
  `MODIFIER_PLAYER_ADJUST_YIELD_CHANGE_PER_USED_INFLUENCE_TOKEN` — income paid
  to the PLAYER, on the top bar beside the city sum, never a line of any city's
  ledger — and Raj (`..._PER_TRIBUTARY`) and an Emergency's Gold per Envoy are
  the same shape. `city_yields_inner` had paid all three into the Palace city.
  They now sit in `Game::player_policy_yields`, banked at turn end with the
  founder-belief income and reported by every consumer of the per-turn figure
  through `player_yield_extras`. (God King stays a capital-city yield: its
  modifier is `PLAYER_CAPITAL_CITY_ADJUST_CITY_YIELD_CHANGE`.)
- **Two Culture short in every coastal city.** "+2 from City Center" in Rome
  and "+2 from Wonder" in Mediolanum, beside the +2 the model already paid on
  each specialty district: Nan Madol's
  `MODIFIER_PLAYER_DISTRICTS_ADJUST_YIELD_CHANGE` reaches every district plot on
  or beside Coast, and the City Center and each wonder's plot are district
  plots too. `city_yields_inner` now pays them.

Both bind natively. The remaining Culture residual of that run is the same
Nan Madol term through the game's other coastal cities and closes with it.

### Round 6: a correction is measured after everything it corrects for (2026-08-16, run `civvis-20260816T175306Z`)

`civ6_mirror_check.py` on the refreshed board read the rivals over by their own
growth — Nubia 174 Science against the host's 141, 329 Food against 229 — and
Ravenna 14.5 Science against 9.5. Two orderings, both mine: the rival seats'
corrections were derived before the loop that writes a rival city's Population
(rival cities are planted at one), so the delta was measured against a
size-one city and paid on the size-eleven one; and the seat's own Dedications
(round 4) were applied after its correction, so a Golden Age paid Free
Inquiry's Science on top of a delta measured without it. Rival seats are now
corrected last in `apply_observed_host_metrics`, and `apply_player_ages` runs
before it on both paths (and still after it for the era score). The regression
test fails on the previous ordering by exactly those margins.

**The other civilizations, continued.** The first item on the round-3 list is
closed: the tiles export now names the district (`d`) and wonder (`wo`) on
every revealed plot — any owner — and the mirror puts them on the rival or
city-state city that owns the ground (`apply_foreign_infrastructure`, rebuilt
from every export so a razed district does not linger; our own cities keep the
city record, which carries completion and pillage). A rival's Encampment,
Campus or wonder is on the board from the turn it is seen.

### Round 7: the World Congress, incoming routes, and three rules the ledgers taught (2026-08-16, run `civvis-20260816T200454Z`)

The instrument's largest remaining episode was Cumae's Gold, four under the
host for fifteen turns, against a host ledger line the model had never heard
of: "+4 from Incoming Trade Routes", opening the turn a Maori route arrived and
closing at t102 while the route still ran. The rules database names the
figure — `TRADE_ROUTE_GOLD_CULTURAL_DOMINANCE` is 4 too, but the modifier that
actually carries an incoming-route Gold of 4 is `INCREASES_TRADE_TO_GOLD`, an
`EFFECT_ADJUST_TRADE_ROUTE_YIELD_FROM_OTHERS` owned by no game table because
`Expansion2_Congress.xml` attaches it: World Congress resolution
`WC_RES_TRADE_TREATY` ("Trade Policy"), option A, alongside
`TARGET_ADD_TRADE_ROUTE`. Our own trade capacity had gone 1→2 at t82 and 2→1 at
t102 for the same reason. Four things follow, all shipped:

- **The mod exports what the Congress has in force**, every turn: `resolutions`
  (`GetResolutions(pid)`, the call the shipped CityPanel makes between
  sessions; only entries with a `ChosenOption` are in effect, the same call
  returns the unfinished ballot during a session) as `{type, option 1|2,
  target}` plus `congress_turns_left`. The mirror maps them onto the model's
  own `active_congress_effects` (`civvis_congress_effect`: player targets
  become seats, `RESOURCE_`/`DISTRICT_`/`BUILDING_`/`PROJECT_`/`FEATURE_`
  targets their CIVVIS node names, class-like targets the engine's own
  suffixes; Sovereignty targets are normalized to the six city-state types.
  Its A outcome pays each route to a city-state of the type (see "Sovereignty
  wakes the city-states' own Trade Route rows"), while its B outcome disables the
  matching unique Suzerain bonus. Arms Control and the victory resolution are reported
  as `congress:…` in the unmapped list) — and applies
  them BEFORE the host-to-model corrections, for the round-6 reason. An export
  without the field leaves the model's simulated Congress alone.
- **Trade Policy A pays the chosen player's destination city, not the sender.**
  The resolution's text says "+4 Gold to the sender"; what Firaxis ships is a
  FROM_OTHERS effect on the chosen player, the same shape as Zhang Qian's
  destination Gold and Cleopatra's, and the host's ledger agrees (a domestic
  incoming route paid nothing, the sender's origin nothing extra). The engine
  used to pay the origin +4 in `route_yields`; it now pays the destination +4
  per incoming international route.
- **Two treaties put the ban first.** `ResolutionEffects` gives the Global
  Energy Treaty `WC_RES_BUILDING_PRODUCTION_BAN` as `WhichEffect` 1 and the
  production bonus as 2, and the Deforestation Treaty `WC_RES_DEFORESTATION_BAN`
  as 1 and its Gold as 2. The engine had both the other way round until
  2026-12-24, so a live ban on Coal Power Plants read as half price. Every
  other resolution's effect 1 is the outcome the engine calls A.
- **Rival routes into our cities are on the board.** `game.routes` carried only
  our own, so every destination-side rule (Zhang Qian, alliances, this one)
  paid nothing on a mirrored seat. `incoming_routes.origins[]` now names each
  foreign route's origin city and owner; the mirror seats the route on the
  rival's city with the rival's seat as owner (`restore_incoming_foreign_routes`),
  reporting rather than guessing an origin that is not on the board.
- **Three more rules from the same run's ledgers, each measured on its opening
  and closing turn.** (1) A pillaged destination district still pays its
  `District_TradeRouteYields` row: Rome's pillaged Holy Site and Campus kept
  Cumae's domestic route at "+6 from Outgoing Trade Routes" (t81-95) while the
  model, skipping them, paid 4–5, and the gap closed district by district as
  each was repaired; and a route made to Aquileia while its Diplomatic Quarter
  lay pillaged paid the Quarter's Food and Production from its first turn
  (t144) — the row is for the district's existence, not a figure frozen at
  the route's creation. (2) A pillaged district is not adjacent to anything: Rome's
  Campus read "+8 from Campus" beside a Government Plaza and a Holy Site and
  "+6" from the turn after the Holy Site was pillaged (t82) until its repair
  (t96) — Natural Philosophy doubling a base that had lost its district pair;
  Aquileia's Industrial Zone and Campus lost the same point while the
  Diplomatic Quarter between them lay pillaged (t142-145). The count excludes
  pillaged neighbours in the live rule and the planner's cached count alike.
  (3) An unemployed citizen pays half a Gold: with every workable plot taken
  and no specialist slot, Rome's Gold ledger read "+0.5 from Population" for
  one idle citizen (t81-96), "+1" for two (t97-106) and nothing once new plots
  were worked (t107); no other ledger moved (Science and Culture per citizen
  are paid regardless). The model now pays `0.5 × (pop − employed)`.
  (4) Percentage modifiers SUM; they do not chain. Rome under Merchant
  Republic (10% Gold with a Governor) with Kilwa Kisiwani (15% for a Trade
  suzerainty) read "+25 (+4.5) from Modifiers" on a base of 18 → 22.5, where
  the model's ×1.10 × ×1.15 read 22.77 (t146-149); and "-10 (-2) from
  Amenities | +10 (+2) from Modifiers" on 21 read exactly 21.0 (t150), which
  ×0.9 × ×1.1 would have made 20.79. Every `ADJUST_CITY_YIELD_MODIFIER`-shaped
  term in `city_yields_inner` — government, policy, wonder, Governor, suzerain
  bonus, industry, the Amenity band, Loyalty, the difficulty handicap — now
  lands in one per-yield sum applied once (floored at −100%).

Housing in the instrument now compares the floor of the model's figure, since
the host never reports a fraction; the persistent half-Housing offset of a
Farm was noise, not a finding. `state_changes` names `resolutions` and
`dedications` changes on an episode's opening turn.

Replayed on the run with the round-7 binary: persistent Food 21→0,
Production 8→0, Science 20→0, Gold 99→70 — 60 of the 70 is Cumae's Trade Policy
Gold, which this run's export cannot carry (no `resolutions`, no route
origins) and the first game launched with the new mod will; the other 10 is Ostia's path.

### Round 8: the route's own path (2026-08-16, run `civvis-20260816T200454Z`)

Ostia → Aquileia read "+2 from Outgoing Trade Routes" (t144-154) against a
model that found one Trading Post: the host's trader follows roads, and its
road ran through Cumae; the model's `route_path_cities` walks a straight
line. Rather than emulate the pathfinder, the mod now asks it —
`Game.GetTradeManager():GetTradeRoutePath(...)`, the call the shipped
TradeRouteChooser draws — and files each city plot on the path (origin
excluded, destination included) that answers `HasActiveTradingPost(pid)` by
owner: `trade_routes[].posts_own` / `posts_foreign`. The mirror keeps them in
`Game::observed_route_posts` keyed by (origin, destination) and
`trading_post_route_gold` pays them (own posts at Rome's trait Gold, foreign
at `TRADING_POST_GOLD_IN_FOREIGN_CITY`) instead of walking; an export without
the fields, or a route the pathfinder could not answer for, walks as before.

**Open after round 8**: the first game launched with the new mod should be
read for the treaty, the seated routes and the path posts with
`civ6_yield_drift.py`.

### Round 9: the Dark Age cards were guesses (2026-08-16, run `civvis-20260816T223457Z`)

The first game with the round-7 mod opened its Dark Age at t57 with
Inquisition slotted, and every city's Science ledger read "-25% from
Modifiers" beside its Amenity band; the model docked 15. `policies.json`
had -15, with a note that read like a paraphrase, and so did every other
Dark Age card: they were CIVVIS's own approximations, not the shipped rows.
Audited against `PolicyModifiers` → `Modifiers`/`ModifierArguments`/
`RequirementSets` and `Policies_XP1` (era windows) in the live rules
database — the ordinary cards (adjacency, trade-route, colonial taxes) all
matched; only the Dark Age set did not:

- **Inquisition** −25% Science (was −15). **Monasticism** −25% Culture in
  EVERY city (`MONASTICISM_CULTURE_MODIFIER` has no requirement set; the
  code used to dock only cities without a Holy Site). **Robber Barons** +50%
  Gold with a Stock Exchange and +25% Production with a Factory
  (`BUILDING_IS_STOCK_EXCHANGE` / `BUILDING_IS_FACTORY`; the code had
  rewritten this to Bank-or-Shipyard on a note that names a requirement set
  which exists nowhere in the Expansion data). **Isolationism** +2 Food and
  +2 Production on domestic routes that stay on one continent
  (`Intercontinental=0`) — no route capacity, no Gold, which were both
  invented. **Letters of Marque** supplies +100% plunder from every unit, +100%
  Production and 2 Movement for naval raiders, and −50% Trade Route yields at
  both ends; it is modelled since 2026-12-25. **Elite Forces** +2 maintenance (was 1) and
  Industrial–Future (was Classical–Renaissance).
- **Six cards CIVVIS never carried**, now on the roster with the shipped
  amounts: Collectivism (Modern–Atomic: +2 Housing, +1 Food per worked
  Farm, +100% Industrial Zone adjacency, −50% Great Person points), Rogue
  State (Atomic+: +50% toward the Manhattan Project, Operation Ivy and the
  nuclear/thermonuclear devices; no Influence), Flower Power (Atomic+: −100%
  unit Production, +100% unit purchase cost, free Rock Bands, +50% concert
  Tourism), Cyber Warfare (Information+: +10 Combat against units of the
  Information and Future Eras; Grievances against you never decay), Automated Workforce
  (Information+: +20% project Production, −1 Amenity, −5 Loyalty per turn),
  Disinformation Campaign (Information+: −10% Science, −10% Culture, +3
  Favor per Broadcast Center).

`Yields::scale`, `Game::same_continent` and the destination-side route
yields gathered into one figure (`iys`) are the engine's new seams; the
policy effect vocabulary grows by `domestic_same_continent_trade_*`,
`trade_route_yield_pct`, `stock_exchange_city_gold_pct`,
`factory_city_production_pct`, `city_housing`, `farm_food`,
`great_people_pct`, `nuclear_project_production_pct`,
`project_production_pct`, `no_influence`, `unit_production_pct`,
`unit_purchase_cost_pct`, `rock_band_purchase_discount_pct`,
`rock_band_concert_tourism_pct`, `combat_vs_information_era`,
`no_grievance_decay`, `city_loyalty`, `favor_per_broadcast_center`.
Fingerprint re-pinned. The lesson generalises: a `note` that paraphrases
instead of naming the row it came from is a guess until measured.

**A placed district is not adjacent until it is built.** The same run's
Ravenna read its Commercial Hub one adjacency point over the host for thirty
turns (model 3, host 2) beside a city-state Encampment the tiles export
named — `Plot:GetDistrictType` answers from the turn a district is placed.
Our own placements — Puteoli's Campus beside its Hub (t108-119), Arpinum's
Industrial Zone beside its Campus (t131-140), Ostia's Theater beside its
Campus (t196-198) — held the neighbour's adjacency flat until the turn the
district completed, then moved it. The tiles export now carries `dc`
(`CityManager.GetDistrictAt(x, y):IsComplete()`) beside `d`, and
`apply_foreign_infrastructure` plants only what is built; our own cities'
records already carried completion.

### Round 10: a district project's per-turn yield is a city yield (2026-08-16, run `civvis-20260816T223457Z`)

Rome read 32.17 Gold against a model 25.20 for the three turns it ran
Commercial Hub Investment (t112-114), Ravenna 14.17 against 11.70 — the
host's ledger line is "+7.7 from Commercial Hub Investment", 30% of the
city's Production rate (`Project_YieldConversions.PercentOfProductionRate`:
Commercial Hub 30% Gold; Campus/Theater/Holy Site 15%; Encampment and
Harbor 15% Gold), filed as a base line the Amenity band then scales. The
engine already paid the conversion, but only inside turn processing; the
city's yield never carried it, so every project turn read short. It is now
computed in `city_yields_inner` from the finished Production rate, before
the percentage sum, and turn processing adds nothing on top.

**A city-state at war with the seat suspends its Envoy bonuses.** Ostia's
"+2 from Consulate" Culture (Caguana, three Envoys) went to nothing the turn
Caguana's new Suzerain brought it into a war against us (t90) and came back
the turn peace was made (t98); Rome's capital point from the same city-state
went and returned with it. `envoy_yields` now skips a city-state the seat is
at war with — the mirror already carries `minors[].at_war` onto the board.

**Exodus of the Evangelists pays +4 Great Prophet points a turn.** The
player-level Faith block read the host 3.7–4.6 a turn over the model for
t65-91: "+8 from excess Great Person points" against a model 3.45. Rome's
Holy Site, Shrine and Temple make 3 a turn; the Golden Age dedication
(`COMMEMORATION_RELIGIOUS_GA_GREAT_PROPHET_POINTS`, Amount 4) makes it 7,
and Classical Republic's 15% makes it 8.05 — the host's 8.04. With the
Prophet class exhausted every one of those points is Faith. Now in
`great_person_points_per_turn`.

### Round 11: the host houses its own Great Works, and Rationalism reads raw adjacency (2026-08-17, run `civvis-20260816T233226Z`)

- **A Relic the host kept in Rome's Palace read "+6 from GreatWorks" there
  while the model paid Mediolanum** — the model houses works by its own
  best-slot heuristic (a Relic goes to St. Basil's over the Palace), and for
  twenty turns Rome read 6 Faith under and Mediolanum 6 over. The export
  already names each work's city, building and slot; the mirror now keeps
  that placement (`Game::observed_great_work_housing`) and `housed_great_works`
  returns it for the seat instead of distributing.
- **Rationalism, Free Market, Grand Opera and Simultaneum read the district's
  own adjacency.** Ostia's Campus showed "+6" (3 doubled by Natural
  Philosophy) and Antium's "+4" (2 doubled) with Rationalism slotted, and
  neither city's Library or University earned a point (t153-169); the model
  paid both +3. `REQUIREMENT_CITY_HAS_HIGH_ADJACENCY_DISTRICT Amount=4` is
  met by the district's adjacency before the percentage cards, so the clause
  now sums the adjacency sources without the `adjacency_bonus` line.

### The pantheon is a complete class, and three more rows said the opposite of the game (2026-08-24)

The twelve pantheons the improvement socket could not express are modelled,
and `beliefs.json` now carries **all 23 of Civilization VI's pantheons**.
`civ6_fidelity.py` still reports **0 divergent fields across 27 tables**, and
the Beliefs table's *only in Civ VI* column falls from 22 to 5 — `holy_waters`,
`monastic_isolation`, `papal_primacy`, `stewardship` and `warrior_monks`, every
one of them a Follower, Enhancer or Worship belief. **No pantheon is missing.**

Each one needed engine surface, and the standard the five improvement
pantheons set — *one predicate rather than five* — is what decided the shape:

| pantheon | Gathering Storm | engine surface |
|---|---|---|
| Desert Folklore | Holy Sites +1 Faith per adjacent Desert | `PANTHEON_ROWS` in `src/game/adjacency/tables.rs` |
| Dance of the Aurora | …per adjacent Tundra | same predicate, second row |
| Sacred Path | …per adjacent Rainforest | same predicate, third row |
| God of War | Faith = 50% of a combat unit's strength, killed within 8 of a Holy Site, by game speed | `kill_rewards`, beside the identical promotion arm |
| God of Healing | +30 healing on and beside a Holy Site that works, whoever owns it | `pantheon_holy_site_heal_at`, added to every branch of `unit_heal_rate` |
| River Goddess | +2 Amenities **and** +2 Housing from a Holy Site on a river | `pantheon_river_holy_site`, one plot test, two callers |
| City Patron Goddess | +25% district Production while the city has no specialty district | `BuildSpeed::add_district` |
| Monument to the Gods | +15% Production toward Ancient/Classical wonders | `BuildSpeed::add_wonder` — the same `era <= 1` window two policy cards already use |
| Initiation Rites | +50 Faith per camp cleared, **and the clearing unit heals 100 HP** | `clear_barbarian_camp` |
| Lady of the Reeds and Marshes | +2 Production from Marsh, Oasis, Desert Floodplains | `player_tile_yields`, one plot predicate |
| Goddess of Fire | +2 Faith from Geothermal Fissure and Volcanic Soil | same predicate, second row |
| Earth Goddess | +1 Faith from Breathtaking Appeal | same predicate, third row |

Three families, three predicates. The three adjacency beliefs are one shipped
modifier over three plot tests (`MODIFIER_ALL_CITIES_TERRAIN_ADJACENCY` twice
and `..._FEATURE_ADJACENCY` once, each `DISTRICT_HOLY_SITE` / `YIELD_FAITH` /
Amount 1), so the engine counts the ring once and the belief names the plot; a
fourth row of that shape is data. The three plot beliefs are one
`MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD` each over a
`REQUIREMENTSET_TEST_ANY`, so the tile is asked once. River Goddess's two
halves share one requirement set and therefore one predicate.

⚠ **Desert Folklore and Dance of the Aurora each ship TWO rows** —
`TERRAIN_DESERT` and `TERRAIN_DESERT_HILLS` — which is one terrain here,
because CIVVIS carries hills as a flag on the plot rather than as a terrain of
its own. The test asserts both.

**★★★ Three more of the twelve are cases where a base-game row states the
opposite of the shipped rule**, which brings the running count to five. Every
id was checked against `Expansion2_RemoveData.xml` before being modelled, and
the compiled cache was confirmed to be a Gathering Storm cache first
(`GOD_OF_CRAFTSMEN_STRATEGIC_MINE_PRODUCTION` absent, `..._IMPROVED_*` and
`RIVER_GODDESS_HOLY_SITE_AMENITIES` present) rather than trusted:

| belief | base game | **Gathering Storm** |
|---|---|---|
| Earth Goddess | `PLOT_CHARMING_APPEAL`, `MinimumAppeal 2` | expansion **deletes** `EARTH_GODDESS_APPEAL_FAITH{,_MODIFIER}` and re-adds them on `PLOT_BREATHTAKING_APPEAL`, `MinimumAppeal 4` |
| River Goddess | `RIVER_GODDESS_HOLY_SITE_AMENITY`, +1 Amenity, no Housing | **deleted**; `..._AMENITIES` +2 and `..._HOUSING` +2 replace it |
| Lady of the Reeds | `LADY_OF_THE_REEDS_PRODUCTION`, +1 | dropped from `BeliefModifiers`; `..._PRODUCTION2` pays **+2** |

The Earth Goddess case is the sharpest: the id is deleted *and re-added under
the same name*, so a grep for the id in `Expansion2_RemoveData.xml` finds it
and a grep for the id in `Expansion2_Beliefs.xml` finds it too. Only reading
both, in load order, gives the shipped requirement set — and modelling the
base-game one would have paid this on roughly twice the map. Initiation Rites
is a fourth shape again: nothing is deleted, and Gathering Storm *adds* a
second modifier (`INITIATION_RITES_HEALING_DISPERSAL`, +100 HP) the base game
does not have, so a base-game reading is not wrong, merely half the belief.

⚠ **`FEATURE_FLOODPLAINS` is not "floodplains".** `PLOT_HAS_REEDS_REQUIREMENTS`
names `FEATURE_FLOODPLAINS`, `FEATURE_MARSH` and `FEATURE_OASIS` and does NOT
name Gathering Storm's own `FEATURE_FLOODPLAINS_GRASSLAND` or
`..._FLOODPLAINS_PLAINS`, and the shipped text says so out loud: "Marsh, Oasis,
and **Desert** Floodplains". A grassland floodplain pays nothing.

⚠ **The shipped text settles what the requirement sets leave open.** God of
Healing's `PLOT_ADJACENT_INCLUDE_HOLY_SITE` names no owner, but the string says
"in **your** Holy Site district, or any adjacent tiles", so a rival's Holy Site
does not heal our army. God of War's `PLOT_EIGHT_INCLUDE_HOLY_SITE` names no
owner *and neither does its string* — "within 8 tiles of a Holy Site district"
— so a rival's Holy Site does pay, and the test asserts that asymmetry rather
than assuming the two beliefs agree. God of War's string also ends "(on
Standard Speed)", Civilization VI's marker for a one-off yield that scales with
game speed, so it goes through `GameSpeed::scale`.

**The chooser did not need changing, which is the point of the last change to
it.** It has been a preference prefix over a roster read from the rules since
the five improvement pantheons landed, so twelve more names were reachable the
moment the data carried them;
`every_major_can_found_a_pantheon_when_there_are_more_majors_than_favourites`
still holds, and a new test asserts the stronger property directly — all 23
can actually be founded, one at a time, through `do_choose_pantheon`. The one
AI edit is `pantheon_effect_reach`, which prices the three new *per-worked-tile*
beliefs for the default-off `pantheon_reads_the_board` gene. The three Holy
Site adjacency beliefs are deliberately **not** priced there and the comment
says why: everything that function counts is paid on every qualifying tile the
empire owns, but an adjacency is paid on at most six plots around one district,
so multiplying by "desert tiles owned" would price Desert Folklore at ten times
what it can pay. Reading those honestly means ranking candidate Holy Site
plots, which is the district calculator's job.

⚠ **One measured arm did change, and it is written down rather than absorbed.**
`PANTHEON_PRIOR_STEP` makes a place on the shipped order worth one yield a
turn, so the prior spans the WHOLE ROSTER and a board read only overrules the
order when it pays more than that spread. The spread was eleven when
`pantheon_reads_the_board` was screened and it is twenty-three now, so the bar
a board read has to clear has roughly doubled. That is the stated design
holding rather than drifting — but it is a real change to what the gene does,
and the arithmetic was deliberately **not** rescaled to compensate: the arm has
a recorded screen (`docs/eval/2026-08-18-…-not-from-a-fixed-list.md`, parity
over 60 pairs), and quietly re-weighting a measured treatment inside a content
change would price an arm nobody re-measured. The gene is default-off, so
nothing shipped moves; `the_pantheon_is_a_constant_until_it_is_priced_against_the_land`
now asks for however many Deer the roster takes instead of a literal six, so
completing a class cannot silently retune the assertion again.

⚠ **The frozen anchor does not move, and this was checked by playing it rather
than argued.** `advanced_v1_plays_the_same_game_it_always_did` passes unchanged
— the same 18,596 decisions and the same `ANCHOR_BEHAVIOUR_FNV` across all five
profiles. It cannot move, for two reasons that hold together: the profiles seat
at most six majors, and `do_choose_pantheon` refuses every minor outright, so
only six pantheons are ever taken and the six-name prefix answers all of them;
and `legacy()` leaves `pantheon_reads_the_board` off, so the roster growing from
11 names to 23 shifts every prior by the same constant and reorders nothing.
`Rules::shipped().source_fingerprint()` moves, as the data changing should, and
is re-pinned with the reasons above.

### The rules data is at parity and the gap is coverage (2026-08-18)

`tools/civ6_fidelity.py --civ6 <install>` against the real Gathering Storm
install: **0 divergent fields across 27 tables**, 1,367 fields compared. The
numbers are right. What the report shows instead is the *only in Civ VI*
column — content the game has and CIVVIS does not model at all:

| table | only in Civ VI |
|---|---:|
| GreatPeople | 184 → **66** after #2142 and #2377 |
| Units | 58 |
| Promotions | 26 (16 of them spy promotions) |
| Beliefs | 22 |
| Projects | 17 |
| Policies | 11 |

**Pantheons were the largest coherent piece of that**: the game has 23 and
`beliefs.json` had 6. The pantheon is the earliest religious choice every
civilization makes, and religion decides about three quarters of the games on
the evaluator's own board.

Five were added, chosen because the existing per-improvement pantheon socket
already expressed them — `pasture_culture` and `fishing_boats_production` are
the same shape — so the engine surface is one predicate rather than five:

| pantheon | Gathering Storm | note |
|---|---|---|
| Goddess of the Hunt | +1 Food, +1 Production from Camps | |
| Stone Circles | +2 Faith from Quarries | |
| Goddess of Festivals | +1 Culture from Plantations | ⚠ expansion **deletes** the base game's Food row |
| Religious Idols | +2 Faith from Mines over Bonus/Luxury | two modifiers, one per class |
| God of Craftsmen | +1 Production, +1 Faith from improved Strategic | ⚠ expansion **deletes** the base game's Mine-only row |

Two of the five are cases where a compiled cache from a base-game machine
states the opposite of the shipped rule. Every id was checked against
`Expansion2_RemoveData.xml` before being modelled, which is the discipline the
entry below exists to enforce.

**★★★ And the content would have been unreachable.** The AI's pantheon chooser
was a hand-written list of exactly the six that existed, tried in order,
stopping at the first that took. A pantheon is exclusive, so in an eight-player
game — the `audit` and `soak` default — the seventh and eighth empires found
every name taken and founded **nothing**, holding the faith for the rest of the
game. The list is now a preference prefix over a roster read from the rules,
which is what the follower and founder choosers twenty lines below it have
always done. `every_major_can_found_a_pantheon_when_there_are_more_majors_than_favourites`
fails against the old list with two empires reading `None`.

⚠ The frozen anchor does **not** move: its five profiles have at most six
majors, so the named six still answer every one of them and no rated game
changes. That also means these five are not yet reachable on the six-player
deployment profile — they are reachable in eight-player games, and they are
what the live mirror needs to represent a rival's pantheon at all.

**Twelve pantheons remain**, and they need engine surface the improvement
socket does not provide: Holy Site terrain and feature adjacency (Desert
Folklore, Dance of the Aurora, Sacred Path), post-combat yields (God of War),
healing (God of Healing), district amenities and housing on a river (River
Goddess), first-district production (City Patron Goddess), wonder-era
production (Monument to the Gods), barbarian-camp dispersal faith (Initiation
Rites), feature yields (Lady of the Reeds and Marshes, Goddess of Fire) and
appeal (Earth Goddess). Their authoritative definitions are in the install.
→ All twelve landed on 2026-08-24; see **The pantheon is a complete class**
below.

### The Founder beliefs were already right, and a compiled cache said otherwise (2026-08-18)

**This entry is a retraction, and the most useful thing in it is how the
mistake was made.**

`tools/civvis_inert.py` gained a mirror direction — which keys does the engine
*price* that no data supplies — and it reported four dead arms in
`founder_belief_yields`: `gold_per_followers`, `culture_per_foreign_followers`,
`faith_per_foreign_city`, `gold_per_foreign_city`. Reading the compiled
gameplay cache at `Cache/DebugGameplay.sqlite` showed modifier ids that named
the distinction outright — `TITHE_GOLD_FOLLOWER`,
`WORLD_CHURCH_CULTURE_FOREIGN_FOLLOWER`, `PILGRIMAGE_FAITH_FOREIGN_CITY`,
`CHURCH_PROPERTY_GOLD_CITY` — so #2049 rewrote `beliefs.json` to match, on the
argument that Civilization VI pays a founder for converting its rivals.

**The cache held the base game.** It is whatever ruleset Civilization VI last
ran, and `civ6_fidelity.py` has refused a non-Gathering-Storm reference since
#1946 for exactly this reason — but that refusal lived in `main`, and #2049
opened the same file with three lines of `sqlite3` and never met it.

`Expansion2_RemoveData.xml` deletes all four of those modifiers.
`Expansion2_Beliefs.xml` replaces them:

| belief | base game | **Gathering Storm** | `beliefs.json` |
|---|---|---|---|
| Tithe | +1 Gold per 4 followers | `TITHE_GOLD_CITY` — **+3 Gold per following city** | `gold_per_city: 3` ✓ |
| World Church | +1 Culture per 5 foreign followers | `WORLD_CHURCH_CULTURE_FOLLOWER` — **+1 Culture per 4 followers** | `culture_per_followers: 0.25` ✓ |
| Pilgrimage | +2 Faith per foreign city | `PILGRIMAGE_FAITH_CITY` — **+2 Faith per following city** | `faith_per_city: 2` ✓ |
| Church Property | +2 Gold per city | **deleted** | absent ✓ |

The data was correct on all four. #2050 reverted it, and the revert is verified
rather than asserted: the frozen anchor returned to 18,572 decisions and
`0x3bda_c2f2_b84d_30fc`, and the ruleset fingerprint to
`fnv1a64:585ff2655ffd3a6d`, all unchanged from before #2049.

**Two things were kept, because both are real.**

- The mirror direction of `civvis_inert.py` stays, with the three arms waived
  by name in `BELIEF_YIELD_WAIVERS` and the ruleset reason spelled out for
  each. They are the base game's forms of beliefs Gathering Storm replaces, so
  the engine implementing both and the data selecting one is correct — and now
  it is *written down*, which it was not when #2049 read the same evidence and
  drew the opposite conclusion. `gold_per_foreign_city` has no belief of its
  shape in **either** ruleset and stays removed.
- `load_cache_database` now refuses a foreign ruleset itself rather than
  leaving that to its caller, with `require_gathering_storm=False` as the one
  named way past it, and a test that opens an empty database and expects the
  refusal. A guard beside the door protects only the people who walk through
  that door.

Gathering Storm's Cross-Cultural Dialogue is `BELIEF_YIELD_PER_FOLLOWER`
(+1 Science per 4 followers). `beliefs.json` paid the right rate on foreign
followers alone until 2026-12-24 ("Culture and religion rules taken from their
own rows").

### Faith at the empire level: unused Great Person points and a religion's own beliefs (2026-08-16, run `civvis-20260816T123936Z`)

Rome's Faith per turn diverged from the host by more than half, and the
city-by-city instrument could not see most of it because most of it is not in
any city. From t231 the host banked 100–113 Faith a turn while every city
together made 49 and the model read 33; Rome itself read 35 in the host and 23
in the model. Three causes:

- **Civilization VI pays the Great Person points of a class the empire can no
  longer earn out again as Faith, one for one.** The game core's
  `GetFaithFromUnusedGreatPeoplePoints` (`Player::GreatPeoplePoints`, visible in
  the shipped `.map` symbols); the top-bar tooltip files it under "from Other".
  A class is exhausted once the last named individual anywhere is claimed —
  the mod now says so outright (`great_person_exhausted`, a list so that
  "nobody exhausted" and "everybody exhausted" both encode; before it, a class
  with points and no `great_person_costs` entry was the same answer except
  on the turn every class was gone) — and the Prophet the moment the empire holds a
  religion, has one pending, or the map's religions are all founded. Measured
  across seven live games as the balance's next-turn change minus the city
  sum: after the last Great Scientist was claimed the empire gained the Campus
  rate to the point (ratio 0.97–1.10, 19–32 turns per game), a Holy Site's
  Prophet points arrived as Faith from the turn we founded a religion (with
  other Prophets still on offer) or the map ran out of them, and by t239 the
  five exhausted classes paid 60 a turn. `Game::great_person_class_earnable`,
  `unused_great_person_faith` and `player_yield_extras` carry it; the mirror
  reads the host's roster into `live_great_person_exhausted`; the HUD, the
  `--dump-mirror` JSON and the player-level correction all add the extras.
- **A religion's follower beliefs belong to the city that follows it, whoever
  founded it, and the mirror could not say which religion held which belief.**
  Rome and Ostia followed a Catholicism founded elsewhere; Divine Inspiration
  (`MODIFIER_SINGLE_CITY_ADJUST_WONDER_YIELD_CHANGE`, +4 Faith per Wonder in a
  following city) was neither in `beliefs.json` nor attributable from the
  union `taken_religion_beliefs`. The mod now exports each religion with its
  founder and beliefs (`religions`), the mirror seats them on the founder's
  seat (rivals hold seats in host order), and Divine Inspiration, Reliquaries
  (`MODIFIER_SINGLE_CITY_ADJUST_GREATWORK_YIELD` ScalingFactor 300 on Relics,
  which is three times the yield; until 2026-12-24 four times was paid),
  Lay Ministry (`BELIEF_YIELD_PER_DISTRICT`: +1 Faith per Holy Site, +1
  Culture per Theater Square in following cities, to the founder) and Sacred
  Places (`BELIEF_YIELD_PER_CITY_WITH_WONDER`: +2 of each yield per following
  city with a Wonder) are modelled from the database's own modifier rows.
- **The export carried no host Faith rate to be corrected to.** `science` and
  `culture` were per-turn rates from the host; `faith` was a balance.
  `faith_per_turn` (`GetFaithYield`, the top bar's figure) and `faith_sources`
  (`GetFaithYieldToolTip`) now join the player-level correction,
  `great_person_points_per_turn` lets the model's per-class rate be judged
  against the host's, `civ6_mirror_check.py` guards the board's faith/turn,
  and `civ6_yield_drift.py` gains a PLAYER block — reading the host income
  from `faith_per_turn`, or on an older export from the balance's next-turn
  change where no purchase intervened.

Replayed with the new decider on the recorded run: Rome 35/35, Ostia
12.6/12.6, the empire 114.6 against a host income of 113 at t238 (the model's
Scientist rate is 31 to the host's 30 and its Writer 17 to 16 — the per-class
export will name that next), and the city-level Faith residual over t100–239
falls from 58.8 persistent + 94.8 transient to 0. Two smaller readings from
the same instrument stand open: the model's Great Person rates against the
host's once `great_person_points_per_turn` is in the export, and whether
Anarchy suspends the payout (the whole Faith line reads "No Faith due to
anarchy"; the engine follows that).

## The first behavioural reverse-legality audit (2026-08-31)

`tools/civ6_fidelity.py` compares this engine's **data** against the shipped
database, and that is the whole of what it compares. Every rule this document
marks "DLL — behavioural only" is, in practice, checked by nothing at all. On
2026-08-26 one of them turned out to have been wrong since the beginning of the
project: CIVVIS refused to let a unit move through a tile held by its own unit,
where Civilization VI forbids only *ending* a move stacked. See
`docs/MOVEMENT.md` for the rule and `src/game/movement_rule_tests.rs` for the
pins.

**The first of those instruments is now executable; cause-based refusal
reporting remains open.**

1. **Legality is now verified in both directions for observed local steps.**
   `CivvisControlAgent.lua` records `host_move` after the shipped
   `Events.UnitMoved` callback (the same callback shape appears at
   `Base/Assets/UI/TutorialUIRoot.lua:2733`), carrying the local unit and its
   prior and new offset coordinates. The state export seeds each unit's first
   position; a first sighting therefore emits no invented edge. Run

   ```sh
   target/ci/civvis_orders --mirror "$RUN" --audit-host-moves
   ```

   to replay every recorded host-admitted edge through
   `Game::can_move_observed_step`. The probe is a clone rebased at the host's
   reported source with a fresh allowance, so it checks structural legality
   (terrain, borders, stacking, hostile units and zone of control) rather than
   stale movement points, and cannot mutate the reconstructed game. Between
   state exports the audit advances its own local-unit shadow and removes
   recorded casualties; a previous host move is not left as a fabricated
   blocker for the next one. A step the unit left again on the same turn is
   asked as a crossing, since stacking is checked where a move ends. The roster
   size comes from the run's `seat` event. A Trader's own steps are unverifiable,
   since the host drives them, and our travelling Traders are off the board, as
   they are when the live seat plans. Its JSON report keeps `observed`, `comparable`,
   `model_allowed`, `model_refused`, `unverifiable`, and the full mismatching
   edges separate. Missing tiles, a missing mapping, and a non-adjacent or
   malformed event are uncertainty, never agreement.
2. **Refusals are still counted, not attributed.** The refusal census buckets by
   action kind, so 1,569 refused `move` actions is the finest grain available.
   Bucketing by *cause* — `own_unit`, `foreign_unit`, `zoc`, `border`, `mp`,
   `terrain` — turns the shape this defect made into a number somebody can look
   at. The reverse audit labels a *model* mismatch with the immediate visible
   cause, but it is not a replacement for an authoritative host-refusal
   taxonomy. After that lands, `own_unit` on a legal path is a CI ratchet.

⚠ The general lesson, and the reason this section is in this document rather
than a commit message: **every A/B in this repository plays both arms under the
same rules.** Gene screens, the Elo ladder, the Tactics bench and the doctrine
arena all cancel a rule error out of the control and the treatment identically.
Not one of them can see a missing rule, however large. Only a comparison
against the shipped game can, and today that comparison covers data and not
behaviour.

## What exactness can mean

Civilization VI's rules live in a closed DLL. Bit-identical random streams are
unattainable and unnecessary. The achievable contract has three clauses:

1. **Identical legal-action sets.** In any state both engines admit the same
   moves. This is the clause a trained policy is most sensitive to: an action
   CIVVIS allows and the real game forbids is a habit that transfers as a
   blunder.
2. **Bit-identical deterministic transitions.** Yields, costs, adjacency,
   movement, growth, research — every transition with no randomness in it
   agrees exactly, over a canonical state schema.
3. **Distribution-identical stochastic transitions**, plus forced-outcome
   replay: given a logged real game's random outcomes, CIVVIS reproduces it
   step by step.

Everything below is machinery for enforcing those three clauses. The order
matters — clause 2 is cheap to test statically and catches the largest bug
class, so it comes first.

## Phase 1 (shipped): rules data measured against the game database

The game ships nearly every rules constant as readable XML under
`Base/Assets/Gameplay/Data`, with expansion overlays in `DLC/Expansion1` and
`DLC/Expansion2`. Those files are the authority — the wiki is a secondary
source that lags balance patches, and CIVVIS' data was demonstrably carrying
pre-Gathering-Storm numbers because of it.

`tools/civ6_fidelity.py` loads that database in the game's own load order,
projects it onto CIVVIS' schema, and reports every divergence:

```sh
python tools/civ6_fidelity.py                      # markdown report
python tools/civ6_fidelity.py --max-divergences 0  # CI ratchet
```

What an ability is worth is an argument of a row of `Modifiers`, and the table
`Abilities` compares 175 of them with the numbers the engine reads.
`tools/civ6_ability_values.py` pairs each with its modifier. It has the abilities
that a ruleset CIVVIS plays gives another amount, not all of them. Those whose
rule is code have their amount in `data/abilities.json`, under the modifier's own
name. A modifier that no card, trait, building or unit has any more is worth 0.
The table `UnitProductionCards` compares the cards that hurry units, class by class
and era by era. It found one: Maritime Industries, Press Gangs and International
Waters have no row for `PROMOTION_CLASS_NAVAL_CARRIER`, and International Waters
hurried an Aircraft Carrier here.

It needs a local installation (auto-detected, or `--civ6` / `$CIV6_DIR`). It
reads the game files and never copies them into the repository; only the
divergence report is an artifact, which keeps the audit reproducible without
redistributing Firaxis data.

Two loader details are worth knowing, because getting either wrong silently
produces a clean-looking but false report:

- The XML uses attributes (`<Row Cost="80"/>`) and child elements
  (`<Set><Cost>730</Cost></Set>`) interchangeably. Handling only the first
  spelling drops every expansion rebalance and makes the base game look like
  the current ruleset.
- Each expansion ships a plain overlay and a `_Major` overlay per table; the
  `_Major` pass applies afterwards.

**Result of the first run:** 55 real divergences across units, technologies,
civics, buildings and districts. All are now resolved — 45 by correcting
CIVVIS' data, the rest by recording them as deliberate:

| Fixed | Examples |
|---|---|
| Gathering Storm rebalances CIVVIS had at vanilla values | Knight 180→220 production and 3→4 maintenance, Pikeman 200→180 and 3→2, Military Engineer maintenance 4→2, Shipyard maintenance 2→1 |
| Modern-era building costs, uniformly overstated | Factory/Stock Exchange/Military Academy 390→330, Research Lab/Seaport/Broadcast Center/Film Studio/Shopping Mall 580→440, Stadium 660→480, Airport 600→480, Zoo/Aquarium 445→360, Hangar/Food Market 465→380 |
| Sight radii left at the default | Spy, Naturalist, Helicopter, Rocket Artillery, Giant Death Robot all see 3 tiles, not 2 |
| Missing prerequisites | Cartography and Mass Production both require Shipbuilding |
| Future-era research frozen into one representative layout | Technology and civic nodes now carry the shipped `RandomPrereqs` flags and 2200/2300 or 3200/3300 column costs. Each match draws one connected two-column graph from its seed, shares it across every player, and stores the concrete graph in saves. |

`tools/fidelity_waivers.json` holds the accepted divergences, each with a
reason — purchase-only units store a Faith price where the database stores an
unpayable production cost, and the City Center is placed rather than produced.
Future-era randomization is no longer waived: the audit reads
`Technologies_XP2`, `Civics_XP2`, `TechnologyRandomCosts`, and
`CivicRandomCosts` directly. **That file is the fidelity roadmap: shrinking it
is the work.** Anything not listed there counts against the ratchet, which now
stands at zero for these five tables.

**Second wave (terrain layer):** the audit now also projects `Terrains`,
`Features`, `Resources` and `Improvements` — yields, movement, defense
modifiers, passability, housing, valid terrain/feature/resource placement,
reveal prerequisites, and the tech/civic-gated improvement upgrades of
`Improvement_BonusYieldChanges` against `tree_effects.json` — and loads the content packs a standard all-content
game enables (civilization, leader and landmark packs; scenario and
optional-mode data stays out). Where the game enumerates variant rows the
projection folds them onto CIVVIS' spelling: hills rows become the engine's
single hills rule, `*_MOUNTAIN` rows the one impassable mountain terrain,
lake plots the coast rows they really are, and an all-land enumeration means
"no terrain restriction". The wave surfaced 88 more real divergences, all
resolved. The largest:

| Fixed | Detail |
|---|---|
| Movement was max-based, the game's is additive | `move_cost = terrain + hills + feature`: Woods on Hills is 3 MP, not 2. Feature data now stores the database's `MovementChange` |
| Floodplains carried vanilla values | Desert floodplains 3→2 Food; grassland/plains floodplains add no yields at all; all three impose −2 defense like Marsh |
| Reef defense was on the wrong feature | The bonus Reef grants +3, Great Barrier Reef grants nothing |
| Pamukkale modeled as tile culture | Its real effect: +1 Amenity to the owning city, +1 more while the City Center is beside an Entertainment Complex ("Whose Amenity the Temple of Artemis and Pamukkale give") |
| 32 resources missing | Every Gathering Storm luxury and bonus resource now exists with exact class, yields, placement and improvement — including the manufactured four (Toys, Jeans, Perfume, Cosmetics) no tile improvement works |
| Wrong valid-placement lists | Wheat is plains-only (plus floodplains), Stone grassland-only, Sheep spawn on grassland too, Uranium anywhere including snow; camps/mines/quarries/plantations/fishing boats accept their full resource sets |
| Oil Wells unlocked two eras early | Steel → Refining, as shipped |

The "Only in Civ VI" column measures scope rather than error — the units and
buildings CIVVIS does not model are almost all civilization uniques from DLC
packs. That column is the content backlog. **Features is now empty**: the eight
Natural Wonders it used to name (the Bermuda Triangle, Eyjafjallajökull, the
Fountain of Youth, Lysefjord, Païtiti, Mount Roraima, Tsingy de Bemaraha and
Sahara el Beyda) all exist, so CIVVIS carries the whole thirty-four-wonder
roster with the shipped yields, appeal, impassability and sight.

**The audit's own loader had two blind spots, and both of them libelled a
wonder.** Fixed together with the roster:

- An expansion ships a compatibility overlay that applies only when the *other*
  expansion is installed. `DLC/Expansion1/Data/Expansion1_Expansion2.xml` is
  Gathering Storm's rebalance of Rise and Fall content, but the Expansion 1
  manifest declares it before `Expansion1_CoreContent`; Pike and Shot's later
  row therefore remains at the shipped 4 upkeep. The old XML route deferred
  that overlay until the end and falsely produced 3. The loader now follows
  the manifest, and its result agrees with the compiled cache.
- `RemoveData` files were excluded as cosmetic. They are how the later packs
  retire content: Byzantium & Gaul deletes the Biosphere's `+8 Science` when
  Gathering Storm is active, so the audit reported CIVVIS as missing a yield it
  is correct not to have. Loading them also retired Twilight Valor and Letters
  of Marque, which was wrong: that file belongs to the Dramatic Ages mode (see
  "Policies" above). CIVVIS removed both cards and treats any policy that exists
  only on its side as a fidelity divergence, so that a future retired card
  cannot hide behind the report's informational "Only in CIVVIS" count.

With both fixed, **Wonders and Features compare 53 and 50 entries with zero
divergences and nothing missing on either side.**

**District adjacency (parallel session):** `District_Adjacencies` joined to
`Adjacency_YieldChanges` against each district's per-source `adjacency` map,
dividing every rule's yield by its `TilesRequired`. It surfaced one wrong
Industrial Zone Mine rule, now fixed. This projection is the case that
justifies the whole approach: reading the XML by hand said Wonder adjacency
was +1 Culture, because the base row says `YieldChange="1"` and Rise and
Fall raises it to 2 through a separate `<Update>` element. The loader
applies overlays; eyes skimming a dump do not.

**Third wave (content layer):** `Wonders` (cost, prereqs, yields, housing,
amenities, regional ranges, great-work slots, great-person points, and the
whole placement predicate — terrain, required features, coast/lake/river,
adjacency), richer `Buildings` (housing, amenities, citizen slots, yields,
districts, great-work slots), `Policies` (slot + civic), `Governments`
(slots, influence, prereqs), `Beliefs` (classes), `UnitPromotions`
(class/tier/prerequisite trees), and `Projects` (costs, districts, GPP,
yield conversions, cost progressions). Policies, governments and beliefs
were already exact; the rest surfaced 62 divergences, all resolved:

| Fixed | Detail |
|---|---|
| Naval Raider and Carrier promotion trees rearranged | Loot is tier 1 with no prerequisite, Homing Torpedoes tier 2, Silent Running tier 3, Wolfpack tier 4 — plus five wrong prerequisite lists (Armor Piercing, Hangar Deck, Folding Wings, Observation, Swift Keel) |
| Reactor-era project costs | Coal/Oil/Uranium conversions 300/360/480 → 200/300/400, Recommission Reactor 200 → 400, Operation Ivy 1200 → 1000 |
| Gathering Storm building values reconciled | Palace grants 2 Amenities (not 1), Biosphère +8 Science, and the effective Gathering Storm rows are Prasat 1 Relic slot and 6 Faith, Sukiennice 2 Gold, Tlachtli 2 Culture |
| Jebel Barkal double-counted | Its +4 Faith reaches every city within 6 tiles including its host; CIVVIS carried a local copy on top of the regional effect |
| Estádio do Maracanã was local | The game gives its 6 Culture and 2 Amenities to every city in the empire (regional range 100000) |
| Improvement siting was intersection-based | Civ 6 sites improvements through any of three routes — valid terrain OR valid feature OR valid resource. Farms on desert Floodplains and flat resource mines now place exactly as shipped |

**Fourth wave (triggers, villages, eras, constants):** `Boosts`, `GoodyHuts`,
`Eras`, `GreatPersonIndividuals` and a curated `GlobalParameters` mirror are
audited — 22 tables at zero unwaived divergences. The finds this wave:

| Fixed | Detail |
|---|---|
| Nearly every Eureka/Inspiration was wrong | 109 of ~110 boost entries corrected to the shipped trigger, count and target; the engine trigger vocabulary grew from 16 to 45 forms (meet a civilization, improve a specific resource, government slot counts, continents, alliances, promotions-class kills…), several data triggers that silently never fired now do, and the boost grant is per-row data (40%, Near Future Governance 90%, +10 points for China) |
| Tribal villages used a lean 4-outcome table | The shipped seven-category, 22-reward table with exact weights, turn gates, city gates and amounts now drives rewards (`data/goody_huts.json`); Gilgamesh's Epic Quest rolls the same table |
| Embarked strength was flat 10 | It climbs the shipped era ladder (10/15/15/30/35/50/55/55) via `data/eras.json` |
| Border growth used a homebrew curve | Borders now grow on the city's Culture against the shipped cost curve, 10 + 6 × plots^1.3 (was 15 + 8 × plots fed by 1 + Culture/2) |
| Great Person costs | Recruit costs follow the shipped per-era ladder (30…1320); two prophets carried invented prices |
| Constants verified | Growth curve/thresholds, housing bands, fresh-water housing, amenity demand (GS zeroes the free Amenity), city spacing, corps/army bonuses, amphibious/river combat modifiers, barbarian XP caps — and the damage roll: a whole number from 24 to 35 times 1.04^Δ ("The host's blow") |

**Fifth wave (the unit lifecycle):** `UnitUpgrades` and the `Units` column
`MandatoryObsoleteTech` are now projected alongside every other unit field,
which closed the largest remaining behavioural hole in the audit: CIVVIS
carried neither, so no unit ever retired and no unit ever upgraded. An
Information-era empire still fielded — and still trained — Slingers.

| Fixed | Detail |
|---|---|
| No unit ever became obsolete | 33 units carry the shipped `MandatoryObsoleteTech`; researching it removes the unit from every production and purchase menu and from every queue |
| No unit could ever be upgraded | 52 units carry their shipped `UnitUpgrades` successor, reachable through the new `upgrade_unit` action |

⚠ **This paragraph used to say the per-Production factor "lives in the
executable" and that `10 + 2 × Production difference` was community
documentation. Corrected 2026-08-23 (#2372): every term is a shipped
`GlobalParameters` row, and the arithmetic was read out of
`GameCore_XP2_FinalRelease.dll` rather than guessed at.**

`Rules::Units::Instance::GetUpgradeCost` reads **six** rows, not two:

| parameter | value | role |
|---|---:|---|
| `UPGRADE_BASE_COST` | 10 | the constant term |
| `UPGRADE_NET_PRODUCTION_PERCENT_COST` | **100** | takes *all* of the Production difference (Vanilla ships 75; Expansion2 replaces it) |
| `GOLD_EQUIVALENT_OTHER_YIELDS` | **2** | converts that Production to Gold — a separate row, and the whole of the "×2" |
| `PURCHASE_DIVISOR` | **5** | the quote is truncated, then rounded **down** to a multiple of 5 |
| `UPGRADE_MINIMUM_COST` | 15 | applied *after* the formation multiplier and any discount |
| `UPGRADE_MINIMUM_COST_LEVY` | 0 | the same floor for a levied unit |

So the familiar `10 + 2 × ΔProduction` is right, and it is right for a reason
nobody had written down: the percent row and the Gold-equivalent row are
different things that happen to multiply to 2. Reading it as one fudged
coefficient is what made it look unsourced — and a "fix" that removed the
factor of 2 would have halved every upgrade in the game.

⭐ **The transferable part is the method.** "It lives in the DLL" had stood as a
reason not to check. It is not one: the shipped binary can be disassembled, and
the `GlobalParameters` initializer names every field by offset, so a value that
is not in the database can still be *read* instead of inferred. Prefer that over
community documentation whenever a number is load-bearing.

**Sixth wave (bands, maps, routes, spawns):** `Happinesses`, `Maps`, `WMDs`
and more of `GlobalParameters` join the audit — 25 tables at zero unwaived
divergences. The finds: the amenity bands were wrong twice over (thresholds
from an invented ≥5 tier, values from the base game the expansions
rebalance — the shipped ladder is +20/+10/0/−15/−30/−100 growth and
+20/+10/0/−10/−20/−30/−40 non-food); roads now follow the shipped route
ladder (1 MP until Industrial-era routes at 0.75, Modern at 0.5) and bridge
rivers with Classical-era (medieval) routes instead of a technology;
resource map placement follows the union rule with hills-only (Sheep,
Copper, Iron, Coal, Diamonds) and flat-only (grains) forms honored — a
regression where feature-listed resources became feature-*only* is fixed;
barbarian camps keep the shipped placement floors (4 from cities, 7 from
camps), and each new outpost now receives its fortified anti-cavalry guard
and land/naval recon role; nuclear device stats live in `data/wmds.json`
with maintenance charged from data; the Cultural Heritage Inspiration now fires via a
full-museum theming proxy; and Gilgamesh aside, the six map-size profiles
and the alliance-leveling timeline verified exact.

**Seventh wave (routes per tile):** `Routes` joins the audit — 27 tables
at zero unwaived divergences. Roads are leveled per tile on the shipped
PlacementValue ladder: traders lay the best route their civilization's
era allows (Medieval from Classical, Industrial and Modern from their
namesake eras), each step is priced by the destination tile's route
(1 / 0.75 / 0.5 / 0.25 MP), river bridging is a route property (Medieval
and later, `SupportsBridges`) instead of a world-era check, and Military
Engineers lay Railroads for 1 Iron and 1 Coal once Steam Power is in —
no build charge, exactly as `Routes_XP2` and `Route_ResourceCosts`
price them.

### Data the engine never reads

`tools/civvis_inert.py` joins the other direction: every effect key in
`data/*.json` and in the league's `mods/better-balanced-game/*.json` against the engine that should consume it. Nothing enforces that
join, so a key can sit in the data doing nothing -- mistyped, refactored away,
or dropped by a rebase in a shared checkout. The last is not hypothetical: the
Sphinx's Floodplains Culture and Wonder-adjacency Faith survived in data for
fourteen iterations after their engine arm was lost, and no test noticed
because none covered them.

It reports zero unwaived keys across 629, with five waived in
`tools/inert_waivers.json` for consumption the string join cannot see. Run it
after any refactor that moves yield code.

**Eighth wave (the meteor):** the meteor shower lands in the engine. It is
**not** a game mode, although this section said so until 2026-11-09:
`GranColombia_Maya.modinfo` loads `GranColombia_Maya_Expansion2.xml` under
the `GranColombiaMaya_Expansion2` criteria, which any Gathering Storm game
meets, and only the `*_MODE.xml` files wait on `GAMEMODE_APOCALYPSE`. In the
live lane, with every mode verified off, 42 of 110 games showed Meteor Sites:
68 sites, all on unowned land. The export carries only plots the seat has
revealed, so that is a floor; one game showed six by turn 165. A Standard map
expects 3, 4, 6, 10 or 15 showers at disaster intensity 0 to 4 (Minimal, Light,
Moderate, Heavy, Hyperreal) and 20 under the
Apocalypse mode, on the shipped strike terrains outside anyone's territory
(since 2026-12-26 by the size of the map, on the wheel: "one disaster roll a turn").
Live sites also sat on Floodplains and an Oasis, which
`Improvement_ValidFeatures` does not list, so the event does not consult it.
Each strike leaves
the `METEOR_GOODIES` site whose one-entry table grants the most advanced
Heavy Cavalry the finder can field, in their nearest city, exempt from
resource upkeep (the shipped refund modifier). The tribal-village roll
keeps its seven categories — the meteor's table is its own goody type,
popped only by its own site.

**Ninth wave (the weather):** Gathering Storm's random disasters now
happen rather than merely being resolvable. Every class — volcanic
eruptions, river floods, droughts, and the four terrain-bound storm
systems — rolls each turn against a per-game budget, scaled by the lobby's
disaster-intensity setting and again by the warming already banked, and
resolves through the protection rules that were already modelled (Dams,
the Great Bath, Egypt's Iteru, Aqueducts, Flood Barriers, and Governors'
Reinforced Materials). Volcanoes now have the shipped active/dormant
split, eruptions bury the ring they reach and leave Volcanic Soil, storms
drift for three turns and pay for their damage with fertility, and
droughts hold their tiles for a span set by severity and game speed.

Two honest boundaries around it:

- **The rates are the shipped ones since 2026-12-24.** See "Closed: one
  disaster roll a turn". `per_game` and the intensity ladder remain for a
  ruleset without the shipped rows.
- **Fertilisation is the shipped `RandomEvent_Yields` table.** This bullet
  used to read "flood fertilisation stays off … until the shipped table
  can be read", and the table was on disk the whole time
  (`DLC/Expansion2/Data/Expansion2_RandomEvents.xml`). It rates each yield
  type separately, which is the part the engine had wrong twice over:
  `river_flood` and `blizzard` were at zero although the table gives them
  15–60% and 10–20% Food, and `Tile::disaster_production` was summed into
  every tile's yields while **nothing ever wrote it** — fertility was
  modelled as one Food roll. A plot Civilization VI pays 3 Food 3
  Production after an eruption was paid 3 Food 2 Production here.
  `fertility_chance` and `fertility_production_chance` now carry the
  shipped odds per severity, rolled apart, and an eruption's Volcanic Soil
  settles on the plots the eruption actually enriched — which is what
  `ReplaceFeature="true"` means on those same rows. Tornado and Drought
  have no rows and stay at zero.
- **Floods enrich their floodplains (2026-12-24).** Until this date the
  ruleset held one averaged flood rate and no flood read it:
  `resolve_flood` applied the damage and stopped, so a simulated river
  only took. Each of the three Floodplains features now carries its own
  rows (`fertility_by_feature`). In 60 logged games of 2026-12-22 the
  unimproved floodplains our seats saw gained, from every cause together:

  | Floodplains | Plots | Food | Production | Food per Production |
  |---|---|---|---|---|
  | Desert | 55 | 26 | 13 | 2.0 |
  | Grassland | 737 | 225 | 222 | 1.0 |
  | Plains | 485 | 339 | 68 | 5.0 |

  The rows give 2.9, 1.3 and 6.3 at the Moderate setting's own mix of
  severities, and less Food per Production as a warmer climate makes
  floods worse. A Dam and the Great Bath stop the damage and halve the
  chances (`RandomEvents.MitigatedYieldReduction` is 50); Egypt's Iteru
  and Liang's Reinforced Materials stop the damage alone. No sheltered
  city loses citizens to a flood.
- **Disasters take citizens and wound cities (2026-12-24).**
  `RandomEvent_Damages.POPULATION_LOSS` is a chance, for each struck tile,
  that the citizen working it dies; a City Center is always worked. The
  ruleset held a fixed count instead and took it only when the City Center
  itself was struck. Measured in 60 logged games of 2026-12-22:
  - Fire (101%): 35 times a city had one or two worked Woods or Rainforest
    tiles catch. In 25 it lost exactly that many citizens. In the other 10 its
    population stood level, and its food store shows that it grew that turn.
  - Floods that struck a City Center (15% Major, 25% 1000-year): the rows
    predict 21 citizens lost over 34 floods with 75 worked floodplains; 23
    were. Without the City Center's own roll they predict 15.

  `CITY_GARRISON` and `CITY_WALLS` take HP from a struck City Center, each
  rolled apart: 30 to 50 in a Major flood, 50 to 70 in a 1000-year one, 40 to
  60 and 60 to 80 in the two worse eruptions. No storm carries them. Every
  garrison loss logged in a flood lies between 30 and 66. A city keeps its last
  citizen, and its HP stops at 0; neither limit was measured.
- **A warm world ends it.** From the fourth sea-level rise floods and
  storms leave no fertility (`HaltsFloodFertility`,
  `HaltsStormFertility`). From the fifth, storms and droughts take
  earlier fertility away (`FertilityRemovalChance` 15, 30 and 45). The
  library (`f8f5f0`) takes that share of each yield a struck tile holds,
  whole points for certain and the rest by one roll: at 45%, 1 Food goes
  45 times in 100, and of 4 Food one goes for certain and a second 80
  times in 100. Floods and eruptions take none.
- **Science and Culture from a volcano** (2026-12-25). A Catastrophic
  eruption also leaves Science on 10% of its plots and a Megacolossal one
  on 15%; Vesuvius leaves Science on 25% and Culture on 50%. See "Every
  volcano by its own rows".

**Tenth wave (the fires):** forest and jungle fires break out, spread and
regrow (`src/game/fires.rs`). Like the meteor shower they are **not** a game
mode: their rows sit in `GranColombia_Maya_Expansion2.xml`, which
`GranColombia_Maya.modinfo` loads under the `GranColombiaMaya_Expansion2`
criteria that any Gathering Storm game meets, so a CPL lobby with every mode
off has them. Live games agree: 69 of the 100 live games recorded on
2026-11-12..15, every mode off, showed Burning Woods or Burning Rainforest in
the tiles export.

| Shipped row | CIVVIS |
|---|---|
| `RandomEvent_Frequencies`: Minimal 3, Light 4, Moderate 6, Heavy 10, Hyperreal 15 per class | `per_intensity_tiers` in `data/disasters.json`, at `--disasters 0..4` |
| `RandomEvent_Features`: Forest for `RANDOM_EVENT_FOREST_FIRE`, Jungle for `RANDOM_EVENT_JUNGLE_FIRE`; no `AvoidTerritory` | the fire breaks out on any tile of its feature, owned or not |
| `RandomEvent_Yields` Turn 0 / 2 / 6 | the tile turns Burning on the turn it catches, Burnt with +1 Food on its second turn, and its own feature again with +1 Production on its sixth |
| `SPREAD` 50%, turns 1–2 | on each of its next two turns a burning tile lights each neighbour of its own feature half the time; a lit tile keeps its own clock |
| `UNIT_KILLED_CIVILIAN`, `UNIT_DAMAGE_LAND` 50–100 HP, `IMPROVEMENT_PILLAGED`, turns 0–2 | each burning turn kills civilians except those that retreat ("Whom a disaster kills"), takes 50–100 HP from every other unit and pillages a buildable improvement; Reinforced Materials spares the tile |
| `Features.Settlement="false"` on the four fire features | no city is founded on Burning or Burnt ground |

The timing and the spread were also measured from those exports. On 40 of
the games (233 tiles catching), every one of the 204 regrowths seen came six
turns after the tile caught, two of them Burning and four Burnt; the regrown
tile paid +1 Food +1 Production over what it paid before in 146 of them (the
rest had been pillaged or worked differently in between); and all 102
spreads stayed in the fire's own feature. On 60 of them, a burning tile lit
each eligible neighbour on a given turn 49% of the time with one such
neighbour (164 tile-turns) and 54% with two (60).

`POPULATION_LOSS` 101 kills the citizen working the tile as it catches (see
"Disasters take citizens and wound cities"). `ChanceIncreasePerDegree="50"`
goes through the one climate multiplier every class shares, as the storms' and
floods' own values do.

**Both halves of every Dedication.** A Dedication in Civ VI is two rules,
not one: the Normal-Age half that turns the behaviour it names into Era
Score, and the Golden-Age half that only a Golden or Heroic Age switches
on. CIVVIS had the Golden halves and none of the Normal ones, which meant
choosing a Dedication in a Normal or Dark Age did nothing at all — and
since that Era Score is exactly what a Dark Age civilization climbs out on,
the ages below Golden had no engine behind them. All twelve Dedications
now carry both halves in `data/dedications.json`, including the two that
were missing entirely (Wish You Were Here, Bodyguard of Lies), with their
triggers wired to the seventeen moments that pay them. The per-Dedication
era spans are exact where the Civilopedia states them (Exodus of the
Evangelists through the Renaissance, Automaton Warfare and Wish You Were
Here in the last two eras) and era-appropriate where it does not.

**Dark Age policy cards.** A Dark Age also opens a Wildcard slot to
era-appropriate cards with no civic unlock: strong effects bought with a real
drawback. The five early cards detailed here are Isolationism (+2 Food/+2
Production on qualifying domestic routes, but no Settlers trained, bought or
settled), Monasticism (+75% Science in Holy Site cities, -25% Culture),
Inquisition (+15 Religious Combat Strength at home, -25% Science), Elite
Forces (+100% unit experience, +2 Gold per military unit) and Robber Barons
(+50% Gold with a Stock Exchange, +25% Production with a Factory, -2 Amenities
everywhere). They are offered only while the civilization is actually in a Dark
Age and inside the card's own eras, and an age change takes them back out of
their slot. Twilight Valor (+5 when a melee, cavalry or recon unit attacks, no
healing abroad) is modelled too, and so is Letters of Marque. An ordinary game
offers both; only the Dramatic Ages mode deletes them.

### Next inside phase 1

Known simplifications not yet expressed in data: civic-gated valid terrain
(farms on Hills at Civil Engineering, already era-exact through
`tree_effects`' hill_farms), wonders' widening `Building_ValidFeatures`
rows (CIVVIS is the permissive side there), theming (complete: an Art
Museum themes on three works of one type by three artists, an Archaeological
Museum on three artifacts of one era and three origins, each at +100%; the
section on what an Art Museum pays has the measurement), the DLL-side details of barbarian camp spawn cadence
(placement floors, outpost roles, naval production and boldness are modeled),
and WMD delivery detail
(the `WmdStrike` action launches on the shipped ranges, radii and fallout;
and the per-ring unit damage is the one number the database does not carry).

## Phase 2 (measured): the modifier engine

The size of this phase is no longer a guess. `tools/civ6_modifiers.py`
censuses the shipped `Modifiers` tables and reports 2,908 rows across 637
distinct effects, of which CIVVIS covers 1,620 rows — every one of them verified
row by row. Crucially the tail is long: 29 effects reach half the rows, and the
other half needs 608 more. See [MODIFIERS.md](MODIFIERS.md) for the ranked
backlog and the order of work.

### Why an interpreter

Nearly all Civ 6 *content* — leader and civilization abilities, wonders,
beliefs, policies, governors — is not code. It is rows in the `Modifiers`
table: an `EffectType`, arguments, and a `RequirementSet`, attached to a
collection of game objects. CIVVIS hardcodes these effects one at a time in
Rust, which is why every new civilization is an engineering task.

Implementing the interpreter instead of the content inverts that:

- Content correctness collapses into engine correctness. A few hundred effect
  and requirement types cover thousands of rows.
- Remaining scope becomes measurable. Log every unimplemented `EffectType` with
  the number of rows that reference it, and implement in frequency × impact
  order instead of guessing.
- Balance mods become a database swap. The competitive-multiplayer ruleset
  (BBG) is mostly SQL edits, so a modifier-driven CIVVIS gets it nearly free.

The first runtime slice is now checked in: `ModifierSpec` carries an explicit
`player`, `player_cities`, or `player_units` collection and a validated
`all`/`any`/`none` requirement set. The collector evaluates those predicates
against the current player facts without cloning state, and static rules-object
attachments reject contextual bundles rather than applying them unconditionally.
The catalog is now imported rather than empty. `tools/civ6_modifiers.py
--emit-catalog` reads the shipped `Modifiers`, `DynamicModifiers`,
`ModifierArguments` and requirement tables through the census' own loader and
baseline exclusions, and writes `data/modifiers.json`; the CIVVIS ruleset object
the game says owns each row attaches its bundle by name, and the loader folds
the game's number into that object's effect map. The import refuses what it
cannot say exactly — an effect it declares no translation for, a row carrying a
requirement set the runtime predicates cannot express, and any collection other
than the owner's own — so a refused row stays in the census as backlog instead
of executing as a guess. This is interpreter infrastructure and a first slice of
content, not a claim that the 637 effects are done: see
[MODIFIERS.md](MODIFIERS.md) for what is imported and what the next slice is.

## Phase 3: the ground-truth bridge

The real game cannot run headless or fast, so it can never be a training
environment — but it is an excellent *oracle*, and the same bridge doubles as
the evaluation and exhibition path that makes a CIVVIS-trained policy a Civ 6
policy.

Three components, all reusable:

1. **Logger mod** (Lua, gameplay context): serialize full state each turn plus
   the ordered `GameEvents` stream into the canonical schema. Two modes —
   omniscient for golden tests, `PlayerVisibility`-filtered for fair play.
2. **Action injector**: FireTuner speaks a local TCP console protocol, so Lua
   can be driven remotely and unit/city/player operations issued through the
   same request path a human client uses.
3. **Turn-0 import**: fix the map and game seeds, export via WorldBuilder
   (`.Civ6Map` is SQLite) and load the same start directly in CIVVIS.

The property that makes this work: with fixed seeds and an identical action
stream, a real game is reproducible. Every combat roll and goody hut replays,
so real games become perfect oracles without touching the DLL. The event stream
is also the empirical specification of the between-turns phase machine —
healing versus growth versus border expansion, barbarian and city-state
ordering — and ordering bugs are where near-clones die.

## Phase 4: the differential test stack

Escalating, each stage cheaper per bug than the next:

1. **Derived-value differ (static).** From any dumped real state, recompute
   every derived quantity — yields, adjacencies, combat previews, movement
   costs, housing, amenities, loyalty — and diff. Requires no dynamics.
2. **Action-replay differ (dynamic).** Replay logged action streams from turn
   0 with stochastic outcomes forced from the log; require per-phase state-hash
   equality; report first divergence by subsystem.
3. **Distribution tests.** KS-test each stochastic node — combat rolls,
   barbarian spawns, goody huts, climate events — against thousands of real
   samples.
4. **Fuzzing.** Random-but-legal action sequences injected into both engines,
   with delta-debugging minimization down to a small repro.
5. **CI freeze.** The golden corpus reruns on every rules change, so fidelity
   only ratchets up.

Oracle throughput is the bottleneck: real games run near real time, roughly one
game per hour per instance. Plan for a small fleet or weeks of soak, and lean
on distribution tests and fuzzing where oracle samples are scarce.

### The trace comparator (the dynamic boundary that is now executable)

`tools/civ6_differential.py` is the first reusable piece of stage 2. It compares
two JSONL traces without starting either engine, which makes it cheap enough to
run on every replay artifact and in CI:

```sh
python3 tools/civ6_differential.py \
  --oracle traces/stock.jsonl --candidate traces/new.jsonl \
  --require-contiguous
```

The selected transition records (by default `state`, `orders` and `turn`) remain
in source order. Each is keyed by `(turn, phase, occurrence)`;
reordering a phase, dropping a state, or appending a duplicate therefore fails
before a later matching score can hide it. The payload is canonicalised and
SHA-256 hashed, with the first differing JSON-pointer path and both leaf values
reported. `--json` emits the same result as a machine-readable report for a
golden-corpus gate. Exit status is 0 for equal traces, 1 for a semantic or
structural drift, and 2 for a malformed or contract-invalid trace.

Only transport envelope fields (`run`, `ctx`, revision and timestamps) are
ignored by default. Decision fields such as an order's `source` remain strict.
Set-like schema fields whose
order is not a transition (`techs`, `civics`, `policies` and religion lists)
are canonicalised as unordered; all other lists remain ordered unless a
reviewed `--unordered /path` waiver is supplied. A waiver is a schema decision,
not a way to make a failing replay green: the command records no silent
wildcards, and duplicate JSON keys, non-finite numbers, backwards turns and
missing selected turns fail closed. Live tails may opt into one unterminated
final line with `--allow-trailing-partial`; golden traces should not.

The repository now carries a small sanitized transition spine in
`tests/fixtures/differential/`. `tools/check_differential_golden.py` validates
its strict frame keys and canonical payload hashes, compares a transport-
reencoded candidate, and runs a deliberate mutation that must be reported at
the changed JSON pointer. The committed `manifest.json` is a reviewable hash
ratchet: changing a fixture or canonicalisation rules requires updating the
expected transition proof in the same change.

This corpus does not pretend to be a full turn-0 replay. The action injector
and forced-randomness recorder still have to produce the candidate trace. Once
they do, this boundary is the part that turns their output into a deterministic
first-divergence test instead of a final-score eyeball check. The hermetic
contract remains pinned in `tools/test_civ6_differential.py`, and the golden
ratchet runs in the required CI test job.

## Determinism rules for engine code

These already hold in CIVVIS and must keep holding, because clause 2 depends on
them: integer/fixed-point arithmetic in rules code (the game's own values are
integers, often ×100); no unordered iteration in game logic; per-subsystem RNG
streams with seeded, forced and recording modes; serialization to the same
canonical schema the logger emits, so diffing is trivial; a state hash per
phase; cheap snapshots so search stays affordable.

## Baseline configuration

Gathering Storm ruleset, standard DLC civilizations, NFP game modes off,
sequential turns. Free-for-all and official pre-game team relations and victory
rules are both supported. Simultaneous-turn multiplayer changes action
interleaving rather than transition rules, so the rest of the competitive
ruleset layers on after the sequential clone is exact. See
[COMPETITIVE.md](COMPETITIVE.md) for the tournament-specific boundary.

## The one-to-one map: what the host knows, what crosses, what the board reads (2026-08-26)

The operator's standing brief is that every feature of the live verification
game be mapped one-to-one onto the CIVVIS board, so that a decision taken on
the board is the decision the full state supports. This section is the audit
that brief produced on run `civvis-20260826T184456Z` (King, 150 turns,
abandoned under the 70 % rule), in three passes — the key-level map of what
the mod exports against what `src/mirror.rs` consumes, the inventory of host
state the mod never asks for, and the existing instruments run on the game —
plus one measurement none of the instruments made: **the host's verdict on
every order the board issued.**

### Measured: the border the host enforces and the board walked through

`orders.sqlite` holds every `MOVE_TO` the decider issued; the next `state`
export says where the unit stood. Joining the two, per target-tile owner:

| target tile | military `MOVE_TO`s | did not move | arrived |
|---|---:|---:|---:|
| city-state land, we are **not** Suzerain | 122 | **91 %** | 4 % |
| city-state land, we **are** Suzerain | 27 | 33 % | 51 % |
| rival land, no Open Borders, at peace | 37 | **86 %** | 0 % |
| rival land, at war | 8 | 62 % | 25 % |
| unowned | 187 | 40 % | 43 % |
| our own | 87 | 47 % | 36 % |

Scouts, Warriors, Skirmishers and Trebuchets, turn after turn, into ground
the host does not let them enter. 168 of the game's 288 `did_not_move`
verdicts are this one rule.

The rule, off the install: `LOC_CIVIC_EARLY_EMPIRE_DESCRIPTION` — "Unlocks
the abilities to **enforce borders** and grant Open Borders"; `CivicModifiers`
attaches `CIVIC_ENFORCE_BORDERS` to `CIVIC_EARLY_EMPIRE`; the Open Borders
concept page — "Without this agreement, entering another leader's territory
is an act of war, except with Religious Units"; `TypeTags` gives
`ABILITY_RELIGIOUS_ENTER_FOREIGN_LANDS` to `CLASS_RELIGIOUS` (Missionary,
Apostle, Guru) and `ABILITY_ARCHAEOLOGIST_ENTER_FOREIGN_LANDS` to the
Archaeologist, and to nothing else. A city-state's border is the same civic,
opened only to its Suzerain.

The engine had all of it — `Game::unit_has_territory_access` asks ownership,
war, the religious exception and `has_open_borders`. What it did not have was
the premise: `has_open_borders` answers *open* whenever the territory owner
lacks the `open_borders` tree effect, the correct rule that a civilization
without Early Empire has no border — and **a mirrored board never fills a
rival's or a city-state's civic tree**, so every foreign seat whose city was
in view read as pre-Early-Empire ground. The fogged seal
(`Game::closed_borders`) covers only ground whose owning city is unseen; the
moment the city came into view the seal handed over to a gate that always
said yes. The comment above that seal even records why it refused to consult
`has_open_borders`; nobody carried the reason across to the attributed arm.

Shipped: the mod exports `enforces_borders` (`GetCulture():HasCivic(Early
Empire)`, the accessor the mod already uses to count a rival's civics) for
every rival and city-state; the mirror writes it onto the seat as
`Player::borders_enforced`, re-read from every export; `Game::enforces_borders`
prefers it to the civic tree, and `has_open_borders` asks that. An export
without the key reads as enforced — the conservative answer and the measured
one. Ground attributed to a visible major that shuts us out now also counts
toward `sealed_border_owners`, so the passage-purchase lane can pay the seat
that actually blocks the road instead of only the one whose city is in fog.
Three tests pin the four openings — Suzerain, war, a grant, no border yet.

Since #13767 the mod no longer reads a rival's civics, so the key could only
say yes or nothing, and the mirror takes both for a shut border. Since #13789 a
rival's record comes without it: the deal menu that answered it cost a question
to the game for every rival on every look.

The rest of the `did_not_move` column is not one rule: frame-1/2 re-orders
for units that already spent their moves (`fr2` orders inside our own land
fail 53 %), barbarian zone of control (`zoc_adj` on 24 of the 141 unexplained
home-land non-moves — see LIVE_TACTICS.md on the pinned walker), cliffs (6),
and a fortified unit re-ordered to move (29). Each is measurable the same way.

### Measured: the mirrored seat paid itself the AI's handicap

`tools/civ6_yield_drift.py` on the same run: 299 persistent city-yield
episodes, **288 of them model-high**, and the ratios are constant across every
city and population — production and gold **×1.20**, science, culture and
faith **×1.08**, food **×1.00**. That is the King
`ai_yield_pct` `data/difficulties.json` had then (the game pays King's AI ×1.40
and ×1.16, corrected 2026-12-24) to the digit, food exempt because food is never handicapped.
`Game::handicap_yield_pct` withholds the bonus from `human_seats`, and no
mirror path ever put seat 0 there: on the board the seat this project plays
was an AI seat at King, paid the bonus the host pays only to its rivals. The
board's corrected totals hid it (`apply_observed_host_metrics` is a delta to
the host's number); every plan the seat priced on its own model — payback
windows, buy-versus-build, turns to a wonder — was priced in a currency 8–20 %
richer than the host pays. Shipped: `rebuild_from_state` marks seat 0 human;
a test pins that the human takes no yield handicap and the rivals keep theirs.

### Shipped beside those two

- **The tile delta's change key** was `owner × 1024 + feature`, so a Farm
  finished, a Mine pillaged, a road laid, a district placed or completed, a
  wonder finished, a barbarian camp planted or cleared re-sent nothing until
  the next full sweep (`TileExportEvery`, 4 on the ladder, 25 by default). The
  signature now carries improvement, pillage, route, route pillage, district,
  district completion and wonder. The camp case is the expensive one: camps
  reach `Game::barb_camps` from `im` alone.
- `strategic_resources` was consumed by the stockpile import and missing from
  the `STATE` schema allowlist, so every live record filed a
  `schema:state.strategic_resources` gap that was not one.

### Shipped: what the board knows about each rival, one-to-one (item 8, PR #2592)

What the `rivals[]` record carried about a met major before this: `techs`
and `civics` as COUNTS (the mod loops `GameInfo.Technologies()` /
`GameInfo.Civics()` with `HasTech` / `HasCivic` and sums), the aggregate
tourist pair, `dvp`, `military`, the space-race milestones, and one bit of
its civic tree — `enforces_borders`, exported because the board could not
derive it. No religion, no per-rival tourists, no Era Score, no routes. So
on the mirrored board a rival's era, unit roster and border were guesses;
the religion lane of the victory tracker counted a rival converted only
from the rival cities the seat happened to have seen; and a rival's route
income was CIVVIS's guess from a bare city.

Every accessor is one the shipped World Rankings screen calls on OTHER
players, quoted rather than recalled — the seat learns nothing a player at
the keyboard could not read there:

| key (`rivals[]`) | accessor | shipped line | where the board reads it |
|---|---|---|---|
| `tech_names`, `civic_names` | the same `HasTech`/`HasCivic` loops, collected | `CivvisControlAgent.lua` counts | ASSIGNED onto the rival seat's `Player::techs`/`civics` (`apply_rival_tree`, both import paths). `Game::player_era`, the unit roster and `Game::enforces_borders` (Early Empire's `open_borders` tree effect) now read a rival as they read a native player. `enforces_borders` stays the override: the bit when it crossed, else the tree when it crossed, else enforced. |
| `techs_researched` | `GetStats():GetNumTechsResearched()` | `WorldRankings.lua:55` (`g_victoryData.VICTORY_TECHNOLOGY`) | wins `ObservedPublicEmpireStats::techs` over the loop count → `VictoryRaces::techs` |
| `military_no_treasury` | `GetStats():GetMilitaryStrengthWithoutTreasury()` | `WorldRankings.lua:27` (`VICTORY_CONQUEST`) | `ObservedPublicEmpireStats::military_no_treasury` → standings (`obs.rs`), beside the ribbon figure `military` that folds the treasury in. No decision reads it yet. |
| `cities_following_religion` (and ours at top level) | `GetStats():GetNumCitiesFollowingReligion()` | `WorldRankings.lua:44` (`VICTORY_RELIGIOUS`) | `Game::cities_following_religion` → `VictoryRaces::cities_following_religion`, `obs.rs` `religious.cities_following` |
| `religion` | `GetReligion():GetReligionInMajorityOfCities()` → `GameInfo.Religions[i].ReligionType` | `WorldRankings.lua:2049` — the exact test the religion tab runs to mark a civilization converted | `Game::observed_majority_religion` → `Game::majority_religion_of` / `civ_follows_religion`, read by `victory_races` (`converted_civs`), `religious_conversion_tally` and `conversion_majority_pressure` in `ai/advanced.rs` — the victory-threat and denial logic. Without the key the board counts its own cities by the engine's `following × 2 > cities` rule, as before. |
| `tourists_visiting_us` | `Players[pid]:GetCulture():GetTouristsFrom(otherId)` — tourists visiting US from this rival | `WorldRankings.lua:1766` (the culture tab's "Visiting us" column) | `Game::observed_visiting_tourists[(0, rival)]` → `visiting_tourists_from`, the per-rival term `foreign_tourists` and `domestic_tourists` sum when the aggregate is absent |
| `era_score` | `Game.GetEras():GetPlayerCurrentScore(otherId)` | the top-level `era_score` accessor | `Player::era_score` on the rival seat, the slot `apply_player_ages` fills for ours; `obs.rs` standings |
| `trade_routes[]` `{origin_x, origin_y, destination_x, destination_y, destination_player}` | `city:GetTrade():GetOutgoingRoutes()` per rival city, kept only when BOTH ends stand on revealed ground | `TradeOverview.lua:60-78, 319-323` | `restore_rival_outgoing_routes` seats each as a route the origin's seat owns in `game.routes` when both cities are on the board (skipped otherwise; a route into our city that `incoming_routes` already seated is not doubled). Runs after `restore_active_trade_routes`, which clears `game.routes`. |

Every key is under `try(…, nil)` and `#[serde(default)]`: an older export
(the recording that predates this mod, `civvis-20260826T184456Z`) reads
exactly as before — verified by replaying t33 and t100 against the deployed
binary. Three mirror tests pin the rules on both import paths and the
missing-key case (`a_rivals_tree_by_name_seats_its_civics_and_derives_its_border`,
`a_rivals_religion_lane_reads_the_hosts_majority_and_city_count`,
`a_rivals_tourists_era_score_and_routes_reach_the_board`).

Not reached: nothing in `src/ai` compares Era Scores across seats or reads
the per-pair tourist term directly (only the sums do), so those two land
where the existing readers already look and wait for a decision that wants
them; `military_no_treasury` reaches the standings only. The mod still
exports a rival's cities only when their plot is revealed, so the host's
`cities_following_religion` and `religion` are the first rival facts that
cover ground the seat has never seen.

### Shipped: the host's production and purchase menus cross, and the board picks from them (item 2)

The mod now exports, for every one of our cities on every state export,
what the host itself would put on the Production panel (`CivvisMenus` in
`CivvisControlAgent.lua`; the loops are
`Base/Assets/UI/Panels/ProductionPanel.lua` 1898–2237 and 1632–1820, the
queue `ProductionHelper.lua:185`): `buildable` — every unit, building,
wonder, district and project `BuildQueue:CanProduce(hash, false, true)` says
can be STARTED now, with `GetXCost(row.Index)` and `GetTurnsLeft(hash)`, a
Corps/Army row where the results table allows one, and for a district the
plots `CityManager.GetOperationTargets(BUILD)` offers; `purchasable` — what
`CityManager.CanStartCommand(city, PURCHASE, …)` says can be BOUGHT now and
what `CityGold:GetPurchaseCost` charges, in Gold and in Faith; and `queue` —
the entries behind the head (`BuildQueue:GetAt(i)`), which never crossed.
Only what can start crosses; a listed-but-disabled item is not a choice.

On the board (`src/mirror.rs` `host_menus_from`, on both import paths):
`Game::host_buildable`, `Game::host_purchasable` and
`Game::host_district_plots`, keyed like the refusal sets.
`Game::can_produce` — the chokepoint `producible_items` and every BasicAi and
AdvancedAi production chooser read — refuses any unit, formation, building,
wonder, district or project the host's menu does not list: the positive gate
beside the `blocked_production` cooldown, which stays as the fallback for an
older mod. The purchase pricers (`building_purchase_cost`,
`building_gold_purchase_cost`, `building_faith_purchase_cost`,
`unit_purchase_cost_for_formation`) and both district-purchase enumerations
answer from the host's price, and an item off the menu is not for sale;
`item_cost_for_city` prices from the host's cost; `district_sites` keeps only
a complete host offer; the queue tail sits behind the head on `City::queue`.
An export without the keys — the recording this audit was made on — gates
nothing and prices exactly as before (replayed at t33 and t100 against the
deployed binary).

Found on the way: sixteen unique units (`UNIT_ROMAN_LEGION`, …), the two
water districts and three space-race projects had an OUTBOUND spelling in
`civvis_orders` and no inbound one, so a city building a Legion read as idle
and a refused Legion never reached `blocked_production`; the aliases are
symmetric now and `civvis_orders` pins the round trip for every orderable
name. Not reached: Corps/Army purchase prices (not exported), repairs and
Corporation products (the gate skips both families), and the engine's own
turn forecast for a candidate item, which crosses
(`Game::host_production_turns`) but no planner reads yet.

### Shipped in #2591: Free Cities on their seat, Amani once, `ri` and `embarked` read

Items 3, 4 and the read half of 11 below.

- **A Free Cities unit is a Free Cities unit, with its wounds.** `addUnitsOf`
  exported one as id/x/y/player/type behind `plotRevealed`, and both import
  paths handed every `hostiles[]` entry to `barb_pid` whatever its `player`
  said. One builder now serves both walks behind the barbarian gate
  (`PlayersVisibility[pid]:IsVisible`) with the full record — hp, moves, xp,
  promotions, charges, strength, fortify state — and a `free` flag; the mirror
  routes a `free` unit (or one carrying the exported Free Cities minor's
  `player`) onto the Free Cities seat, alive, and plants a unit the actor's
  own `units[]` already carries once. Found on the way: `LiveMirror::new`
  started its tracked foreign-unit lists empty, so the first `sync` never
  cleared a construction-time rival, city-state or hostile and its rebuild
  hp stood for the rest of the game; the lists now start from the rebuilt
  board.
- **Amani's Envoys are counted once.** `minors[].envoys` is
  `GetTokensReceived`, which already carries an established Ambassador's +2:
  La Venta read 5 → 7 at t145 frame 1 of run 184456Z, the export in which
  `GOVERNOR_THE_AMBASSADOR` first reported `established: true` there, with no
  envoy order to that player. The mirror stores the host's count net of her
  terms (`host_amani_envoy_terms`, from the export's own governor record, so
  the seed does not depend on `apply_governor_state` having run) and
  `reconcile_host_envoys` re-checks the board's own predicate once the
  governors are on it; the tie and Suzerain seeds work on the effective
  count. Replayed at t150 (`replay_city_state_envoys_against_the_host`):
  La Venta envoys host 7, board 7 (was 9); Suzerain none on both sides (was
  ours).
- **`ri` and `embarked` are read.** `Plot:IsRiver` sets `Tile::riverside`,
  which `Tile::has_river` — housing, fresh water, Iteru, river adjacency and
  placement — honours when the segment's holder is unrevealed and `rv` is 0
  (an edge along the sea is in `rv` and is no river, 2026-12-26);
  no crossing is invented. `Unit:IsEmbarked` is pinned to the observed
  position as `Unit::host_embarked` and wins over the "its tile is water"
  derivation while the unit stands there. `w`, `i` and `fw` stay unread on
  purpose: the terrain and feature names carry them.

### Shipped: the rival's own diplomacy crosses, both ways (ranked item 1)

Until this change the only diplomacy that crossed for a met rival was
`at_war`, `open_borders` (theirs to us) and `can_declare`, and the last was
mirrored as a faked denouncement (`denounced_until = turn + 1`) so that a
Formal War could be legal on a board whose own five-turn wait never matures.
`can_declare` says a war is legal; it never said whether it was ruinous. The
grievance ledger, the declared friendships, the alliances, the missions, the
promises and the visibility levels were empty on every live turn, and every
decision that reads them read nothing.

**What crosses now**, per rival in `state.rivals[]`, each accessor copied
from the shipped screen that calls it on the same objects in the same InGame
context, each wrapped in `try(…, nil)`:

| key | accessor | shipped line |
|---|---|---|
| `diplomatic_state` | `other:GetDiplomaticAI():GetDiplomaticStateIndex(us)` → `GameInfo.DiplomaticStates[i].StateType` | `DiplomacyActionView.lua:870,1473` |
| `our_grievances_against_them`, `grievances_against_us` | `GetGrievancesAgainst` — ONE signed balance per pair, `> 0` ours against them, `< 0` theirs against us; the mod reads both seats and splits it | `DiplomacyActionView_WorldCongressTab.lua:42`, `_AllianceRow.lua:46` |
| `grievance_change_per_turn` | `Game.GetGameDiplomacy():GetGrievanceChangePerTurn(them, us)` | `_WorldCongressTab.lua:78` |
| `alliance_type`, `alliance_level`, `alliance_turns_left` | `GetAllianceType` (`-1` = none) → `GameInfo.Alliances[i].AllianceType`, `GetAllianceLevel`, `GetAllianceTurnsUntilExpiration` | `DiplomacyRibbon_Expansion1.lua:24-27`, `_AllianceTab.lua:44` |
| `allied_with` (2027-01-01), the met majors it is allied with; `PlayerAside::shown_allies` on the board, where SiegeTheDay counts them as answering a war | `third:GetDiplomaticAI():GetDiplomaticStateIndex(rival)` → `DIPLO_STATE_ALLIED` | `DiplomacyActionView.lua:1524-1577` |
| `our_denounce_turn`, `their_denounce_turn`, `friendship_turn`, `denounce_time_limit` | `GetDenounceTurn` (each seat), `GetDeclaredFriendshipTurn`, `GetDenounceTimeLimit` | `DiplomacyActionView.lua:1486-1511` |
| `visibility`, `their_visibility_on_us` | `GetVisibilityOn` (the `GameInfo.Visibilities` index, 0–4) | `DiplomacyActionView.lua:992` |
| `open_borders_granted` | `theirs:HasOpenBordersFrom(us)` — the grant WE make | `DiplomacyActionView.lua:1429` |
| `delegation_at`, `embassy_at`, `their_delegation`, `their_embassy` | `HasDelegationAt` / `HasEmbassyAt`, both seats | the delegation actuator already calls them |
| `promises_made`, `promises_received` | `IsPromiseMade(other, PromiseTypes.*)` on each seat; a member is named from the requester's side (`DONT_SETTLE_NEAR_ME`), so ours = a promise we made | `_AllianceRow.lua:61-70` |

**Where the mirror puts it** — `apply_host_diplomacy` in `src/mirror.rs`, on
both import paths, assigned from every export so a lapsed state clears:
`DIPLO_STATE_DENOUNCED` → `denounced_until`/`denounced_since` on the side(s)
that denounced, from the host's denounce turn and time limit, so the board's
Formal War wait is the host's own clock; `DECLARED_FRIEND` → `friends_until`
both seats from the friendship turn; `ALLIED` → `alliances` both seats with
the host's kind, level and expiry (plus the friendship an alliance implies);
any other state clears all three. Independently: grievances on the aggrieved
seat's ledger under the offender (`Player::grievances[offender]`, the way
`add_direct_grievances` books them), `diplomatic_missions` both ways,
`promises` both ways as engine kinds (`no_settling`, `no_spying`,
`no_conversion`), `open_borders_until` for the grant we make, and a new
`Player::observed_visibility` that `Game::diplomatic_visibility` prefers to
its derivation. Every state, the attitudes included, also lands on the
rival's seat as `Player::observed_diplomatic_state` (its leader's standing
toward us, `DIPLO_STATE_` dropped), removed when an export carries none.
`civvis_orders --dump-mirror` reads it all back.

**Which decisions now read host diplomacy** (none of these changed; they
were reading an empty ledger):

- `AdvancedAi::preferred_war_opening` — the casus belli set it chooses from
  comes from `legal_actions`, whose `casus_belli_available` asks
  `denounced_long_enough` on the real `denounced_since`; an active
  denouncement of ours means WAIT for the Formal War, as the engine's rule
  says, instead of a faked one that was always "long enough"; `Denounce` is
  withheld while one is active.
- `legal_actions` (DIPLOMACY family) — `are_friends` / `are_allied` bar
  `DeclareWar`, every casus belli and `Denounce` against a declared friend
  or ally, as the host does.
- The alliance-partner filter (`grievances < 75`, `are_friends` +180, an
  existing alliance of the same kind excludes) and the coalition and
  joint-war partner screens (`grievances`, `are_friends`, `are_allied`) in
  `src/ai/advanced.rs` and `advanced/coalition.rs`.
- `relationship_opinion` (`agenda_opinion − grievances`), which ranks
  partners for embassies and deals.
- Combat strength (`game.rs`, the visibility-advantage modifier) reads
  `diplomatic_visibility` both ways.
- `has_open_borders` for THEIR units in OUR land reads the grant we make.
- `break_promise` reads the promise ledger when a settle, spy or conversion
  would break one.

Since #3814 the opt-in `befriend-the-strongest`
(`advanced/protective_friendship.rs`) offers a friendship only to a rival whose
attitude reads `FRIENDLY`, the one state from which the host's leaders value a
declaration (`DiplomaticActions.xml`: Worth 15 Friendly, −10 Neutral, −40
Unfriendly). A native board carries no attitude and chooses as before.

**What stays faked, deliberately.** When the host permits a declaration and
the board holds no active denouncement of our own, `denounced_until = turn +
1` is still written. The bridge has no `Denounce` order, so a board
denouncement never reaches the host; without the fake the planner would
denounce on the board every turn, be rebuilt without it and never declare —
the 81-turn, zero-declaration history that put it there. It is the one
board fact that is not the host's; the queue below carries the order that
retires it. A NEUTRAL rival we may declare on therefore still reads
`denounced` on the board.

**Not reached, and why.** `CanChangeDiplomaticState` is called by no shipped
screen, so its meaning is a guess — it is not exported as "can make peace".
`GetAgendasAndVisibilities` is reachable but has no slot on the board:
`Game::agenda_of` derives the historical agenda from the leader name that
already crosses, and a random agenda has no engine model, so agenda names
are not exported. `grievance_change_per_turn` crosses for the record and
`--dump-mirror`; no decision reads it (the board's own decay runs in
`Game::process_diplomacy`).

**Verified against the recording.** `civvis-20260826T184456Z` predates the
mod change, so every new key is absent and the mirror takes the fallback
path: `civvis_orders --explain` built from the merge-base and from this
change give byte-identical orders, `[why]` lines and notes at t33 (10
orders, `denounced=Some(34)` on both — the permission fake) and at t100
(11 orders, at war). The presence path is pinned by the tests.

Five tests in `src/mirror.rs` pin the rules:
`a_host_denouncement_and_its_grievances_land_on_the_board_and_a_neutral_export_clears_them`
(DENOUNCED with 50 grievances against us → their ledger holds 50, the
Formal War opens at `since + 5` and not before, NEUTRAL clears all of it),
`a_host_alliance_lands_with_its_kind_level_and_expiry_and_clears_on_neutral`,
`a_host_declared_friendship_lands_and_bars_war_until_a_neutral_export`,
`host_missions_promises_visibility_and_our_grant_cross_both_ways` (both
import paths) and
`an_export_without_diplomatic_state_keeps_the_can_declare_fallback`.

### Shipped: the unit's own affordances cross (ranked item 9)

Until this change the board derived four per-unit facts the host already
held: whether a unit can upgrade, to what and for how much; what it costs to
keep; how far it can move this turn; and whether a Spy is busy. Each was a
model of a host rule, and each model was measured wrong on the live seat:
`UPGRADE` was refused 253 of 862 orders (29.4 %) on `civvis-20260819T073218Z`
and 933 times over the 08-04/08-05 runs, because the board's territory,
successor and price rules disagreed with `CanStartCommand`; `SPY_GAIN_SOURCES`
was refused 195 of 862 (22.6 %) on the same run because every seat 0 Spy was
re-seated idle on every sync and handed the mission it was already on.

**What crosses now**, per unit in `state.units[]` for OUR units, each
accessor copied from the shipped screen that calls it in the same InGame
context, each wrapped in `try(…, nil)`:

| key | accessor | shipped line |
|---|---|---|
| `upgrade_to`, `upgrade_cost`, `upgrade_blocked_reason` | loose `UnitManager.CanStartCommand(unit, UNITCOMMAND_UPGRADE, true, true)` says a successor exists; strict `(false, true)` says it can start NOW and returns the results table whose `UnitCommandResults.UNIT_TYPE` names the successor and whose `FAILURE_REASONS[1]` is the block; `Unit:GetUpgradeCost()` is the bill. A unit with no successor exports none of the three; `upgrade_blocked_reason` is present exactly when a successor exists and the strict call refuses | `Panels/UnitPanel.lua:468-483` |
| `maintenance` | `UnitManager.GetUnitMaintenance(hash)`, or `GetUnitCorpsMaintenance` / `GetUnitArmyMaintenance` by `GetMilitaryFormation`, before `GetMaintDiscountPerUnit` | `Screens/ReportScreen.lua:314-338`, `ToolTipHelper.lua:705` |
| `religious_strength`, `max_moves` | `Unit:GetReligiousStrength()`, `Unit:GetMaxMoves()` | `UnitPanel.lua:2257`, `:2242` |
| `activity` | `UnitManager.GetActivityType(unit)` named through `ActivityTypes` — `sleep`, `hold`, `operation`, `awake`, `heal`, `sentry`, `intercept`, `no_activity`, `build`, `dig`, `cut`, `repair`, `spread_religion`, `launch_inquisition`, `evangelize_belief`, `excavate`, `designate_park`, `found_religion`; an unknown future value remains raw | `WorldTracker.lua:544-551`, `ArtDefs/UnitActivities.artdef` |
| `spy_operation`, `spy_operation_end_turn` | `Unit:GetSpyOperation()` (-1 → absent) → `GameInfo.UnitOperations[i].OperationType`; `GetSpyOperationEndTurn()` | `PartialScreens/EspionageOverview.lua:659-677`, `Popups/EspionagePopup.lua:450` |
| `spy_missions_available` | for an IDLE Spy in a city: `UNITOPERATION_SPY_COUNTERSPY` in our own city, `CategoryInUI == "OFFENSIVESPY"` in anyone else's, kept where `UnitManager.CanStartOperation(spy, op.Hash, cityPlot, false, true)` is true; names only, absent (never `{}`) when none | `Choosers/EspionageChooser.lua:196-213` |

And at the top level, beside `gold_per_turn`: `unit_maintenance_total`,
`building_maintenance_total`, `district_maintenance_total` —
`PlayerTreasury:GetUnitMaintenance()`, `GetBuildingMaintenance()`,
`GetDistrictMaintenance()`, the top panel's own breakdown
(`ToolTipHelper_PlayerYields.lua:22-26`). Same nil-not-0 rule as
`gold_per_turn`.

**Where the mirror puts it** — `record_host_unit_facts` on both import
paths (the `rebuild_from_state` plant loop, and both arms of the
`LiveMirror::sync` unit loop, before the movement allowance is taken) writes
`Game::host_unit_facts`, keyed by the board's unit id, with the successor
resolved through the same name resolver the unit itself crossed by and the
spy operations stripped to the CIVVIS mission kinds
(`UNITOPERATION_SPY_GAIN_SOURCES` → `gain_sources`, the exact inverse of the
bridge's verb). A unit that carries none of the keys — an older mod — leaves
no entry, and every reader then falls back to the board's own rule.
`apply_host_maintenance` writes `Game::host_maintenance` for the seat on
both paths, beside `gold_per_turn`.

**Which decisions now read it:**

- **The upgrade lane** — `Game::unit_gold_upgrade_detail`, the one choke
  point behind `legal_unit_upgrade_actions` (what the AI is offered),
  `unit_gold_upgrade_offer` (`ai.rs`, `obs.rs`) and `do_upgrade`. A named
  block returns the refusal before any board rule runs, folded onto the
  board's own vocabulary (`not enough gold`, `not enough strategic
  material`, `foreign territory`, `no unlocked successor`, else `the host
  refuses the upgrade this turn`), so no `UPGRADE` order is issued for a
  unit the host says cannot. A named successor is priced at the host's Gold
  and checked against the treasury this frame still holds; only the
  strategic material still comes from the board's quote, since the host
  says nothing about it beyond "can".
- **The bill** — `Game::unit_gold_maintenance` returns the treasury's unit
  total when it crossed; `infrastructure_gold_maintenance` the building +
  district totals when both did. That is what the
  `maintenance-aware-deck` policy counterfactual (`ai.rs`,
  `w.pol_gold * unit_gold_maintenance`) and the turn-end settlement
  subtract. `unit_gold_maintenance_cost` takes the host's per-type figure as
  the base in place of `maintenance × formation`, keeping the board's
  discount and surcharge terms exactly as `ReportScreen.lua:338` subtracts
  `GetMaintDiscountPerUnit` afterwards, so the disband order and the
  per-unit sum are host-true.
- **Movement** — `Game::unit_max_moves` returns the host's `GetMaxMoves`
  when it crossed, so `mirror_unit_moves` (the allowance every unit starts
  a frame with) and `units_short_of_movement` carry every road, promotion,
  Great General, policy and embarkation effect the host applies, not the
  board's model of them. The Trader and Spy zero rules run before it.
- **The Spy** — `seat_live_spies` seats a running operation as
  `Spy::mission` (kind, the city it stands in, the host's end turn) so
  `legal_spy_actions` offers nothing and `spy_mission_already_running`
  sees it; a Spy whose city is not on the board is held busy by
  `ready_turn` until the end turn instead. `spy_operation_actions` offers
  only missions in the host's menu when one crossed.

**Verified against the recording.** `civvis-20260826T184456Z` predates the
mod change, so every new key is absent and the mirror takes the fallback
path: `civvis_orders --explain` built from the merge-base and from this
change give byte-identical `[why]` lines, orders and notes at t33, t73 (the
run's one live `UPGRADE`), t100 and t113 (a `SPY_GAIN_SOURCES`). The
presence path was replayed by injecting the keys into one unit's `state`
record: at t73 a `LOC_UNITCOMMAND_UPGRADE_NOT_ENOUGH_GOLD` block on Scout
1441804 turns its `UPGRADE` into a `MOVE_TO` with nothing else in the turn
changed, the same successor without a block leaves the orders identical,
and at t113 `spy_operation: UNITOPERATION_SPY_GAIN_SOURCES` on Spy 3014668
removes exactly its `SPY_GAIN_SOURCES` order (16 → 15) — the order that
went out 18 times between t110 and t146 live. The deployed binary issues
both and files `schema:unit.*` gaps for every new key. Three tests in
`src/mirror.rs` pin the rules on both import paths:
`the_hosts_upgrade_verdict_prices_the_lane_and_a_named_block_silences_it`,
`a_spy_on_a_host_operation_is_not_retasked_and_the_hosts_menu_bounds_the_boards`,
`the_hosts_bill_by_source_and_the_units_own_upkeep_replace_the_boards_sums`.

**Carried, read by nothing yet.** `religious_strength` and `activity` reach
`host_unit_facts` for `--dump-mirror` and the fidelity instruments. The
host's religious figure is the displayed stat, like the exported `combat`,
and the board's `religious_combat_pressure` stacks its own situational
terms on the ruleset base; substituting it in would double-count the
promotions the host already folded. `activity` names the host's idle state
the board has no slot for.

### Shipped: the climate, the city-state's request and every delegation, plot appeal and sight, and the host's route prices (ranked items 7 and 10)

Four more channels the host knew and the board never saw. Each is exported
under `try(…, nil)` from the accessor the shipped screen calls on the same
objects in the same InGame context, consumed on BOTH import paths
(`rebuild_from_state` and `LiveMirror::sync`), and defaults to what the board
did before when the key is absent — run `civvis-20260826T184456Z` predates the
mod change and replays byte-identical (below).

**The climate (item 7).** `state.climate = {level, temperature, co2_total,
co2_ours, sea_level_turns, tiles_flooded, storm_pct, flood_pct, drought_pct}`
from `GameClimate.GetClimateChangeLevel` (`DLC/Expansion2/UI/Additions/
ClimateScreen.lua:1046`), `GetTemperatureChange` (:410),
`GetTotalCO2Footprint` (:128), `GetPlayerCO2Footprint(pid, false)` (:399),
`GetNextSeaLevelRiseTurns` (:447), `GetTilesFlooded` (:445),
`GetStormPercentChance` (:425), `GetFloodPercentChance` (:428),
`GetDroughtPercentChance` (:440). No accessor was dropped: each is guarded on
its own, so a ruleset missing one still sends the rest, and the object is
`nil` (never `{}`, which the mod's encoder writes as `[]`) where `GameClimate`
answers nothing. Where it lands: `Game::climate_phase` is the level, through
`Game::mirror_set_climate_phase`, which also marks `tile.flooded` on the
lowland bands the shipped `CoastalLowlands` table names for that level
(`COASTAL_LOWLAND_1M` floods at `RANDOM_EVENT_SEA_LEVEL_RISE2`, 2M at RISE3,
3M at RISE5 — the rows `apply_climate_phase` runs natively), a standing Flood
Barrier excepted, without the damage, the population loss and the moments a
native rise books, because the host booked those and the plot export shows
their result (since 2026-12-23 the phase is one below the level, and CO2 is
converted: "Favor lost to capitals and to carbon"); `players[0].co2_emissions`
is `co2_ours`; the rest sits on
`Game::observed_climate`, whose `co2_total` `Game::global_co2_emissions` now
prefers — the board only ever summed our own seat's emissions, since no
rival's cross. Who reads it: the Flood Barrier's price
(`cost_per_coastal_lowland × (1 + phase)`, since 2026-12-24) and maintenance,
the power-plant and Carbon Recapture valuations in `AdvancedAi`
(`climate_phase × clean_value`, `450 + 260 × phase + co2/500`), and
`tile.flooded` in the workable-tile and improvement-legality checks. Not
reached: `Game::storms` — the host exposes a storm's percent chance, not the
active systems' positions (no shipped screen enumerates them), so the board's
storm list stays its own. Nothing in `src/ai` reads `coastal_lowland` for
siting; that is a gene to write, not a channel to open.

A submerged tile is ordinary coast from then on ("will become submerged and
become coastal water tiles", the Civilopedia). In four Single Player games of
2026-12-24 a Harbor and two Water Parks were begun on one, so the engine allows
a district or a Wonder there. Before, it listed the tile and refused the order.

Most of what lay on the land is gone (2026-12-26, 4,480 tiles in 200 games): its
feature, improvement, district, Wonder and road. The owner stays, and so does the
continent. A resource goes too, an Antiquity Site as well, unless the sea is a
home to it: Oil and Amber, which have Coast in `Resource_ValidTerrains`, were there on
all 738 readings in view in 400 games, some under an Offshore Oil Rig or Fishing Boats
built later. The engine had cleared every resource, and the continent.

**The river goes under too, for the land beside it as well.** Each stretch along a
drowned tile is gone from the tile across it: 5,732 readings against 26, all 26 of one
plot that was sea already. That land keeps its other stretches. A City Center that
loses its last one has no fresh water. In 1,200 games 107 cities of ours did, and 104
then had the Housing of a coast: 3 where it was 5, or 6 with an Aqueduct where it was 7
(the Maya, who have 2 either way, among them). A Commercial Hub lost the 2 Gold of its
river the same turn, 10 of 10. The engine left the river running along the sea.
🟡 Three cities do not fit and nothing in the logs says why: (69, 25) in
`civvis-t12-20261214T170142Z` had 2 from then on, (26, 38) in
`civvis-t11-20261212T093252Z` kept 7, and (63, 7) in `civvis-t12-20261213T164909Z` had 5
again after four turns.

### Sunk land and what was handed out before (2026-12-27)

A bonus for tiles of one terrain asks a tile for its terrain when it is handed out, and
does not ask again when the sea takes the tile. So whatever a city had before the flood
goes on seeing the land, and whatever comes later sees Coast. CIVVIS asked every turn.

Bare sunk tiles worked by our cities, in two samples of 330 logged games:

| Bonus | It was there first | It came after the sea |
|---|---|---|
| Russia's tundra, 1 Faith and 1 Production | goes on, 338 of 338 and 360 of 360 | |
| Petra's desert, 2 Food, 2 Gold and 1 Production | goes on, 73 of 73 and 4 of 4 | |
| A Lighthouse, 1 Food on Coast | not paid, 847 and 692 readings | paid every time |
| Auckland, Production on Coast | not paid, 0 of 5 and 0 of 87 | paid, 1,206 of 1,206 and 218 of 218 |

A Lighthouse that is pillaged and mended is handed out anew: it paid on 59 of 59 readings
after that. 65 of the 87 readings under Auckland did have 1 Production. All are of
`civvis-t7-20261128T035625Z` and from turn 173 on, when the city finished a Shipyard and
its ordinary Coast went from 2 to 3: the Shipyard is the newer one, and pays.

The same modifier carries the Seaport's Gold, the Shipyard's Production, the Stave
Church's and the Aquarium's yields from sea resources, the Mausoleum's yields and
St. Basil's tundra, so CIVVIS treats them alike. Each city keeps a list of the land it
lost, what that was and what is older (`LostLand::tiles`). A building, a Wonder or a
Suzerainty that stops working comes off the list, and the tile does when it changes hands.

**Nan Madol (2026-12-27).** Its Suzerain's districts on or beside the coast have 2
Culture each, the City Center and Wonders included. Whether a district is by the sea is
asked once too: when it is finished, or when the Suzerainty begins if that is later.
Counted in 1,320 logged games, on districts whose only Coast is sunk land:

| District | Readings | Districts | With the 2 Culture |
|---|---:|---:|---|
| finished before the flood, under a Suzerainty older than the flood | 760 | 45 | none |
| finished after it, or the Suzerainty began after it | 397 | 44 | all |
| beside Coast that was always there | 43,811 | 951 | all |
| no Coast beside it | 64,168 | 1,315 | none |

**A Wonder's plot has them from the day the Wonder is begun (2026-12-27).** Menelik's
Gondar read "+2 from Wonder" from the turn it began the Venetian Arsenal, 16 turns before
that stood. In 2,310 logged games, 1,478 readings of cities with an unfinished Wonder by
the sea: 1,393 show 2 Culture for each Wonder there, finished or not, 85 show more, and
none less. Of 14,099 readings of other districts still being built, 14,059 show nothing.
CIVVIS paid finished Wonders alone. A Theater Square still gets its adjacency from a
finished Wonder only: of 28 begun beside one, none raised its Culture, and finishing did.
🟡 A live board does not mark the ground of a Wonder begun, so there it is paid late.

Placed before the flood and finished after it counts as after. Theodora's Holy Sites are
left out, because their own Culture reads the same. CIVVIS asked every turn. A city now
remembers which of its districts were there first (`LostLand::inland`), until the
district falls, the Suzerainty ends or the city changes hands. Gitarja's Entertainment
Complexes hang on the same question and are treated alike. Of 5 in her 100 logged games
(2026-12-27), the 4 finished before the sea came gained nothing by it, one of them pillaged
and repaired since; the one finished after it had her extra Amenity.

🟡 Some tiles with an older Lighthouse do pay 2 Food. Those of the first sample had extra
soil or had changed hands; those of the second were not looked at one by one. The other bonuses named here are in no logged game with a
sunk tile. Whether loading a saved game asks again is not known. A live board does not
know what came first; there the host's own yields correct the sum.

### Sunk land is still walked (2026-12-25)

A submerged tile is coast in everything but this: land units go on walking it,
without embarking, until it changes hands. From then on it is sea to them. Ships may
enter at once. A unit standing there when it sinks is neither hurt nor embarked: of
143 in the logs, 142 were alive a turn later, 139 of them with the hit points they
had. CIVVIS drowned every one.

The game keeps for every tile which kinds of unit may enter it, and works it out
again when the tile changes owner. It does so for a sinking tile too, but before it
turns the terrain to Coast, so the answer is still the one for land. This was read
in the installed library and then looked for in 330 logged games:

| One step of a land unit onto sunk land | walked | embarked |
|---|---:|---:|
| the tile has the owner it sank with, or still none | 1,464 | 2 |
| it has another owner, or was claimed since | 0 | 111 |

Ships took 431 steps onto tiles of the first kind. CIVVIS embarked every land unit
there, which cost it more of its move, and turned away those that could not embark.
The code is `Tile::still_walked` and `Tile::change_hands`.

🟡 On a live board every sunk tile is taken for one that has not changed hands,
because the host does not say.

### What it costs to step between sunk land and open coast (2027-01-01)

The host charged one Movement on all 132 observed steps where a unit
embarked or disembarked between two Coast tiles. The walked tile was
submerged. The other was ordinary Coast. CIVVIS priced the same steps
on the boards rebuilt from the frames just before each move.

| Direction | Steps | Host charged 1 | Direct step priced at 1 | Route search priced at 1 |
|---|---:|---:|---:|---:|
| Leaving sunk land | 106 | 106 | 79 | 0 |
| Landing on sunk land | 26 | 26 | 20 | 14 |

The other prices were 3. Both calculations returned 3 on all 32 steps
where neither tile had an owner. For example, on turn 191 of
`civvis-t12-20261214T233129Z`, frames 0 and 1, Musketman 6815767 went
from (67, 17) to (68, 17) with 2 Movement and had 1 left.

The steps came from 44 of 237 sampled games at ledger `cf27fd607a6b`.
Each had one matching `host_move` between consecutive frames of a turn,
visible tiles with unchanged ownership and terrain, no promotion or
delayed departure, unchanged attacks and Movement left after the step.
The two prices at `da4f71ebb0` still differed on 69 of the 108 steps
where the rebuilt starting Movement also matched the host. This leaves
the shore surcharge on these tiles open. Ordinary landings need their
own check.

### A coast that comes late (2026-12-26)

When the sea takes a tile beside a City Center that had no water next to it, the city has
the 3 Housing of a coast instead of 2 from the next turn. What was handed out to it
before the sea came does not follow: the game asks whether a city is on the coast once,
when it gives the bonus. CIVVIS asked every turn.

| Bonus | It was there first | It came after the sea |
|---|---|---|
| Australia, 3 Housing | none in 2 cities: Perth for 43 turns, Goulburn for its last 7 | all 3, in Geelong, Bibrax and Toowoomba |
| A Lighthouse, 2 more Housing than its 1 | none in 3 cities: Pella, Muscat, Nagara Jayasri | 3 in all, in the three cities that built nothing else meanwhile; at least 3 in five more |
| Gitarja, 2 Faith from the City Center | none in 21 cities, 514 readings (2026-12-27); where the sea was always there, paid on all 54,053 | paid in Banjarmasin, founded beside it afterwards |
| Ships from the City Center | none in 5,599 readings of 992 games, 1,233 of them after a thaw; where the water was always open, listed in all 401,460 | listed in all 263 readings of the cities whose only open water was sunk land from the start |

The last row (2026-12-28) counts cities without a finished Harbor, in turns when another
city of ours listed a ship. A thaw is the same: a Center beside nothing but Ice launches
no ship after the Ice is gone. The Harbor opens the city to ships on the turn it is
finished, as in every city. CIVVIS let such a Center train and buy ships at once.

A city that changes hands is asked again, and so is a new Lighthouse. The city keeps the
answers in `CityKeepsakes::sea_came_late`, `water_came_late`, `port_came_late` and
`lighthouse_came_first`.

A captured city is asked again: Kurgus, Bibrax, Rome, St. Louis and Stirling were seen as
cities before the sea came and taken after it, and each listed ships at once. Arpinum and
Alexandretta, taken before it came, never did.

🟡 For the other bonuses that is not in the logs. Nor is a City Park, a Moai
or an Aquatics Center whose coast came late: CIVVIS still asks those every turn. A live
board does not know which came first; there the host's own Housing corrects the sum.

**The Power each city has (2026-12-22).** Per own city, `power = {free,
temporary, required, fully_powered, fully_powered_by_active_project}`. The
engine burns fuel in its own turn (`Game::process_power` fills
`Player::city_power`), and the board is rebuilt at a turn the host has already
processed, so nothing filled it: `Game::city_is_powered` saw renewable Power
alone and every city run on Coal, Oil or Uranium read as dark. Over the newest
long game of 41 leaders the powered half of each Factory (3 Production),
Electronics Factory (4 Production) and Research Lab (5 Science) was missing in
every city the host called `fully_powered`. The host's totals covered it
(`apply_observed_host_metrics` adds the difference), so it was felt where the
model prices a change: what the next Lab or Factory is worth.
`mirror::city_power` writes a supply that gives each city the host's verdict,
before that correction is measured. Summed over those games, the distance
between the model and the host fell from 464 to 307 Science a turn and from 479
to 354 Production.

**The city-state's request and every delegation (item 10).** Per minor,
`quests = [{type, target, name}]` from
`Game.GetQuestsManager():HasActiveQuestFromPlayer(pid, minor, questInfo.Index)`
over `GameInfo.Quests()` with `GetActiveQuestName` and
`GetActiveQuestDescription` (`Base/Assets/UI/PartialScreens/CityStates.lua:257-266`,
both already localized text — the panel prints them as they are). The host
has no target accessor: the target type is the row of the quest's own family
(Units, Districts, Technologies, Civics, GreatPersonClasses) whose localized
name occurs in the description (`LOC_QUEST_TRAIN_UNIT_TYPE_INSTANCE_DESCRIPTION`
is "Train {1_UnitName} military unit"), longest match first so Warrior Monk
beats Warrior. `envoys_by_player = [{player, envoys}]` from
`GetTokensReceived(iInfluencePlayer)` over `PlayerManager.GetAliveMajorIDs()`
(`CityStates.lua:1458`), zeros included so a lapsed delegation clears — a
list, not a map, for the encoder's `[]` reason. Where: `Player::quests[minor]`
on seat 0 via `apply_host_quest` — the kind by name (the eight `QUEST_*`
rows lower-cased ARE the eight `QUEST_KINDS`), the target through the same
translators every host name goes through (`resolved_civvis_unit_name`,
`civvis_node_name` for districts → family, techs, civics, the
`GREAT_PERSON_CLASS_` stem), an untranslatable one filed under `unmapped` as
`quest_target:<kind>:<name>` and kept verbatim so the kind still reads;
`Some([])` clears the pair, `None` (an older export) leaves the board's own
roll. Rival delegations via `apply_host_rival_envoys`, beside the seat-0 seed
line (`set_mirrored_envoys(players[0], …, minor.envoys)`), which is #2591's
to change and is not touched here; `seed_mirrored_suzerainty` keeps the
listed counts instead of clearing them and seeds the host's no-Suzerain
verdict as a tie on the rival it counts highest rather than on the first
alive major. Who reads it: `Game::city_state_quest` →
`quest_trade_route_premium` (the trader destination), `quest_boost_premium`
(production and Builder items), every `quest-*` gene in
`advanced/city_state_quests.rs`; `Game::envoys_at` / `suzerain_of` → the
envoy chooser's `need` (one short of a suzerainty is now one, not "three"),
`envoy_type_yields_for_count`, the city-state border gate, the levy gate.
`levy_cost` / `can_levy` were left out then and are exported since 2026-12-22:
the mod's levy actuator asks `CanLevyMilitary` / `GetLevyMilitaryCost` too late
for the plan, which had already set the Gold aside (52 refused levies beside 63
bought in 72 games) and priced only the units in sight (4 of the 63 cost 82% to
100% of the treasury, against a planned share of at most 80%). The engine now
also keeps the host's rule: one levy of a city-state's army at a time, for its
full term, even when the hired units have died (`Player::levy_contract`).

**Plot appeal, National Parks and sight (item 10).** Per plot, after `cl`:
`ap = plot:GetAppeal()` (`Base/Assets/UI/ToolTips/PlotToolTip.lua:641`),
`np = plot:IsNationalPark()` (:743), `vis = PlayersVisibility[pid]:IsVisible(x, y)`
(`Base/Assets/UI/Civ6Common.lua:115`). `ap` and `vis` join the tile delta's
signature, so a plot is re-sent between sweeps when its appeal or its sight
changes — appeal moves when a NEIGHBOUR changes, sight every turn. Where:
`Game::observed_appeal`, rebuilt from the plots in `apply_landmass` and read
FIRST by `Game::tile_appeal` (its memo lives only inside a
`query_memo` scope, and the mirror writes outside one, so there is no stale
cache to invalidate); `np` becomes `tile.improvement = national_park`, which
is what this board calls a park (`established_national_parks` reads the
improvement); `vis` joins `Game::host_observed`, which the mirrored seat's
vision frame already unioned in for the tiles of exported foreign units and
now holds every plot the host shows, empty ground included — `player_can_see`,
`sees`, the battlefront frame behind the `Engage` posture and
`blind_ranged_tiles` all read that frame. Who reads appeal: Neighborhood
housing, Seaside and Ski Resort and National Park siting, the settle scorer's
appeal term.

**Trade-route options (item 10).** Top-level `route_options = [{origin,
origin_x, origin_y, dest, dest_player, dest_x, dest_y, yields}]` from
`Game.GetTradeManager():CanStartRoute(pid, originId, destOwner, destId)`
(`Base/Assets/UI/Choosers/TradeRouteChooser.lua:227`) and
`CalculateOriginYieldsFromPotentialRoute` + `…FromPath` + `…FromModifiers`
under the international multiplier — the sum the active-route export already
uses, the chooser's per-yield `CalculateOriginYieldFromPotentialRoute` (:864)
summed — over every city of every player from each of our cities, only while
`GetOutgoingRouteCapacity()` exceeds the active count (the gate under which a
Trader can start one at all), the 12 richest per origin. `turns` is not
exported: no shipped screen reads a route's duration from an accessor
(`TradeSupport.lua` derives it client-side from the path length). Where:
`Game::observed_route_options[(origin, destination)]`, endpoints by
coordinates because Firaxis city ids are per player, cleared on every apply
since the list is sent only while a slot is open. Read by
`AdvancedAi::trade_route_destination_value_from`, which
`best_trade_route_destination` — the chooser behind `best_trade_route_origin`
AND the live seat's `start_zero_movement_trader_route` — now calls with the
origin, so a pair the host priced is valued from its projection and every
other from `trade_route_yields`; the premiums on top (quest, alliance,
tourism) stay the board's. `observed_route_yields` (ACTIVE routes, inside
`city_yields`) is untouched.

**District adjacency previews** are not exported, deliberately: the board
computes adjacency natively from the tiles it holds (`src/game/adjacency.rs`),
and a plot's district, its completion bit and its wonder already cross
(`d`, `dc`, `wo`), so a candidate plot's preview differs from the host's only
where a neighbour is in fog — and `ap` above is the reading that closes the
same fog for appeal.

**Verified against the recording.** `civvis-20260826T184456Z` predates the
mod change, so every new key is absent and the mirror takes the fallback path
on each: `civvis_orders --explain` built from the merge base (`b60814571`)
and from this change give byte-identical stdout and stderr at t33 (10 orders,
12 `[why]` lines, 1,551 bytes) and at t100 (11 orders, 18 `[why]` lines,
2,122 bytes); `--dump-mirror --turn 100` reads the new fields back as
`climate_phase 0`, `climate null`, no quests, no route options, 0 appeal
readings and `host_observed` 19 — the foreign-unit tiles it held before. The
presence path is pinned by seven tests:
`the_hosts_climate_level_is_the_boards_phase_and_floods_the_bands_it_names`,
`a_host_quest_seats_the_city_states_request_on_the_pair`,
`rival_envoy_counts_cross_and_a_missing_list_keeps_the_minimum_winning_seed`,
`a_plots_host_appeal_and_national_park_stand_on_the_board`,
`a_plot_the_host_shows_is_in_the_mirrored_seats_sight`,
`a_route_options_host_yields_reach_the_board_keyed_by_the_pair_and_lapse_with_the_slot`
(all `src/mirror.rs`) and
`a_host_priced_route_option_is_what_the_trader_chooser_prices`
(`src/ai/advanced/tests.rs`).

### The map, ranked — the queue for the next passes

What the audit found and this change does not touch, most valuable first.
Each line names where to start.

1. **Diplomatic state and grievances, both ways.** SHIPPED (#2590) — see
   "the rival's own diplomacy crosses" above. What it leaves: a `Denounce`
   order on the bridge — no `PlayerOperations` verb denounces; the shipped
   screen does `DiplomacyManager.RequestSession(ms_LocalPlayerID,
   ms_SelectedPlayerID, "DENOUNCE")` (`DiplomacyActionView.lua:469`) — so
   the `can_declare` permission fake can retire, and a casus-belli-typed
   declaration so the host fights the Formal War the board chose instead of
   a Surprise War.
   What #2755 closed on the same seam, from the other side: the mod's own
   strikes (`ATTACK`, `CAPTURE`, `RANGE_ATTACK`, the city and encampment
   strikes) were requested without the `CombatManager.IsAttackChangeWarState`
   question `WorldInput.lua:2067` asks before a human's attack, so a strike on
   a city-state's unit — 21 of the 28 self-inflicted wars in 46 King runs —
   drew its suzerain into a Suzerain War at 150 grievances with no `war`
   order and no journal line. The bridge now asks and refuses
   (`would_declare_war:<players>`, event `war_refused`); the agent's
   `DIPLOMACY_DECLARE_WAR` order stays the only route to a war.
2. ~~**The buildable and purchasable menus with costs.**~~ SHIPPED (#2595) —
   see "the host's production and purchase menus cross" above: `buildable`,
   `purchasable` and the queue tail cross per city, and the production and
   purchase choosers pick only from them when the export carries them.
3. ~~Free Cities units cross with no hp and no strength, and land on the
   barbarian seat.~~ Shipped in #2591 (above).
4. ~~Amani's envoys are counted twice.~~ Shipped in #2591 (above).
5. **Model tile yields on fertilised plots — explained, not a defect.** The
   970 worked-tile disagreements (27 plots, 24 floodplains) are the model's
   *uncorrected* `modeled_tile_yields` against the host; the board the
   planner reads is `workable_tile_yields`, which carries the host's own
   `Plot:GetYield` per plot since #2566 and agrees (mirror_check TILES: 1008
   paired, 0 disagreements). Flood and eruption fertility is state only the
   host rolls, so the residual is the instrument's definition, not a
   decision the seat gets wrong.
6. ~~**City ranged strikes are refused 47 % of the time** (31 of 66 issued).~~
   SHIPPED (#2594) — one cause, measured below: the decider re-issued a city's
   strike on every replan frame of a turn it had already fired in.
   `civvis_orders` now keeps the strikes ordered this turn per host city.
7. **Climate, CO2, sea level and disaster forecasts** — zero `GameClimate`
   calls in the mod; `cl` (coastal lowland) is exported with no phase to read
   it against.
8. ~~**Religious-victory progress per rival**

7. **Climate, CO2, sea level and disaster forecasts.** SHIPPED — see "the
   climate, the city-state's request…" above: the level is the board's phase
   and floods the bands `cl` was exported for. What it leaves: storm
   positions (no accessor), and a site-scorer term that reads
   `coastal_lowland` against the phase — nothing in `src/ai` does.
8. ~~**Religious-victory progress per rival**, rival techs and civics as
   names, rival trade routes, rival religion, tourists we send each rival.~~
   SHIPPED (#2592) — see "what the board knows about each rival" above.
9. **Unit upgrade availability and cost** (`GetUpgradeCost`,
   `CanStartCommand(UPGRADE)`), **per-unit maintenance**, religious strength,
   spy mission state and available missions.
10. **Gold per turn by source** (unit, building, district maintenance;
    `ToolTipHelper_PlayerYields.lua`), trade-route destination options with

   we send each rival.
9. **Unit upgrade availability and cost**, per-unit maintenance, religious
   strength, spy mission state and available missions. SHIPPED (#2598) —
   see "the unit's own affordances cross" above. What it leaves: the
   strategic material an upgrade consumes is still the board's quote, and
   `religious_strength` is carried but not read.
10. **Gold per turn by source** — the unit, building and district maintenance
    totals SHIPPED with #2598; the rest of that breakdown
    (`ToolTipHelper_PlayerYields.lua`) is still open. Everything else on this
    line SHIPPED with item 7 above: trade-route destination options with
    projected yields (`route_options`), city-state quests and every major's
    delegation (`quests`, `envoys_by_player`), plot appeal and sight (`ap`,
    `np`, `vis`); district adjacency previews are computed natively from
    the plots the board holds and are not exported.
11. **Exported and never read**: per-plot `w`, `i`, `fw` (left so on
    purpose — the terrain and feature names carry them); unit `queued_dest`;
    26 city housing/amenity/growth breakdown fields; the emergencies'
    `members`, `goals`, `score_sources`;
    and whole event kinds — `gp`, `unit_lost`, `wc_outcome`, `wc_vote`,
    `envoy`, `deal_response`, `governor_assignment` — that nothing in `src/`
    opens. A field that crosses and is not read is the cheapest kind of gap
    and the easiest to mistake for coverage. (`ri`, `embarked` and
    `hostiles[].player` shipped in #2591.)
12. **The instruments themselves**: `civ6_yield_drift.py` hardcodes
    `--strategy auto`, which the deployed binary now refuses (#2357) — it
    needs the flag dropped; `live_divergence` has never had a binary built on
    this host, so the `tourism`, `combat_damage` and `deal_outcome` rows have
    read "no pairs" on every run while this one carried 184 combats and 4
    closed deals; `civ6_mirror_check.py` labels a wonder in production
    `('building', …)` because `production_item_name` maps every `BUILDING_`
    prefix the same way, a vocabulary mismatch and not a board error.
    **Repaired 2026-08-26 (PR #2593)**: the flag is gone and the docstring
    names the published decider the tool falls back to; a wonder in
    production maps to `('wonder', …)`; `live_divergence.py` finds its binary
    through `--bin`, `$CIVVIS_LIVE_DIVERGENCE_BIN`, the cargo dirs and the
    published runtimes, and the binary was built and run on this game (the
    row below, 302 frames, 148 comparable turns, no threshold breached).
    What the run did NOT give: `combat_damage` still has no pairs, and the
    reason is not an export field. `combat_pairs` looks BOTH sides of a
    `combat` event up in `mirror.uid_of`, and `rebuild_from_state` keys that
    map from `state.units` only — the seat's own units — so the foreign side
    of every fight (110 of the 184 combats were unit-vs-unit with ids and
    `damage_to_defender`; 73 had both units in the turn's last frame) never
    resolves. Recording the Civ VI ids of `hostiles[]` and `rivals[].units[]`
    when the mirror plants them is the missing link, in `src/mirror.rs`.
    `tourism` is missing an export field: the state carries the seat's
    cumulative `domestic_tourists`/`foreign_tourists` and each rival's
    `tourism` (`other:GetStats():GetTourism()`, the mod at line 6633) but
    never the seat's own per-turn figure. `deal_outcome` is neither: the four
    `deal_closed` events carry `gave`, `gold`, `gold_per_turn`, `worth` and
    `floor`; the bin counts them and does not price them.

### Measured: the host refuses a city's second strike, and the board asks for one every replan frame (2026-08-26)

`orders.sqlite` (`kind='city_strike'`, 66 rows) joined with the `orders`
event of the same `(turn, frame)` attributes every refusal exactly — no frame
mixed applied and refused strikes — and the `state` record of that frame
gives the city and the target. Range is Civ VI's 2; the target is looked up
at the order's plot in `hostiles[]`, `rivals[].units[]` and `minors[].units[]`.

| cause | refused (31) | applied (35) |
|---|---:|---:|
| issued on a replan frame (frame ≥ 1) | 31 | 1 |
| the same city was already ordered to strike on an earlier frame of the turn | **31** | 0 |
| … and that earlier (frame-0) strike was applied and hit (target HP fell) | **31** | 0 |
| city has no walls (`BUILDING_WALLS`/`CASTLE`/`STAR_FORT`/`TSIKHE`) | 0 | 0 |
| `wall_damage` ≥ 50 % (`COMBAT_CITY_RANGED_DAMAGE_THRESHOLD` = 50) | 21 | 21 |
| walls at 0 HP | 0 | 0 |
| target farther than 2 tiles | 0 | 0 |
| target absent from the export (not visible) | 0 | 0 |
| target a civilian, or its owner not at war | 0 | 0 |

One cause, and it is the board's. `Game::city_can_strike` is `wall_hp > 0 &&
!struck`, and `struck` is set only when a strike is APPLIED on the board; the
decider plans each frame on a throwaway clone, so the authoritative mirror's
city has `struck = false` on every replan frame of the turn and the AI issues
the strike again. The host's answer is
`CityManager.CanStartCommand(city, CityCommandTypes.RANGE_ATTACK)`
(`Base/Assets/UI/WorldView/CityBannerManager.lua:1555`, `CanRangeAttack`;
`WorldInput.lua:2545` asks it before `RequestCommand`, and so does the mod at
`city_strike`), which refuses the second strike of the turn; the export has
no per-city "attacks remaining" (a unit's `attacks_remaining` crosses, a
city's does not). The 26 `order_failed target_unharmed` verdicts on
`city_strike` are the same re-issues, judged honestly. Two readings the table
also settles: `COMBAT_CITY_RANGED_DAMAGE_THRESHOLD` is not a strike gate —
Arpinum fired at 87, 92 and 97 % wall damage and the target's HP fell each
time — and no frame-0 strike was refused. Over the last five control runs the
refusal is 75 of 161 (`docs/fidelity/QUEUE.md`). The fix is PR #2594:
`civvis_orders` keeps the strikes it ordered this turn per host city, like the
repair cooldown, and spends them on every board built for the turn.

### The map after the passes (2026-08-27)

Nine pull requests closed the ranked queue in one evening: #2582 (borders,
the human seat, the delta key), #2590 (diplomacy), #2591 (Free Cities,
Amani, `ri`/`embarked`), #2593 (the instruments), #2594 (city strikes),
#2595 (the production and purchase menus), #2598 (unit affordances), #2597
(climate, quests and envoys, appeal and sight, route options) and #2592
(rival intelligence). Every one exports state the host alone held, writes it
onto the board on both import paths, names the decision that reads it, and
pins the rule with tests; each was replayed against the recording to show the
absent-key path unchanged. The first live game whose mod carries all of it,
`civvis-20260827T012035Z` (launched 01:20Z on `3cc94330`), answered the
presence-path question at t30: `climate`, `route_options`, every city's
`buildable`/`purchasable`, rival `tech_names`, city-state `quests` all in
the export, the decider's `unmapped` list EMPTY — no `schema:` gap, no
`quest_target:` miss — and its economy line `science 4.9/4.8 −0% culture
7.5/7.5 +0% production 17.0/17.2 +1%` against the `+8% +8% +27%` the same
line read the day before.

The residuals that remained after those nine closed in a tenth (#2613):
the `Denounce` action now translates to a `denounce` order the mod opens as
the shipped view does (`DiplomacyManager.RequestSession(…, "DENOUNCE")`,
DiplomacyActionView.lua:469) and the verdict reads the host's own
`GetDenounceTurn` on the next frame; the mirror remembers the host id of
every FOREIGN unit it plants (`LiveMirror::foreign_uid_of`, both paths) so
`live_divergence::combat_pairs` resolves both sides of a `combat` event and
the `combat_damage` row finally has pairs — 58 on `civvis-20260826T184456Z`
(30 % of turns, MAE 11.8 hp, median 5.6), the first the scoreboard has held; the seat's own tourism per turn
crosses (`tourism_per_turn`, the same `GetStats():GetTourism()` each rival's
figure uses), `Game::tourism_per_turn` prefers it and the `tourism` row
scores the model (`tourism_per_turn_model`) against it; and the host's
`Plot:IsFreshWater()` (`fw`, exported since the tiles export began and read
by nothing) sets a city centre's fresh-water housing floor through
`Game::city_water`. `w` and `i` stay unread on purpose — the terrain name
carries both.

What is still open: storm positions and route `turns` have no host accessor;
the event kinds nothing in `src/` opens (`gp`, `unit_lost`, `wc_*`, `envoy`,
`deal_response`) still carry facts the board could use — Great Person city
effects first; and a settle-site's fresh water is still derived from the
board (the host's `fw` is consulted for founded cities only).

### The remaining Gathering Storm belief rows are now live (2026-08-29)

The installed Gathering Storm XML was re-audited after the religious pass.
`civ6_fidelity.py --table Beliefs` now reports **0 only-in-Civ-VI rows**:
`holy_waters`, `monastic_isolation`, `papal_primacy`, `stewardship` and
`warrior_monks` all have model data and runtime consumers. The inert-effect
check likewise reports no unconsumed belief effect keys. The older Round 11
and 2026-08-18 tables above remain historical snapshots of the queue before
this follow-up; they are not the current coverage count.

### The rules-data re-pin follows the installed manifests (2026-09-01)

The XML audit now follows each expansion and content pack's `.modinfo` order,
including the priority of `RemoveData` files and the order of expansion
overlays. That fixes the nine false divergences introduced when the old loader
applied those files lexically or deferred the cross-expansion overlay: Pike and
Shot upkeep 4; Tagma cost 220, upkeep 4 and Cuirassier upgrade; Prasat Faith 6
with one Relic slot; Sukiennice Gold 2; Tlachtli Culture 2; and
Eyjafjallajökull adjacent Food 1. The complete installed Gathering Storm audit
and the compatible cache audit both report **0 divergent fields across 29
tables**. The many rows in the audit's “only in Civ VI” columns remain
intentionally outside the model when they are unique Great People, policies, or
other systems CivVis does not yet simulate; they are not field divergences in
rows the model claims to ship.

### Shipped: an enemy's attacks left, formation tier and embarked flag cross (2026-09-01, PR #3014)

`hostiles[]`, `rivals[].units[]` and `minors[].units[]` carried hp, moves,
xp, promotions, charges, the static `combat`/`ranged` figures and
fortification — and none of the three per-unit facts the seat's OWN units
have exported since 2026-08: `attacks_remaining`
(`Unit:GetAttacksRemaining()`, `SelectedUnit.lua:62`), `formation`
(`Unit:GetMilitaryFormation()` through `CivvisMilitaryFormation`,
`UnitPanel.lua:2259`) and `embarked` (`Unit:IsEmbarked()`,
`UnitFlagManager.lua:603`). So every enemy Corps or Army was priced on the
board as a plain unit — 10 or 17 CS short of the figure its flag shows — an
enemy that had already struck this turn read as one that could still strike,
and an enemy's embarkation was derived from its tile alone. The mod now
exports all three for every visible foreign unit, wrapped exactly as the
neighbouring fields are (`try(…, nil)`; the tier's `-1` stays "could not
read"). On the board, `formation` and `embarked` reach a planted foreign unit
through the same `apply_unit_observation` the seat's own units use
(`Unit::formation` → `Game::unit_formation_bonus`, `Unit::host_embarked` →
`Game::is_embarked`); `attacks_remaining` now sets `Unit::attacks_left` on
every foreign planting site (`apply_foreign_unit_strikes`: hostiles, rivals
and city-states, both import paths). An export without the keys — every
recording before this — reads exactly as before: tier 0, the fresh-turn
allowance, the tile's word on embarkation. Two tests pin it: a hostile
exported at tier 2 is priced 17 CS above the same hostile at tier 0 by
`Game::unit_strength` (a Corps +10, `None` and `-1` unchanged), and
`attacks_remaining: 0` reaches the planted hostile and rival unit on both
paths.

### Shipped: the combat row is the engine's own pair, and the pair is public (2026-09-01, PR #3017)

`Game::melee_exchange_strengths` and `Game::ranged_strike_strengths`
(`src/game/actions.rs`) are the two halves `do_attack` and `do_ranged`
resolve a fight with — matchup, flanking, adjacent support, the tile's
defence, the river and amphibious penalties, the ranged-versus-unit malus,
each already through `effective_strength` for the wounded penalty. They were
`pub(crate)`, so the one instrument outside the engine that prices a fight,
`live_divergence::combat_pairs`, priced it as
`expected_damage(unit_strength(att, false), unit_strength(def, true))` — two
bare strengths, none of those terms — and a `combat_damage` row could blame
the model for a bonus the engine itself would have paid. Both functions are
now `pub`, documented as the engine's own arithmetic exposed for planners,
and `combat_pairs` routes every fight through the exact pair: melee via
`melee_exchange_strengths(uid, did)`, a shot via
`ranged_strike_strengths(uid, did, defender.pos)`. A fight is a shot when the
mod's `strike` event for that attacker on that turn carried the verb
`RANGE_ATTACK` (joined by the reader), or when the attacker has ranged
strength and did not stand adjacent — by the ledger's `attacker`/`defender`
positions when the combat opened, by the board's when the ledger has none.
The bare formula remains only where the exact pair is `None`. Two tests on a
fixture board pin it: a melee row equals `expected_damage` of the exact
exchange and differs from the bare formula by the hill under the defender;
a shot routes through the ranged pair by distance, by ledger positions and by
verb. The `combat_damage` scoreboard row will move on the next
`tools/live_divergence.py` run — the historical figure (MAE 11.8 hp on
`civvis-20260826T184456Z`) was measured against the bare formula.

Corrected 2026-12-23: a ranged unit beside its target with no verb joined was
priced as a melee blow, which it does not have, and two religious units as two
equal strengths of 0. The first is a shot now, and the second
`theological_exchange_preview`, or no row where a faith is not known.

### Shipped: the air verbs cross (2026-09-02)

`Action::AirStrike`, `Action::AirRebase` and `Action::AirPatrol` fell through
`translate`'s `_ => None` and were counted `unit_action_untranslated`, so an
aircraft on the live seat could be built and never flown. They now cross as
unit verbs `AIR_ATTACK` (`pos` = target plot), `REBASE` (`pos` = base plot)
and `PATROL` (`pos` = patrol plot). Read off the installed game: the three
shipped operations are `UNITOPERATION_AIR_ATTACK`, `UNITOPERATION_REBASE` and
`UNITOPERATION_DEPLOY` (`Base/Assets/Gameplay/Data/UnitOperations.xml:66`,
`:93`, `:72`); there is **no `AIR_PATROL` row** — a fighter's patrol is the
shipped "Deploy", flying to a plot within range and intercepting from there —
so `PATROL` resolves to DEPLOY. Each is requested as the shipped
`WorldInput.lua:2077-2078` / `:2418-2419` / `:2486-2487` requests it, with
the plot as `PARAM_X`/`PARAM_Y` after the four-argument
`CanStartOperation(unit, OP, nil, tParameters)`; a decline is
`cannot_air_attack` / `cannot_rebase` / `cannot_patrol`. `AIR_ATTACK` goes
through `refuseWarStarter` (the shipped `WorldInput.lua:2067` asks
`IsAttackChangeWarState` before the same request) and `CivvisLedger.strike`,
so the host's preview and the combat frame follow it; the preview passes a
nil combat type, as `UnitPanel.lua:3905-3916` does outside RANGE_ATTACK
mode. Verdicts: `AIR_ATTACK` as `RANGE_ATTACK`; `REBASE` = the aircraft on
the base plot next frame, else `not_rebased`; `PATROL` unverifiable (no
patrol state in the frame). The own-unit export gains `range`
(`Unit:GetRange()`, `Panels/UnitPanel.lua:2250`): an aircraft stands on its
base between sorties, so `x`/`y` already name the base and `range` names its
operational reach. `StateUnit::range` parses it; nothing on the board reads
it yet — the catalogue's range still decides.

### Shipped: the captured city's disposition crosses (2026-09-02)

Two halves were missing, and each hid the other. `Action::KeepCity` /
`RazeCity` / `LiberateCity` fell through `translate`'s `_ => None`, so even a
decided disposition never reached the host; and the mirror never set
`City::captured_from`, so no capture was ever pending on the live board and
the decision was never made at all. What decided every capture was the host's
own default: the mod lists `ENDTURN_BLOCKING_CONSIDER_RAZE_CITY`
(`ActionPanel.lua:106`) as a soft blocker and ends the turn over it, which
keeps the city.

**The export** names the one city the host is waiting on the way the shipped
popup finds it — `player:GetCities():GetNextCapturedCity()`
(`Base/Assets/UI/Popups/RazeCity.lua:71`) — and that city's record carries
`captured_from = GetJustConqueredFrom()` (`:86`, the loser's Firaxis player
id); every own city carries `original_owner = GetOriginalOwner()` (`:85`, the
founder). **The mirror** (`StateCity::captured_from` / `::original_owner`,
`apply_city_capture` beside `apply_city_religion` on both import paths) maps
both onto seats by the rule the war bond and `apply_territory` use, assigns
`captured_from` from every export so a taken directive clears it, and sets it
only when the loser has a seat (the engine pays capture rewards to
`players[defeated]`). With it set, `legal_city_disposition_actions` offers
what the popup offers — Keep always, Raze where `CanRaze` allows it ("What can be
razed"), Liberate when the founder is neither us nor the loser.

**The order** is kind `city`, verb `KEEP` / `RAZE` / `LIBERATE`, subject =
the host city id, `pos` = the city plot. Civilization VI has one command for
all three, `CityCommandTypes.DESTROY`, told apart by a `CityDestroyDirectives`
value in `UnitOperationTypes.PARAM_FLAGS` — `RazeCity.lua:39` (`KEEP`), `:48`
(`RAZE`), `:17` (`LIBERATE_FOUNDER`), and `:28` (`LIBERATE_PREVIOUS_OWNER`) for
`RESTORE`, and for a `LIBERATE` whose founder also held the city before the
occupation, where the shipped screen shows that button alone — requested after
`CanStartCommand` with the same table (`:18-20`). A directive the host will not
take is the named refusal
`cannot_<verb>`; a `city_disposition` ledger event records each request.
Liberation is reachable from the InGame UI context: `RazeCity.lua` is itself
an InGame popup context using the same `CityManager.RequestCommand`.

**Verdicts** read who holds the city next frame. KEEP: still ours and the
flag clear (`not_kept`, `city_gone`). RAZE: the game burns a razed city down
one citizen a turn and it stays ours while it burns, so the next turn shows
it gone or smaller; on a same-turn replan frame the only trace is the
decision consumed, accepted there and only there (`not_razed`). LIBERATE: not
ours and the founder the decision frame named holds the plot
(`liberated_to_another`, `not_liberated`).

### How to re-measure

The border table is one join: `orders.sqlite` (`kind='unit' and
verb='MOVE_TO'`, keyed by turn, frame, subject) against the `state` record of
the same turn and frame for the unit's position and the first later record
for where it ended, with the target plot's `o` resolved through
`state.rivals[].player` / `state.minors[].player` and the `open_borders`,
`at_war`, `suzerain` flags of that seat. Key the `state` records by
`(turn, frame)` — a replan frame re-exports state mid-turn, and keying by turn
alone reads a frame-0 order against a frame-2 position. The handicap is
`tools/civ6_yield_drift.py` with the ratio, not the difference, read off the
episode table: a constant ratio across cities is a multiplier, and King's is
the only one with production and gold at 1.20 and the rest at 1.08.

## Measured: the live host lets our siege units fire after they move (2026-10-03)

⚠ **No longer true (2026-11-10).** In 33 recent live logs the host refused 75 of
76 siege shots made after a move in the same turn, against 58 of 283 for guns
that had not moved. `Game::siege_may_attack_after_moving` now honours only
Expert Crew (#4959). What follows is the October reading.

Civilization VI's data gives every siege unit (`CLASS_SIEGE_SETUP`: Catapult,
Trebuchet, Bombard, Artillery, Rocket Artillery) `ABILITY_NO_MOVE_AND_SHOOT`,
"Cannot move and attack in the same turn" (`MODIFIER_PLAYER_UNIT_ADJUST_MOVE_AND_ATTACK`
with `CanAttack = false`, lifted by Expert Crew), and a native board keeps that
rule (`do_ranged`: "siege units cannot move and attack in the same turn"). The
live host does not hold our seat to it. Across the 59 control runs of
2026-09-30 to 10-03, 104 Range Attacks were ordered for a siege unit of ours
after a Move To in an earlier frame of the same turn, and 94 of them resolved
as combat, against 470 of 507 for a gun that had not moved: the same nine in
ten. None of those guns had Expert Crew, and the host exports
`attacks_remaining = 1` after the step. Live King civvis-20261003T135713Z,
turn 101: a fresh Trebuchet stepped from (16,16) to (15,15) in frame 0, fired
in frame 1, and took 23 off Kwadukuza's walls.

The mirror clears `moved` at every frame, so the seat fired after a step only
when a re-plan frame happened to follow it, and the planned turn left a gun at
its new post unfired for the city's reply. `Game::siege_may_attack_after_moving`
now answers yes for a siege unit of `MIRRORED_SEAT` on a host-observed board
and no for a hostile one and on every native board, so no simulated, screened
or arena game changes. To re-measure: join `orders.sqlite` (`turn`, `frame`,
`subject`, `verb` of MOVE_TO and RANGE_ATTACK) to the run's `events.jsonl`
`host_move` and `combat` rows by turn and unit.

## The simulated seat's policy cards change only in the host's window (2026-12-22)

Civilization VI opens the policy deck when a civic was completed this turn or
a slot stands empty, and closes it once a change is confirmed
(`GovernmentScreen.lua:842-852`, `IsAbleToChangePolicies`). The bridge has
exported that window since 2026-11-04 (`Game::host_policy_windows`), and every
pass that writes a card reads it, but only on a mirrored board: a native board
named no window, so a simulated seat swapped any card on any turn, free.

It used that on most turns. The base deck seats the cards the city yields
price highest, the strategic pass puts its own back, and neither pass keeps
the other's answer, so an open deck was dealt twice a frame and again on every
replan. One standard game (seed 20261133000000) carried 3,566 card orders to
the board for a net change of 826; 77% undid one another.

`ai::player::policy_window` now names the window on the board a production
player plans from, by the host's rule, and drops it when the turn ends. The
passes that wait for a confirmed free window (`builder_policy`,
`campus_policy`, `route_policy`) therefore also run in the simulator for the
first time. Only `ai::player::take_turn` does this, which is every
`AdvancedAi` seat that plans through fog: the gene screen's, the rating
tables' and, under Fog-honest AI, civvis.ai's. A person's cards, a scripted
player's and a seat that plans on the whole board are as they were. The paid unlock
(`GetCostToUnlockPolicies`) came two days later, in the section below, and the
host's rule for a change of government two days after that.

Measured on 108 standard games a side, same seeds (20261135000000 on):

| | Before | After | Change |
|---|---:|---:|---:|
| CPU cycles a game (36 paired runs) | | | -5.5% (se 1.4) |
| Turns | 180.1 | 180.7 | +0.3% (z +0.4) |
| Techs at turn 150 | 40.6 | 40.0 | -1.5% (z -4.1) |
| Science a turn at the end | 216 | 206 | -4.9% (z -2.2) |
| Wonders | 5.50 | 5.12 | -7.0% (z -3.3) |

The slower economy is the size of what the free swaps were worth, in every
seat alike. The live seat never had it, and a gene that needed it was
measured on a rule it would not meet.

<!-- live-divergence:begin -->
## Changing policy cards between civics costs Gold (2026-12-24)

A person's seat and a scripted one could still swap any card on any turn for
nothing. The game opens the deck free on the turn a civic is completed and while a
slot stands empty. At any other time it sells the change
(`GetCostToUnlockPolicies`), at a price `GameSpeeds` gives in three columns:

| Speed | `CivicUnlockMaxCost` | `CivicUnlockPerTurnDrop` | `CivicUnlockMinCost` |
|---|---:|---:|---:|
| Online | 50 | 5 | 10 |
| Quick | 75 | 10 | 15 |
| Standard | 100 | 10 | 20 |
| Epic | 150 | 15 | 30 |
| Marathon | 300 | 30 | 60 |

Each amount grows with the game's progress to ten times itself, in whole percent
of the farther-advanced tree. The turn after a change costs the most, every turn
after that costs one drop less, and the result is rounded down to 5 Gold. The
function is compiled, so its shape comes from the live bridge, which exports the
price each turn: 5,790 of 5,793 priced turns in 60 games fit. The clock starts
again when cards change and not on a free turn that passes unused.
`civvis-20261223T084202Z` read 50, 45, 40, 35 and 30 on turns 10 to 14, and after
an unused free turn 29 went on falling, 45, 35, 25, 15.

`Game::policy_change_cost` is that price. One payment opens the deck for the rest
of the turn. No controller buys it: to them a priced deck is closed, which is what
the seats that plan through fog did already. A mirrored live board leaves the price
to the host.

## A government changes on a civic's turn (2026-12-26)

CIVVIS let a civilization change its government on any turn. The game asks more of it
than of a card (`GovernmentScreen.lua:859`, `IsAbleToChangeGovernment`): one change a
turn, and only without a government or on a turn that counts as a civic's
(`CivicCompletedThisTurn`). An empty policy slot opens the deck and not the
government.

The library sets that mark in several places, and `PolicyClock::civic` follows those
a tournament game meets:

| What sets it | Where |
|---|---|
| A civic is completed | the Culture turn |
| The deck is paid for (`UNLOCK_POLICIES`) | one price opens cards and government |
| A Wonder brings a policy slot: the Alhambra, the Big Ben, the Forbidden City, the Potala Palace | when it is finished, or its city changes hands |
| World Ideology gives or takes a Wildcard slot | when it passes and when it ends |

In 60 logged games our seat changed its government 147 times, each on a turn a civic
was completed. `Game::government_change_cost` is the rule: nothing, a price in Gold,
or no change. The controllers wait for a turn on which it is free. A mirrored live
board leaves it to the host. 🟡 The Wonder, the resolution and the paid change are read
in the library alone, and one more place that sets the mark (`0x8e92ec`) is not
identified.

🟡 After the change the game puts the old cards back by itself, each into a slot of its
own type, and stops when one finds none (`8e0be4`, `8dfcf8`). Changing them is free
that turn, so a player ends with the cards they choose, as here.

**A card put back that way does nothing** (2026-12-27). In 900 logged games our seat changed
its government 629 times with Conscription or Levée en Masse in a slot. In the next reading
of the same turn the card was still there, and in 624 of the 629 it saved no upkeep. It
works again once it is slotted again. The game's own screen clears and fills every slot when
the deck is confirmed (`GovernmentScreen.lua:1559`), so a player who confirms never sees this,
and here the cards work at once. The control mod could: it left a deck alone that was already
right, or placed the one missing card. All 11 times it did the second with one of these two
cards kept, the card stayed idle. After a change of government it now sends the whole deck.

## Measured divergence: the engine's next turn against the game's

Generated by `tools/live_divergence.py`; do not edit by hand. For every turn `t` of a recorded live seat with a frame at `t` and `t+1`, the engine mirrors the frame at `t`, plays one passive turn and is scored against the export at `t+1`. Projection-only: the live record carries order counts, not orders with targets, so nothing is replayed. Full table, every run: [docs/fidelity/SCOREBOARD.md](fidelity/SCOREBOARD.md); thresholds: [docs/fidelity/waivers.json](fidelity/waivers.json); runs measured: 7.

| Subsystem | Newest run | Pairs | Coverage | MAE | Median | Threshold |
|---|---|---:|---:|---:|---:|---:|
| city_science | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.199 | 0.000 | 0.995 |
| city_culture | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.207 | 0.002 | 0.974 |
| city_gold | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.917 | 0.000 | 1.139 |
| city_faith | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.233 | 0.000 | 0.117 |
| city_food | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.281 | 0.000 | 0.379 |
| city_production | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.550 | 0.000 | 1.495 |
| empire_gold_delta | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 132 | 100% | 32.150 | 12.069 | 133.990 |
| empire_faith_delta | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 132 | 100% | 0.246 | 0.000 | 43.135 |
| empire_favor_delta | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 132 | 100% | 5.924 | 0.000 | 2.357 |
| city_loyalty | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 572 | 100% | 0.070 | 0.000 | 1.345 |
| city_religion | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 392 | 61% | 0.097 | 0.000 | 0.034 |
| tourism | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 132 | 100% | 0.000 | 0.000 | 0.487 |
| combat_damage | [civvis-t11-20261222T211604Z](fidelity/civvis-t11-20261222T211604Z.md) | 37 | 21% | 3.466 | 1.701 | 4.245 |

No pair could be formed on any run for: `deal_outcome` — the export or the ledger does not carry them yet.
<!-- live-divergence:end -->

## The turn an era began (2026-12-23)

The host exports the world era, and how many turns are left only in its last
ten. It never says when the era began, so `Game::world_era_since` stayed 0 on
every live board. From about turn 30 on, a board without a running countdown
took its era for overdue, and its next turn opened the next one: a Golden Age
ended, the Dedications went and the Era Score was wiped. That was 3,385 of 7,636
logged boards, in 55 of 60 games.

`mirror/era_history.rs` reads the turn off the event log, as the first board of
the era. With no log to read, a countdown that has not started is at least ten
turns from its end.

The live decider never plays a turn ahead, so its orders are the same: none
changed on 60 logged boards replayed both ways. What was wrong is the forecast
that the engine is checked by, over 60 games:

| | Mean miss before | After | Exact before | After |
|---|---|---|---|---|
| Loyalty | 0.210 | 0.132 | 95.5% | 97.1% |
| Culture | 0.389 | 0.367 | 79.3% | 81.1% |
| Production | 0.730 | 0.682 | 71.3% | 72.6% |
| Science | 0.362 | 0.354 | 81.5% | 82.0% |

Faith, Food, Gold and Tourism move by less, and none gets worse. The age closers
that ask for an era's end before its countdown (`unique_unit_era_end`) now get
one too. In the replay that changed nothing.

## Measured: what an Art Museum pays (2026-12-23)

An Art Museum pays by artist. `Building_GreatWorks` gives it
`NonUniquePersonYield` 1 and `NonUniquePersonTourism` 1: the first work by each
artist pays its own 3 Culture and 2 Tourism, and every further work by the same
artist pays 1 of each. It is themed by three works of one type
(`ThemingSameObjectType`: sculpture, portrait, landscape or religious) by three
artists, and then pays double. CIVVIS paid every work in full and themed on
three works of one *era*, which is the Archaeological Museum's rule.

The host's own "from GreatWorks" line, over 60 live games of 2026-12-22, for
museums whose works had not changed that turn:

| Museum | Readings | Host pays | CIVVIS paid |
|---|---|---|---|
| Three works, one artist | 610 | 5 | 9 |
| Three works, two artists | 217 | 7 | 9 |
| Three works, three artists, mixed types | 220 | 9 | 18 |
| Three works, three artists, one type | 11 | 18 | 18 |
| Two works, one artist | 25 | 4 | 6 |
| Two works, two artists | 4 | 6 | 6 |
| Three artifacts, not themed | 223 | 9 | 9 |

With the rule and the works' own yields, 3,423 of 3,456 such readings of every
city holding a work are exact, where 2,351 were. Culture misses over 37 leaders'
games fell with it: Simon Bolivar's from 77 to 2, Laurier's from 112 to 9.

- Seven people's works carry 4 Tourism where their kind has 2: Behzad, Tohaku
  and Kandinsky, and the writers Valmiki (the host's `VALMIKIY`), Rumi, Potter and
  Mistral, whose works also pay 4 Culture. The Tourism side is read from `GreatWorks`; the logs carry
  only a national Tourism total, so it has not been measured against the host.
- On the live board the host says which building holds each work. In a simulated
  game works move freely inside a city, so its museum takes the best three: a
  themed trio, else one work by each artist, with repeats in the city's other
  slots for art while there are any.
- **Works move between cities too (2026-12-25).** A simulated game handed them to
  its cities in the order they were made, so an artist's three works shared one
  museum, paid 5 where three artists pay 9, and a theme came about by chance. A
  player moves them on the Great Works screen. No order for that exists here, so
  they hang as a player would want them: themes in as many museums as can be,
  then three artists in each of the other Art Museums. Both limits of that
  screen's `CanMoveWorkAtAll` hold:
  - a work of art stays put for the 10 turns after it is made
    (`GREATWORK_ART_LOCK_TIME`; the screen adds it to the turn as it is, so it is
    10 at every speed; the host refused 69 swaps of ours for it in one live game);
  - artifacts are only swapped between Archaeological Museums that are full.
  🟡 A new work hangs in the last open slot, where a player picks the museum in
  which the artist makes it. The live board keeps the host's own housing.
- **A repeated artist pays less in other halls too (2026-12-25).** We cut the
  repeat in the Art Museum alone. Over 330 logged games, what one more work added
  to its city's "from GreatWorks" line, for a second work by the same person in
  the same hall:

  | Hall (its `NonUniquePersonYield`) | Art | Writing, music |
  |---|---|---|
  | Art Museum (1) | 1 in 288 of 290 (the other two themed a whole museum) | |
  | Palace (1) | 1 in 4 of 4 | 4 in 1 of 1 |
  | Bank with a gift of slots (no row) | 0 in 14 of 14 | in full, 6 of 6 |
  | National History Museum (0) | | in full, 1 of 1 |
  | Apadana (1) | | 2 in 1 of 1 |
  | Amphitheater, Market (0) | | in full, 190 of 190 |

  So the row counts for art alone, and where it names no amount a repeat pays
  nothing. That holds for the National History Museum's four slots as well: three works by
  one artist paid 3 Culture there, as one does, in all five logged cities that had them (Lódz,
  Paris, Knossos, Pokrovka and Lisbon), and music and writing by one hand in full (Seville,
  Olympia, Hariharalaya). The Hermitage and the Queen's
  Bibliotheque name 3 and 2 and pay every work in full. A simulated game hangs a
  repeat where it pays most. Tourism follows `NonUniquePersonTourism`, 1 or 0, by
  the rows.
- **An Artifact fits an Archaeological Museum and nothing else (2026-12-25).**
  `GreatWork_ValidSubTypes` gives the slots of the Palace, the Apadana and the
  National History Museum every kind but that one. All 104 logged Artifacts were
  in a museum, and 301 works of the other kinds in the Palace, the Apadana, a
  Bank or a National History Museum. We put a fourth in the Palace.
- The live board also credited works to the wrong city when the host listed its
  cities in another order than ours (88 logged turns with works in two or more).

## Sports Media and the Stadium (2026-12-27)

`SPORTSMEDIA_STADIUMENTERTAINMENT` adds 1 Amenity in a city with a Stadium. The card was in
CIVVIS's data and never paid: only a building that serves its own city alone was looked at,
and a Stadium serves every city within 6 tiles. In 1,980 logged games, each city's
"Amenities from civics" against what most cities of the empire without a Stadium had that
turn:

| City with a Stadium | One more | The same | Other |
|---|---:|---:|---:|
| under the card | 592 | 38 | 40 |
| under the card, the Stadium pillaged | 7 | 21 | 0 |
| without the card | 214 | 15,901 | 127 |

Ludwig's Mainz had 7 Amenities before luxuries where CIVVIS counted 6.

## Amenities below zero (2026-12-23)

War Weariness can take more Amenities than a city is given, and the host then
reports a count below zero: 680 of 40,448 city-turns in 23 of 60 live games,
down to -4, each the exact sum of its reported sources. The bridge took every
negative count for the mod's `-1`, a read that failed. It dropped the host's
word on exactly the unhappiest cities and fell back on the model, which knows
nothing of the host's War Weariness: Taumutu, in revolt at 7 short and 40% off
its yields, stood on the board as 2 short and 10% off.

What a city needs is never below zero, so its sign tells a failed read
(`StateCity::amenity_ledger`). Over the 654 city-turns forecast from such a
board, the next turn's yields are exact this often:

| Yield | Before | After |
|---|---|---|
| Production | 9% | 70% |
| Science | 10% | 75% |
| Culture | 10% | 77% |
| Gold | 27% | 77% |

## Who may declare which war, and how long agreements last (2026-12-24)

Read from 130 to 200 live games, all at Online speed, where
`DIPLOMACY_DENOUNCE_TIME_LIMIT` and its like (30) come to 20.

**Either side's denouncement opens the war.** The host lists the wars it allows
against each rival. With no denouncement standing it allowed none of the ten that
need one, on 26,868 rival-turns.

| The Formal War is allowed | Live | CIVVIS before |
|---|---|---|
| to the side that was denounced, from the same turn | 5,708 of 5,708 | never |
| to the side that denounced, 1 to 4 turns later | 0 of 8 | no |
| to the side that denounced, 5 turns later or more | 13 of 13 | yes |

The other wars add their own conditions to the same rule. The Protectorate and
Golden Age War have `DenouncementTurnsRequired` 0 and do not wait: the first was
allowed 1 to 4 turns after our denouncement, 4 times of 8. The Civilopedia says 5
turns for the Protectorate War; the row and the game say 0. Nobody denounces back:
`DiplomaticStateActions` offers `DIPLOACTION_DENOUNCE` to Friendly, Neutral and
Unfriendly leaders only.

**Colonial War** compares the later of the technology and the civic era. That fits
2,340 of 2,341 readings with Nationalism and a denouncement; technologies alone
allow it 23 times too often.

**Reconquest and Holy War.** `DIPLOACTION_DECLARE_RECONQUEST_WAR` has 0 for
capturing and razing too, and `DIPLOACTION_DECLARE_HOLY_WAR` has
`RazeWarmongerPercent` 50 against the Formal War's 300. CIVVIS charged the Formal
War's 100 and 300, and 150. The Reconquest row holds for the cities the declarer
founded ("What a taken city costs").

**How long things last.**

| | Live, Online | CIVVIS before |
|---|---|---|
| Declared Friendship | stands at age 20, gone at 21: 558 of 558 that ran out | gone at 20 |
| Alliance | 20 readings, 47 of 47 | 19 |
| Denouncement by a rival who moves after us | stands at age 21, 160 times; at 22, never | gone at 20 |
| Open Borders in a deal | 30 turns, 80 of 80 | 20 |
| A luxury sold | back after 30 turns 68 times, after 20 twice | 20 |

So the limit is the last age at which an agreement still stands
(`DiplomacyActionView.lua:1511` shows 0 turns left on it), and a denouncement ends
on the denouncer's own turn (`iPlayerOrderAdjustment`, line 1489). A deal has no
limit from the tables: `DiplomacyDealView.lua` writes 30 turns into the item, at
every game speed. Luxuries that came back at other ages had other causes, such as a
new copy; there is no second peak. Gold per turn is written by the same screen
(`ms_DefaultMultiTurnGoldDuration = 30`) and was not measured by itself.

## What a district scores, and a wonder (2026-12-24)

The live seat reads its own score with every state, and the host logs it by
category (`Game_PlayerScores.csv`). The row of a turn is the position at the end
of the turn before, so each score is set against that turn's last frame.

- A district scores 2 if it takes a population slot (`RequiresPopulation`), and
  a unique one 2 more if the district it replaces takes one.
- A wonder scores 15 as a wonder and 1 as a building. Walls and the Palace are
  buildings too.

| District | Points each | Seen in |
|---|---|---|
| Campus, Theater Square, Government Plaza, Diplomatic Quarter, Aerodrome | 2 | five seats of one game |
| Royal Navy Dockyard, Street Carnival, Observatory | 4 | three games |
| Aqueduct, Dam, Canal, Spaceport | 0 | five seats, and the Spaceport in two more games |
| Bath | 0 | one game, one and two of them |
| Thành | 2 | two games, one to seven of them |

The engine gave every district 2, a unique one 4, and a wonder 15 only. In one
game with all categories logged the corrected sum is the host's on 586 of 650
turns. In 60 games of 2026-12-22 the Great People are not exported, so the test
is whether what is left over is a multiple of their 5 points:

| Rule | Turns of 7,580 |
|---|---|
| As it was | 4,445 |
| Districts by slot only | 5,052 |
| Wonders as buildings only | 5,361 |
| Both | 6,625 |

Most misses last one turn: a city grew, fell or changed its religion between the
two readings. Not seen: the Mbanza, which by this rule scores 0. The points for
beliefs (5 each, not 10 for founding) are a separate correction, #9512.

## War Weariness: who tires, and which cities pay (2026-12-24)

The shipped data names the parameters and not how they combine. A first reading
fitted the Amenities cities lost in 342 live games. The host also writes each
change to `Player_WarWeariness.csv`, with its reason, and that log corrected four
parts of the fit. The counts below are from seven logs of 2026-12-24 (1,082
entries, five seats a game), set beside `CombatLog.csv` and the seats' states.

**One account per enemy.** Each civilization holds its weariness against each
enemy by itself. 1,070 of the running totals follow the pair and the other 12 are
the first lines after a loaded save; a single total per player misses 179.

**What a fight adds.** Each blow a side strikes writes one entry:

`(WARMONGER_BASE 16 + Eras.WarmongerPoints x WarmongerPercent) x place`

(the product of the last two cut to a whole number, 4 for a Golden Age War in the
Renaissance)

with the world era's points and the casus belli's percentage. A Surprise War costs
34 a blow in the Medieval era, 43 in the Renaissance and 52 from the Industrial.

| The fight | Weight |
|---|---|
| Own or allied land | 1 |
| Enemy or neutral land | 2 |
| A city or an Encampment shoots, any land | 2 |
| The attacker dies of its own blow | 3 more (`PER_UNIT_KILLED`) |
| The defender dies | nothing more |
| Being attacked, with or without a loss, in a war at 25 percent or more | 0 |
| Striking a city-state (53 blows); any blow with the Free Cities (43) | 0 |

An air strike that harms nothing still costs its entry. The older fit gave kills
abroad a weight of 3 and charged fights with city-states 16; neither appears in
the logs: a Cuirassier killing a Warrior abroad pays 86, which is 43 x 2, and a
Swordsman dying on a Cossack pays 215, which is 43 x 5.

**Decay**, account by account: 50 a turn while at war with that enemy, 200 once at
peace with it, even while another war goes on, and 2,000 at the treaty with it. It
does not scale with game speed.

**What it costs.** Each account is divided by 400 and rounded down, and the
results are added. On turns when two accounts together held 400 more than they did
apart, the host charged by the account: all eight such turns, over three seats.

**An enemy that is gone wearies nobody** (2026-12-26). On the turn the last city of an
enemy civilization fell, its whole account went: from 16 to 0, 14 to 0, 10 to 0 and,
with other wars on, 13 to 4, in 12 of 12 cases in the last 420 long games without RHAI.
CIVVIS kept the account and took 50 a turn off it, an Amenity in eight turns, for a
war that was over.

**Which cities pay.** The empire loses those Amenities, not each city. The library
(`91a7d8`) goes enemy by enemy: those at war before those at peace, the heaviest
account first. Cities taken from that enemy pay it, each up to the Amenities it needs
and 3 more, or 1 more in peace (`LOSS_OVER_REQ_AMENITIES_*`). What is left of all the
accounts falls on cities whose first owner has none, dead civilizations and
city-states among them, up to 1 more than they need, and then on our own. The most
populous pays first. CIVVIS put all accounts together, and a city whose dead founder
had been an enemy paid up to 3 more.

In those 420 games, on 1,955 turns with a captured city, this gives every city's figure
on 1,892, and the older rule on 1,769, all among them. On 3,952 turns with cities of our own
only both give 3,769. The misses have the right cities and two of them the other way
round, as the host counts citizens before the turn's growth. A log does not name the
accounts, so what a captured city pays is taken for its first owner's.

**The side that is attacked** (2026-12-26). The library writes a second entry of each
fight (`3753b4`), `Getting Attacked`, for the side struck:

`(16 - WarmongerPercent) x place`, if above 0

so 16 for a blow taken on its own land or an ally's and 32 elsewhere, 3 more on the
place if its unit dies of it, in a war at 0 percent and none in any other: the lowest
other row is the 25 of a Golden Age War. That is why the seven logs above have none.
At 0 percent are the Liberation, Reconquest and Protectorate Wars, and every kind of
war without a row of its own (`92723c`): those of an Emergency and those a Defensive
Pact brings a third party into. Those counted here as Formal Wars.

One logged game shows both. In `civvis-t12-20261222T152134Z` a Military Emergency was
called on us on turn 133, our other war ended that turn, and the war with the one
member went on as the only one:

| Turn | 135 | 137 | 141 | 143 | 145 | 149 | 151 | 153 | 155 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Amenities our cities lost | 0 | 1 | 1 | 2 | 3 | 4 | 5 | 5 | 6 |
| 16 a blow, given or taken | 0.7 | 1.2 | 1.9 | 2.5 | 3.2 | 3.9 | 4.6 | 4.6 | 5.0 |
| As a Formal War, ours alone | 0 | 0 | 0 | 0 | 0 | 0.5 | 1.4 | 1.4 | 2.2 |

**The percentages add up.** What the enemy adds (Gandhi's 100), our own cards and
governments, Alexander's 100 less and Defense of the Motherland make one sum, so
Alexander's people do tire of Gandhi, and a little under Fascism. The last works on an ally's
land as on our own, and not for a shot of a city.

**A nuclear strike** weighs 10 (`PER_WMD_LAUNCHED`) on top of the place: 12, where
CIVVIS charged 10. A bomber's over its own land would weigh 11, which is not modelled.

Not settled: five Protectorate Wars fit 0.75 or more where the shipped percentage
is 0, and no log holds a nuclear strike. The engine uses the shipped values.

## Favor lost to capitals and to carbon (2026-12-23)

The host prints where each turn's Favor comes from. Over 60 live games of
2026-12-22 two of our three penalties were wrong. (The third, for Grievances,
is right.)

**Captured capitals.** `FAVOR_PER_OWNED_ORIGINAL_CAPITAL` (-5) is about
civilizations. The penalty is there on all 103 logged turns holding a rival's
capital and on none of the 149 holding only a city-state's; we charged both.

**Carbon.** We charged for lifetime emissions, which only grow, so one coal
plant led to the full 20 and stayed there. The host charges for the turn's:
`floor((ours - all civilizations' / civilizations) / FAVOR_CO2_DIVISOR)`, at
most 20, where a fallen civilization still counts in the divisor.

| Emitted this turn, nobody else yet, 6 civilizations | Turns | Host charges | The rule |
|---|---|---|---|
| 6 | 9 | 1 | 1 |
| 7 | 11 | 2 | 1 or 2 (the log rounds) |
| 13 | 15 | 3 | 3 |
| 14 | 4 | 4 | 3 or 4 |
| 19, 20 | 25 | 5 | 5 |
| 26, 27 | 5 | 7 | 7 |

Where others emit too the log has only the world's total, and that includes
emissions that are no living civilization's: 319 of 337 such turns are possible
under the rule, and none can prove it. A divisor of the living civilizations
fits 51 of the 69 rows above, and 2 or 4 in place of 3 at most 24.

It is not small: the penalty cost 15 of the 60 games Favor, up to 620 of 786
earned.

**Whole points, and last turn's (2026-12-26).** The library (`c19510`, `5745f8`) counts
once for each turn of the world. It takes what every civilization's total, in whole
points, has grown by since the last count, and the average of those cut to a whole
number. A third of the difference, cut again, is the charge. That gives every row of the
table above, and is exact on 1,703 of 1,762 logged turns on which nobody else emitted.
Without the cuts it is 1,411.

The count comes before the new turn's fuel burns, so the Favor of a turn pays for the
turn before. On the turns when a coal plant burned more or less than the turn before (28
where the stock tells), last turn's burn fits the charge on 22 and this turn's on 3. We
charged this turn's. The CO2 the log shows runs a turn behind the stock in the same way,
which is why the table reads as if both were the same turn's.

**The climate on the live board.** The host's level counts climate points, and
sea level rise N takes N + 1 of them, as `RandomEvents` says and our simulator
had it. In 31 of 32 games the 1 m band first floods on the turn the level reads
3, and the others are nearly as punctual. The import took the level for the
rise, so the Flood Barrier's price and the worth of clean power ran one step
ahead. It also put the host's CO2, which counts in points, on a board that
counts in thousandths of one: 500 points of ours read as half a point, and the
Carbon Recapture project's value saw a clean world.

## A world that cools again (2026-12-25)

Carbon Recapture takes from the world's CO2, and in six of 330 logged games rivals
took it below zero. The library adds up every player's total, plus or minus,
and nothing stops it at zero (`5717ec`). So:

- **Fewer disasters.** The climate screen's chances go on down the same line. In
  `civvis-t12-20261220T220542Z` a flood, a storm and a drought read 23%, 13% and 6%
  at 16.2 degrees, 6%, 5% and 2% at none, and -15%, -3% and -1% at -19.4. The library
  keeps a slice that is less than nothing (`f908dc`, `57b4d8`): the turn's roll adds
  it back, and it can never be struck. The engine stopped the total at zero.
- **The sea does not fall.** The level fell from 32 to -39 there, and the Flood
  Barrier in Mecca cost 1,600 from turn 197 to 251. A simulated game had this right. A
  board rebuilt from a live game took the sea from the turn's level, so it asked 200.
  It now takes the highest level in the event log. It also threw away a total
  below zero and counted our own CO2 as the world's.

**One rise of the sea a turn.** The turn has one event, and a rise is one
(`6442e8` stops at the first that is due). A world that gains two points in a
turn has its rises on two turns; the engine had both at once. In
`civvis-t12-20261214T210129Z` the level went from 4 to 6 on turn 163: the 1 m land
sank that turn and the 3 m land flooded on the next.

**Recapture and Favor (2026-12-26).** Carbon Recapture lowers its owner's charge for the
turn, since the charge is on what the total grew by and the total takes the recapture
off. It lowers the average too, so the others pay more that turn. That is from the
library alone (`575e58`, `5745f8`): only rivals have run the project in our logs.

## Closed: the Appeal of Mountains, Natural Wonders and water (2026-12-24)

CIVVIS added up the six neighbours for every tile. The game does that for
ordinary land only. The rule is compiled, so this is read from the Appeal the
bridge exports (`plot:GetAppeal()`), over the 40 latest live games:

| Tile | Appeal | Readings |
| --- | --- | ---: |
| Mountain or volcano, unowned | 4 | 1,577 of 1,577 |
| Natural Wonder, land or water, unowned | 5 | 126 of 126 |
| Water, whoever owns it | 0 | 59,531 of 59,531 |

An owner's own additions still count on the first two. In
`civvis-20261223T060358Z` every Mountain we owned went from 4 to 6, and Torres
del Paine from 5 to 7, on the turn our Eiffel Tower stood (173); three Mountains
of other cities had gained 1 and then 2 before it. Water stayed at 0. A Ski
Resort, a River or a neighbour changes nothing.

It matters for a National Park, which pays the Appeal of its four tiles as
Tourism, and for Preserves. A Mountain between Mountains read 6 here, and one
beside mines read below zero.

Four readings in rivals' land were 0 instead (three on Mountains, one on
Paititi). The three we traced went back to 4 and 5 after 10 to 25 turns. We do
not know why.

## Appeal, tile by tile, and what National Parks are (2026-12-25)

`src/game/city/parks.rs`. The Appeal of ordinary land at the end of 330 live
games, against the sum over its neighbours by our rules: 40,738 of 43,742 tiles
exact (land nobody owns, and ours in the 257 games where one figure for the
whole empire explains three quarters of it). Every feature, improvement and
district that occurs has the Appeal we give it, but for this:

| Beside a pillaged | Tiles | We said | The game says |
|---|---:|---|---|
| Mine, Quarry, Oil Well, Encampment, Industrial Zone, Spaceport, camp, each -1 | 666 | an improvement -1, a district -2 | -2, 568 exact |
| Holy Site, Theater Square, Dam, Entertainment Complex, Chateau, each +1 | 151 | an improvement -1, a district 0 | 0, 134 exact |
| anything else | 2,023 | -1 | -1, 1,762 exact |

So pillage takes 1 and leaves what stands there its own.

**Some of the rest is late.** The host does not count again at once: the
neighbours of an Angkor Wat finished on turn 105 gained their 1 on turn 115, and
those of two other Wonders six and seven turns after. Ours gain it at once.

**Old Woods gain 1 from Conservation, on their own tile.** Its text says that Woods "that
have never been removed (old-growth) gain +1 Appeal", and `Features.AddCivic` names the
civic for `FEATURE_FOREST`. The tiles beside them gain nothing: over the dozen turns after
we learned it in 77 games, 2,280 of 2,409 of our tiles beside our own Woods and with nothing
else new kept their Appeal, as 3,138 of 3,316 beside none did. Until 2026-12-26 we took that
to mean the text was empty. Appeal of our own tiles with the same feature, improvement and
district before Conservation and 12 turns after, 300 games:

| Tile | -1 or less | same | +1 | +2 or more |
|---|---|---|---|---|
| Woods | 19 | 92 | 561 | 143 |
| another feature | 197 | 1,286 | 153 | 158 |
| none | 547 | 6,696 | 520 | 420 |

The Woods do what the bare tiles do, plus 1. Vietnam, whose Builders plant Woods from
Medieval Faires, has it from then: the library asks for the same leave (`8e7a7c`).

**Planted Woods are second growth.** Planting marks the tile for good (bit 5 of the plot's
`+0x4d`, set in `bd4010` and nowhere else; `Plot:HasFeatureBeenAdded`). Conservation adds
nothing there (`ace394`), and clearing them pays nothing (`bd6ef8`): "No yield from removing
second-growth {1_Feature}". Woods that grow back after a fire are not planted. We paid a
planted Forest in full, so a Builder could plant and clear for Production. The outside
reader's list pointed at the payment. 🟡 No log has a planted Forest cleared.

**National Parks.** All 62 seen whole are a tile, two below it and one below
those, each of Appeal 2 or more; 19 of their tiles had a road and 35 a resource.
None reads an improvement (`GetImprovementType`, 248 of 248 tiles), where ours
carry one, so a Grove or a Sanctuary beside a park, a Shipyard and Reyna's
Forestry Management took park land for improved. They no longer do. 🟡 That the
game pays them there is read from their rows, which ask for no improvement; no
log has a park beside a Preserve.

The same holds for everything else that asks for an improvement (2026-12-26). In
903 logged games 6,993 park tiles were read 78,420 times: none ever named an
improvement and none was ever pillaged, through 40 floods, 48 tiles that caught
fire and 33 that took Volcanic Soil. So here too:

| | A tile of a National Park |
|---|---|
| Storm, flood, eruption, fire | nothing to pillage or destroy; the ground still burns, floods and gains its soil. We pillaged parks and could destroy them |
| Its resource | not improved: no copy for the Grand Bazaar, Taruga, Johannesburg, Hattusa or Ethiopia. England as Suzerain of Johannesburg (`civvis-t12-20261222T181724Z`) read 2 Production less than ours in Portsmouth from the turn a park took its Copper |
| Eurekas and Inspirations that count improved tiles | not counted |
| Antiquity Sites | can lie there: 36 came up on park tiles |
| A pantheon that pays improved Floodplains | pays nothing |

**The four cities a park pays besides its own** (2026-12-26).
`NATIONAL_PARK_NUM_OTHER_AMENITY_CITIES` is 4, the nearest. The game measures from the
first of the park's tiles (library, `63d090`), which is the southernmost. We measured
from whichever tile was nearest. In 66 boards of the logs with one park and six cities
or more:

| Measured from | Boards where nobody farther was paid |
|---|---:|
| the southernmost tile | 66 |
| the nearest tile (ours) | 51 |
| the northernmost tile | 33 |
| the host city | 46 |

A park stays when its city changes hands (177 tiles) and goes when the city is
razed (12 tiles, three parks). 🟡 No log has a park tile the sea took, so what
becomes of the other three is not known. Ours are no park any more.

## Appeal for Australia and Brazil (2026-12-23)

Brazil's Rainforest reads 1 Appeal to the tiles beside it where another's reads
-1. In the logged Pedro game (`civvis-t12-20261222T201927Z`) every fully seen
plot beside Rainforest that Brazil owned read 2 more for each such tile, on his
land and off it, two readings aside. A Rainforest he did not own added
nothing. So the row follows the owner of the Rainforest, not of the plot judged.

The same game shows the 20% refund on Great People: 24 of 30, 48 of 60 and 96 of
120 points were taken. A Great Person patronized at 260.3 of 330 left 66.3, so
the refund is a share of the whole price there too.

Australia's Campus, Commercial Hub, Holy Site and Theater Square earn 1 at Appeal
2 and 3 at Appeal 4, and a coastal city has 3 more Housing. An adjacency card
doubles the Appeal line too: 236 of 238 readings in 28 logged games of theirs.

Not covered: the settlement scan does not count Appeal when it rates a site for
Australia. Curtin's Production from being attacked and from liberating a city is
in "The first ten turns of a leader's war".

## What Natural Wonders give a city or its owner (2026-12-24)

Besides their yields, and besides what they give units ("What Natural Wonders give
the units that visit them"). `src/game/city/natural_wonder_gifts.rs` has them, for
whichever civilization is there; Pamukkale's Amenities are in `amenities.rs`.

| Wonder | Shipped row | Effect |
| --- | --- | --- |
| Ik-Kil | `IKKIL_PRODUCTION_DISTRICT`, `IKKIL_PRODUCTION_WONDER`, 50 | a district or a Wonder on a tile beside it is built with 50% more Production |
| Paititi | `PAITITI_GOLD_FROM_INTERNATIONAL_TRADE_ROUTES`, 4 | 4 Gold on each Trade Route abroad from a city that owns a tile of it |
| Torres del Paine | `Features.DoubleAdjacentTerrainYield` | the ground beside it pays twice: terrain and Hills, not the feature, resource or improvement on it |
| Eye of the Sahara | `EYESAHARA_PRODUCTION_ATOMIC` 1, `EYESAHARA_SCIENCE_ATOMIC` 3 | its own tiles pay 3 Production and 4 Science from the Atomic Era of the game |
| Zhangye Danxia | `GREAT_GENERAL_ZHANGYE`, `GREAT_MERCHANT_ZHANGYE`, 2 | 2 Great General and 2 Great Merchant points a turn to an owner of any of its tiles |

The last three are new. Torres del Paine used to pay 1 Food and 1 Production for each
of its tiles that touched. Live, level Grassland beside it reads 4 Food, Plains 2 Food
and 2 Production, Grassland Hills 4 and 2, and Plains with Rainforest 3 and 2. A tile
that touches both of its tiles reads no more than one that touches one. The Eye's tiles
read 2 Production and 1 Science before the Atomic Era and 3 and 4 after. Zhangye
Danxia's points are from the rows alone.

## Kongo's and Poland's own traits (2026-12-23)

`src/game/leader_great_works.rs` pays the rows of `TRAIT_CIVILIZATION_NKISI`,
`TRAIT_LEADER_LITHUANIAN_UNION` and `TRAIT_CIVILIZATION_GOLDEN_LIBERTY` that the
engine left out. What the 60 logged games of 2026-12-22 show of them:

| Rule | Readings | Host agrees |
|---|---|---|
| Poland: one Military policy slot is a Wildcard slot (Chiefdom, Monarchy, Theocracy) | 11 | 11 |
| Kongo: 1.5 Great Merchant points for each working Commercial Hub and Market | 1.5, 3, 4.5 and 6 as they were built, then 4.5, 3 and 0 as they were pillaged and lost | all |

The slots come from the deck the host reads back with each card. The same
comparison over all 37 civilizations agreed on 1,226 other decks. The rest are a
World Ideology resolution naming that government, the Forbidden City, Kublai Khan's
own slot, or the turn of a change of government.

**Kongo's works are measured (2026-12-27).** Twelve unmodified logged games were
played as Mvemba a Nzinga. A Relic, an Artifact and a Sculpture each add 2 Food, 2 Production, 1 Faith and
4 Gold to their city, on 878 of 916 city-turns; the other 38 are one captured city that pays
as with one Relic more than the export lists. Kandy's half more is taken of a Relic's own
4 Faith alone (two of them in Mbanza Kongo paid 14, not 15). The Palace holds five works. The
50% on Artist and Merchant points adds to Classical Republic's 15%: 1.65 fits every turn that
can tell and 1.725 none.

No logged Poland held a Relic, so what one pays it follows the shipped rows alone. So do
Poland's claims around an Encampment
and a Fort, which the Māori's Fishing Boats and Australia's Pastures share. A Polish claim that takes a rival's land and converts its
city is in "What Poundmaker, Qin, Jadwiga and Gilgamesh were never given".

## The Cree's early Trader (2026-12-23)

The three rows of `TRAIT_CIVILIZATION_CREE_TRADE_GAIN_TILES`, none of which the
engine had:

| Row | What it does |
|---|---|
| `TRAIT_POTTERY_TRADE_ROUTE` | one Trade Route more with Pottery |
| `TRAIT_POTTERY_ADD_TRADER` | a Trader in the capital, once, with Pottery and a capital |
| `TRAIT_TRADE_GAIN_TILES_EN_ROUTE` | an unowned tile a Trader enters becomes Cree land if a Cree city is within 3 tiles |

`civvis-t11-20261222T115503Z` was played as Poundmaker, and shows all three:

- On turn 24 Pottery came in, the capacity went from 1 to 2, and a Trader stood in
  the capital, all on the one turn.
- Its Traders entered 9 unowned tiles within three tiles of a Cree city. All 9 were
  Cree on that same turn.
- They entered 7 unowned tiles farther out and 7 that another player owned. None of
  those became Cree.

Two readings are ours. The land goes to the nearest Cree city, the older of two as
near, since the log does not say which city took a tile. And all of it is taken as the
route leaves, when the engine lays the route's road too, where the game takes each
tile as the Trader reaches it. On a live board the host hands out both the Trader and
the land. His shared sight with allies came later ("What Poundmaker,
Qin, Jadwiga and Gilgamesh were never given").

## What a city gets when it is founded and when it builds (2026-12-24)

| Rule | Shipped | Live | CIVVIS before |
|---|---|---|---|
| A finished Wonder moves the border by two tiles | `WONDER_FREE_TILES_UPON_COMPLETION` 2 | two or more tiles for 200 of 224 Wonders with that much free land within three tiles; none for all 146 with no free land within five | no tile |
| A Culture Bomb takes land another player owns | Civilopedia, "Culture Bomb"; only `GAUL_MINE_CULTURE_BOMB` and the Preserve have `CaptureOwnedTerritory` 0 | seen for Poland: twelve cities lost a tile and their faith at once | unowned land only |
| It ends three tiles from the city | the same page | not seen | no limit |
| A Dutch Harbor and a Khmer Holy Site are Culture Bombs | `TRAIT_HARBOR_CULTURE_BOMB`, `TRAIT_HOLY_SITE_CULTURE_BOMB` | not seen | no |
| The Oracle adds 2 points of one class to each district | seven `ORACLE_*` rows; the Theater Square's is the Writer's | not seen | 2 of every class, so 6 for a Theater Square |
| Lady Six Sky's cities within six tiles start with a Builder | `TRAIT_LEADER_NEARBY_CITIES_GAIN_BUILDER` | 5 of 5, and none farther away | no |
| Philip II's cities off his Capital's continent do too | `TRAIT_INTERCONTINENTAL_BUILDER` | not seen | no |
| Rome's cities start with a road to the Capital | `TRAIT_FREE_ROADS_TO_CAPITAL` | 14 of 14 | no |

A Culture Bomb leaves a City Center, a finished district and a Wonder with their
owner. What was still being built on a tile it takes is lost, with the Production
paid. Rome's road needs the city to be within a Trade Route's 15 tiles, as the crow
flies, which is how the engine measures routes.

A city that loses land to Jadwiga's Culture Bomb takes her religion since "What
Poundmaker, Qin, Jadwiga and Gilgamesh were never given".

## Gaul's Mines and Ambiorix's fighters (2026-12-24)

`GAUL_MINE_CULTURE_BOMB` (`Byzantium_Gaul_Civilizations.xml`; `ImprovementType`
Mine, `CaptureOwnedTerritory` 0) is Gaul's only Culture Bomb. The engine claimed
land around every Gallic specialty district and none around a Mine; it is now
the other way round, with Poland's Fort, the Māori's Fishing Boats and
Australia's Pasture in `Game::leader_claims_land_around`.

`TRAIT_GRANT_CULTURE_UNIT_TRAINED` (`Byzantium_Gaul_Leaders.xml`; Culture, 20)
pays Ambiorix a fifth of the cost of each unit he trains that is not a civilian,
and was missing. The Basilikoi Paides has the same effect with Science, 25 and
one city. Both now take their share of the cost at this game's speed, which is
what the city paid; the Basilikoi Paides took it of the Standard cost except for
Corps and Armies. No logged Macedon built one and the export carries no civic
progress, so the choice of price is not confirmed by a host reading.

## India's Missionaries, Trade Routes, peace and war (2026-12-23)

`game/leader_india.rs`. Dharma had only its Amenity here, and Satyagraha nothing.

| Row | What it does |
| --- | --- |
| `TRAIT_MISSIONARY_SPREADS` | a Missionary has 2 more spreads |
| `TRAIT_ORIGIN_DESTINATION_RELIGIOUS_PRESSURE` | India's own Trade Routes carry twice the pressure, both ways |
| `TRAIT_FAITH_PEACEFUL_FOUNDERS` | Gandhi: 5 Faith a turn for each civilization met, India too, that founded a religion and is at war with nobody |
| `TRAIT_INCREASE_ENEMY_WAR_WEARINESS` | Gandhi: double war weariness for a blow struck at India |

In 60 logged live games a rival Gandhi's Missionaries were seen with 5 spreads on 33 of 55 sightings and never above 5 but twice; every other civilization's were at 3 or fewer on 85%.

**A founder counts while it is at war with nobody (2026-12-27).** The text says a founder "is not currently at war", which CIVVIS took as at war with India. The game asks the founder's own wars, all of them (`9fe3b0`, `91de90`), and India's for its own share. The log names the source ("+10 from peaceful religion founders"), and five games played as Gandhi also list who is at war with whom, as far as he has met them. Of 862 turns the founders' own wars explain 852, and the wars with India alone 582. For example:

| What happened | Paid |
| --- | --- |
| two founders at peace with India go to war with each other (`civvis-t12-20261215T004009Z`, turn 103) | 10 to 0 |
| they make peace (turn 147) | 0 to 10 |
| India, a founder itself, goes to war with somebody who founded nothing (`civvis-t12-20261213T022652Z`, turn 64) | 10 to 5 |
| India fights the Free Cities alone (66 turns) | its own 5 every time |

The other ten turns are one stretch in which a founder at peace with everybody on the list was not paid for. The list leaves out city-states and whoever India has not met.

🟡 A war with a city-state alone counts too: the library asks every living player, and no logged Gandhi had such a war. The same question decides Flower Power's half more for a concert's host, which now minds its city-state wars as well.

The Gathering Storm text also promises 1 Diplomatic Favor for each such founder. No row pays it, and on all 1,027 logged turns the game's own list of Favor adds up without it, so CIVVIS pays none.

Double weariness multiplies what policies leave. That reading is the text's.

`TRAIT_GAINS_ALL_FOLLOWER_BELIEFS`: a city India owns has the follower belief of every religion with a follower in it, and its majority's other beliefs once. In a live Deity game (2026-12-22) Patna, which holds the Great Lighthouse, was paid Divine Inspiration's 4 Faith by Buddhism on every turn from 92 to 122, whether its majority was Judaism, Buddhism or no one's.

## Four civilizations' land (2026-12-23)

Every owned Farm, Mine and Nubian Pyramid of the live games of 2026-12-22 that
Nubia, the Khmer and the Maya played, read every third turn, against what the
engine paid for the same plot:

| Rule | Tile-turns it covers | Host pays it |
|---|---|---|
| Nubia: a Mine on a bonus or luxury resource, 2 Gold | 67 | 67 |
| Nubia: a Mine on a strategic resource, 1 Production | 124 | 124, 32 of them 1 more |
| Nubian Pyramid: 1 Science for a Campus beside it | 42 | 41 |
| Nubian Pyramid: 1 Production for an Industrial Zone | 41 | 41 |
| Nubian Pyramid: 1 Culture for a Theater Square | 13 | 13 |
| Nubian Pyramid: 1 Gold for a Commercial Hub or Harbor | 6 | 6 |
| Khmer: a Farm beside a Holy Site, 1 Faith | 170 | 170 |
| Khmer: a Farm beside an Aqueduct, 2 Food | 127 | 124, 4 of them 2 more |
| Maya: a Farm, 1 Gold | 23 | 23 |
| Maya: a Farm beside an Observatory, 1 Production | 8 | 8 |

Every higher reading is on a plot that a flood or a forest fire had enriched: it
paid the same extra before it was improved. The Pyramid's Food from a City Center is
seen on two plots, both enriched before it was built. Each build added 3 Food, 2 of
the Pyramid's own and 1 for the City Center. No Pyramid stood beside a Holy Site.
Three Khmer Farms read 1 or 2 Food short on one turn each, which is unexplained.

Korea's Farms and Mines beside a Seowon follow the shipped rows. No Korean game was
among these; `korea-mines-beside-the-seowon` records that the live host pays them.

Builders price the same rows, except Korea's, which that gene already prices.

### Catherine's Magnificences (2026-12-26)

The second Catherine de Medici has 2 Culture on an improved luxury beside a Theater Square
or a Château (`MAGNIFICENCES_CULTURE_LUXURY_ADJACENT_TO_THEATER_SQUARE_OR_CHATEAU`). CIVVIS
paid nothing. In the shipped file the row of the Amount has a space after its modifier's
name, so it was not certain that the game pays it. It does, in all nine logged games of
hers:

| An improved luxury of hers | Readings | Culture |
|---|---:|---|
| beside neither | 58 | what the luxury pays: 0, or 1 on Amber, Coffee, Jade, Marble and Silk |
| beside one or more | 41 | 2 more, never 4; a Château of another city of hers counts |

One more reading, of Coffee, was taken three turns before the Château beside it; the next
one has the 2. The library asks for a district that is complete, for a neighbour that is
not pillaged and for the improvement that works the luxury, and does not ask who owns the
neighbour. She plays only where the leader was observed: `data/civs.json` has the Black
Queen for France.

## The Maori's woods (2026-12-23)

`TRAIT_CIVILIZATION_MAORI_MANA` pays Woods and Rainforest with no improvement 1
Production, 1 more from Mercantilism and 2 more from Conservation. Nothing here
paid it. In the logged Maori game (`civvis-t12-20261222T142711Z`, every fourth
turn) all 161 readings of such a plot match with the rule. So do 203 of Lumber
Mills, and 14 of pillaged ones, which the host pays as plain Woods: a pillaged
improvement is still an improvement.

A Builder is charged what the wood would stop paying, so a Lumber Mill or a Mine
on it has to earn more than it takes away.

Two more rows follow the shipped data without a reading behind them: Fishing
Boats pay 1 Food more, and the Maori cannot harvest a resource.

## A unique improvement is priced at what its tile will pay (2026-12-23)

A plot with a unique improvement has always been paid in full here. A Builder
choosing the job saw only the printed yields: 1 Food for a Terrace Farm that
pays 4 Food and 1 Production beside three Mountains and a river, nothing at all
for an Ice Hockey Rink. `Game::unique_improvement_clauses` asks the rules that
pay the plot, so the price and the pay cannot drift apart, and a test compares
the two for every unique improvement in the ruleset.

The live games of 2026-12-22 show the cost. Leaders who own one built few or
none:

| Leader | Turns | Built |
|---|---|---|
| Pachacuti (three games) | 372 | 1 Terrace Farm |
| Laurier (two games) | 323 | 0 Ice Hockey Rinks |
| Menelik | 213 | 0 Rock-Hewn Churches |
| Gitarja | 106 | 1 Kampung |

Of 240 logged boards of 16 such leaders, 16 give another order, to Moai, Ice Hockey
Rinks and Mekewaps in place of Mines and Farms. The Inca's do not change there:
they owned one or two bare hills beside Mountains a game.

Six such leaders on 480 matched simulated maps, with the live gene list (Inca,
Netherlands, Cree, Indonesia, Canada, Egypt):

- together they earn 0.7 to 1.7% more Culture from turn 80 on, and no yield falls;
- the Inca earn 3 to 5% more Food and Population;
- Indonesia won 96 of the 480 maps before and 80 after, and 52 and 36 of an earlier
  240. With the new price for Indonesia alone, on 695 of those maps, it won 144
  before and 132 after (z -1.1) with a slightly larger economy. The rest of the loss,
  to 112, comes only when its rivals have the price too.

Pricing every improvement this way, not only the unique ones, was tried and dropped:
Science fell 1% at turns 120 to 140 and nothing rose.

The Open-Air Museum keeps its own price (`sweden-builds-open-air-museums`): its
Culture is the city's and not the plot's. The frozen rating anchor, and the
`oldguard` rival built on it, keep the printed price.

## The Inca's Mountains (2026-12-23)

`TRAIT_CIVILIZATION_GREAT_MOUNTAINS` lets the Inca work Mountains. Each pays 2
Production, 3 once the world is in the Industrial era, and 1 Food for every
Terrace Farm beside it. The engine offered a city its Mountains and paid nothing
for them, so no simulated Inca citizen worked one.

Worked Mountains in Pachacuti's three live games of 2026-12-22, counted once per
plot and turn:

| World era | 2 Production | 3 Production |
|---|---|---|
| Classical to Renaissance (1 to 3) | 52 | 0 |
| Industrial on (4 to 7) | 0 | 296 |

None of those had a Terrace Farm beside it, so the Food is from the shipped rows
alone. The live board already took each worked Mountain's pay from the host. What
changes there is a plan that looks ahead, across an era or a new Terrace Farm.

## What an improvement is paid for its neighbours (2026-12-24)

All 90 rows of `Improvement_Adjacencies` were read against the engine. Four
improvements were paid for the wrong neighbours:

- **Terrace Farm.** Its two Food rows name the Terrace Farm, with Feudalism for
  the pair and Replaceable Parts for each. The engine counted Farms, from the
  start. In `civvis-t12-20261222T134952Z` one kept its 3 Food when a Farm rose
  beside it. Each Aqueduct pays 2 Production; the engine paid once.
- **Pasture.** Each Outback Station beside it pays 1 Production after Steam
  Power. The engine had no such rule. In `single-20261224T124449Z` the Pasture
  beside a station went from 3 to 4 and the one without stayed at 2. A rival's
  Pasture gained the same from Australia's station, so the row asks nobody's
  civilization.
- **Mound.** `OtherDistrictAdjacent` takes the City Center, as the Monastery's
  row does. After Replaceable Parts in `civvis-t12-20261222T123730Z-cont1`, plots
  with no feature:

  | Beside it | Food over the bare plot | Plot-turns |
  |---|---:|---:|
  | nothing | 0 | 44 |
  | City Center | 1 | 2 |
  | City Center and one district | 2 | 14 |
  | City Center and two districts | 3 | 18 |

- **Colossal Head.** Woods and Rainforest are two rows, so before Humanism one of
  each makes no pair. No seat of ours owned one; this follows the rows alone.

Not settled: whether a row that names a district also takes its unique
replacement. The game has rows of its own for the Lavra and the Observatory beside
a Mahavihara and none for the Seowon. The engine pays all three.

## Canada's Tundra (2026-12-23)

`TRAIT_LEADER_LAST_BEST_WEST` opens flat Tundra to Farms, and Tundra Hills with
Civil Engineering. On Tundra and Snow, hills included, Farms and Camps pay 2 more
Food and Mines and Lumber Mills 2 more Production. The engine had none of it, so
the live seat did not know it could farm the ground Canada starts on.

| | `civvis-t12-20261222T111250Z` | `civvis-t12-20261222T180605Z` |
|---|---|---|
| Turns played | 143 | 180 |
| Farms on Tundra | 0 | 0 |
| Bare flat Tundra owned at the end | 18 | 19 |

The host pays a Mine on Snow Hills 4 Production before any upgrade (1 for the
hill, 1 for the Mine, 2 for the trait), and a Camp on Tundra Deer 4 Food. The Lumber
Mill's row and its text both take in Tundra Hills in the installed game (checked again
2026-12-26).

Of 120 logged boards replayed, 64 give a Builder another order. The board
already corrects each standing improvement to what the host pays, so forecasts
stay put except in 8 city-turns, where a storm the engine rolled and the host did
not pillages a Mine or a Lumber Mill. Such a city now loses the trait's 2 as well.

Tundra and Snow plots at half price, and twice the strategic resources from them,
were added later (`game/city/last_best_west.rs`). A live seat reads the prices from
the host.

## Ludwig's Wonders and Choral Music (2026-12-23)

**Swan King.** `LUDWIG_WONDER_ADJACENCY` pays 2 Culture from a Wonder for each
district beside it, a City Center included. In `civvis-t12-20261222T141223Z`
Munich read "+2 from Wonder" for the Temple of Artemis and again for the Great
Bath, both beside its City Center, and nothing for Stonehenge, which stood
beside no district. With Castles (`LUDWIG_CULTURE_TOURISM_DISTRICTS`) the same
Culture is Tourism too: the host ran 2, 4 and then 6 Tourism over the engine as
the first, second and third such Wonder stood. The trait covers every
district's Culture adjacency, a Theater Square's as well. That is measured (2026-12-27): on
168 turns of 34 logged games the Culture adjacency of his Theater Squares changed and that of
no other district, and Tourism moved by the same number on 120 of them and by nothing on 2.
Before Castles it stood still on 72 of 73.

The host pays from the turn the Wonder is placed, and so does the engine since
"[Every leader replayed](#every-leader-replayed-2026-12-26)".

**Only adjacency is paid again as Tourism (2026-12-27).** When Nan Madol came under our
Suzerainty on T219 of `civvis-t12-20261214T233129Z`, the district Culture in the city
ledgers went from 28 to 84 and the Tourism stayed at 296. CIVVIS added the 56 to it, for
Ludwig and for Kenzo Tange alike. The library keeps three numbers for each yield of a
district:

| Row | Field | In the adjacency (`4e4288`) that cards double and Tourism repeats |
|---|---|---|
| `EFFECT_ADJUST_DISTRICT_YIELD_CHANGE`: Nan Madol | `+0x110` | no |
| `EFFECT_ADJUST_DISTRICT_BASE_YIELD_CHANGE`: the Royal Navy Dockyard's 2 Gold abroad, the Mbanza's Food and Gold | `+0x140` | yes |
| `EFFECT_ADJUST_DISTRICT_YIELD_MODIFIER`: the cards | `+0x170` | the percentage |

So Naval Infrastructure and Economic Union pay the Dockyard's Gold abroad twice too, which
they did not in CIVVIS. In our ten logged games of Victoria's neither card was in while a
Dockyard stood, so that part is the library's word alone.

**Kenzo Tange reaches the districts that are finished as he acts (2026-12-27).** His five
rows are `RunOnce` over the city's districts. Ancyra got both charges by T183 of
`civvis-t12-20261214T213210Z` and finished its Holy Site on T184: 5 Faith, 5 Culture and 5
Production there, and 5 Tourism less than CIVVIS had from then on. In
`civvis-t9-20261203T220335Z` the two were equal until Kerma, his city, finished a Theater
Square with 1 Culture on T207; CIVVIS was 1 too high from that turn. Of the 38 shipped
`RunOnce` rows that reach a collection, only his, Ibn Khaldun's and Dwight Eisenhower's
leave something behind, and the other two already kept to the cities of their moment.

**Choral Music** pays a flat 2 Culture for a Shrine and 4 for a Temple. The
engine paid the building's own Faith, which is 6 for the Khmer Prasat. Angkor
Wat, Angkor Thom and Malinalco read "+4 from Prasat" on every logged turn
(`civvis-t12-20261222T152134Z`).

Over the 204 city-turns this moves, the next turn's Culture is exact on 81%
from 1%. Ludwig's Tourism is exact on 92% of 77 turns from none.

## What an age asks (2026-12-24)

The live seat exports the era score that ends the era in a Normal Age and the
score that ends it in a Golden one, with the score the era opened at. Over 312
live Online games followed from their first turns, all 2,024 era changes fit

    Normal = 10 + cities + 5 × past Golden Ages − 5 × past Dark Ages
    Golden = Normal + 11

counted from the score at the change, with the age just entered among the past
ones, and every one of 313 games opens at 8 and 19: one city and the Ancient
era's −3. It holds from Prince to Deity, with and without each of the mods those
games ran, and no threshold moved inside an era.

The shipped bases are 14 and 28, and `GameSpeed_Scalings` has a gentle curve,
`SCALING_SLIGHT`: 80% at Online, 90 Quick, 110 Epic, 120 Marathon. The bases
scaled by it and cut to whole numbers are 11 and 22 at Online, and with
`THRESHOLD_SHIFT_PER_CITY` for each city *after the first* that is the formula
above exactly. The game's library reads them the same way, so every speed follows
it: Quick 12 and 25, Standard 14 and 28, Epic 15 and 30, Marathon 16 and 33. The
engine opened every game at 12 and 26; Online opens at 8 and 19, Standard at 11
and 25.

**Not measured:** the other speeds in a live game. A Marathon game of March 2019
is described with 11 between Normal and Golden
([thread](https://forums.civfanatics.com/threads/the-golden-age-threshold-for-the-ancient-era-is-too-low.643450/)),
which does not fit the 17 here.

## What scales with the game speed, and how (2026-12-24)

The game scales in two ways. Costs go by `GameSpeeds.CostMultiplier` (Online 50,
Quick 67, Epic 150, Marathon 300) and are cut to a whole number. Lengths of time
go by the `GameSpeed_Durations` table (30 turns are 20, 25, 40 and 60). Some
lengths and thresholds follow the *cost* curve all the same, and these used the
wrong one here, or an estimate at the speeds nobody had logged:

| Rule | Shipped value | Game: Online, Quick, Standard, Epic, Marathon | CIVVIS before |
|---|---|---|---|
| Levy | `LEVY_MILITARY_TURN_DURATION` 30 | 15, 20, 30, 45, 90 | 20, 25, 30, 40, 60 |
| Alliance level 2, in points of one a turn | `ALLIANCE_LEVEL_TWO_XP` 320, four a turn | 40, 53.5, 80, 120, 240 | 80 at every speed |
| Alliance level 3 | `ALLIANCE_LEVEL_THREE_XP` 960 | 120, 160, 240, 360, 720 | 240 at every speed |
| Era, shortest and longest | `Eras_XP1` 40 and 60 | 20/30, 26/40, 40/60, 60/90, 120/180 | 20/30, 35/50, 40/60, 50/80, 80/120 |
| Warning before an era ends | `NEXT_ERA_TURN_COUNTDOWN` 10 | 10 at every speed | 10, 9, 10, 15, 25 |
| Governor settles in | `GOVERNOR_BASE_TURNS_TO_ESTABLISH` 5, Victor 3 | the same at every speed | up to 15 at Marathon |
| Delegation and Embassy | `DiplomaticActions.Cost` 25 and 50 | 10/25, 15/30, 25/50, 35/75, 75/150 | 10/25 at every speed |
| Opening Gold | `StartEras` Ancient 10 | 5, 6, 10, 15, 30 | 0 |

An alliance also keeps its points when it is renewed with another type; they
started again from 0. A later start pays its own `StartEras` Gold and Faith.

**Live, all at Online.** All 100 games logged from turn 1 open with 5 Gold. The
same city-state is levied again 15 to 17 turns later 11 times, 14 twice, and never
after 5 to 13. Ten alliances followed from their start reached level 2 after 24 to
32 allied turns, which is 40 points with a trade route or two; seven of them had
changed type 3 to 11 turns before.

**Not measured:** the other four speeds. They follow the game's library, whose
reading is right wherever an Online game can check it, except for the experience
a promotion asks: it scales that, and live Online units stop at 15 and 45.

## Golden Ages that paid too little (2026-12-24)

Four Dedications were missing rows of their Golden half. A Heroic Age pays them
too, and a Normal or Dark Age does not (`src/game/golden_dedication_tests.rs`).

| Dedication | Shipped row | Pays |
|---|---|---|
| Hic Sunt Dracones | `COMMEMORATION_EXPLORATION_GA_SEA_MOVEMENT` 2 | naval units +2 Movement |
| | `COMMEMORATION_EXPLORATION_GA_EMBARKED_MOVEMENT` 2 | embarked units +2 Movement |
| Wish You Were Here | `COMMEMORATION_TOURISM_GA_NATIONAL_PARKS` 100 | National Park Tourism doubled |
| | `COMMEMORATION_TOURISM_GA_WONDERS`, `ScalingFactor` 150 | Wonder Tourism +50% in a city with an established Governor |
| Sky and Stars | `COMMEMORATION_AERONAUTICAL_GA_ALUMINUM` 2 | +2 Aluminum a turn for each source worked |
| | `COMMEMORATION_AERONAUTICAL_GA_AIR` 100 | air units earn double experience |
| Automaton Warfare | `COMMEMORATION_AUTOMATON_GA_FREE_GDR` 1 | a Giant Death Robot in the Capital |
| | `COMMEMORATION_AUTOMATON_GA_FREE_URANIUM` 3 | +3 Uranium a turn |
| | `COMMEMORATION_AUTOMATON_GA_URANIUM_MINES` 1 | +1 Uranium a turn for each source worked |

Automaton Warfare also made robots 50% faster to build here. No shipped row does,
so that is gone.

The logged games show most of it, at Online speed, so none of these amounts
scales with the speed:

- **Movement.** On the turn the Golden Age began, galleys went from 4 to 6 and
  from 3 to 5, and embarked units from 2 to 4 and from 4 to 6 (5 games that had the
  same unit on both turns). An embarked unit gains 2, not one 2 for each row.
- **Aluminum** income rose by 2 for each mine: 2 to 4, 4 to 8, 7 to 13.
- **Uranium** income went from 0 to 3, and from 3 to 7 with one mine.
- **The robot** stood at or beside the Capital in all 28 games that chose the
  Dedication for the first time. Two games chose it again in a second Golden Age,
  and both got a second robot.

The Tourism rows and the air experience are read from the tables only; the one
logged game with Wish You Were Here had no Tourism. On one Wonder the library adds the
150 to France's 200 and pays 250%. On one park it takes the Golden Gate Bridge's 100 of
what the Dedication has doubled ("Tourism, city by city").

## What a project does while it runs, and what starting it takes (2026-12-24)

**Bread and Circuses** adds a whole point of Loyalty pressure for each Citizen,
`Projects_XP1.IdentityPerCitizenChange` 1.0, in both the Entertainment Complex and
the Water Park row. We had 0.5, which is the figure in its Civilopedia text. Over
the turns the project started or stopped in 44 logged games, 23 changes of Loyalty
per turn fit 1.0 within 0.05 and none fits 0.5.

**Holy Site Prayers** double the religious pressure their city puts on others,
`Projects_XP2.ReligiousPressureModifier` 100. We had only the Faith and the
Prophet points. In the host's pressure lens, on the turn prayers started or
stopped:

| Source city | Step | Cases |
|---|---|---|
| Holy Site city that exerts 4 | 4 | 35 |
| the same with Moksha established | 4 | 8 |
| Holy City that exerts 8 | 8 | 8 (4 in 3 more) |
| the same with Moksha established | 8 | 2 |
| Holy City that exerts 16, by a belief | 16 | 2 |

So the project adds to the Governor's percentage and multiplies the belief's.
Whether it also reaches the pressure a Trade Route carries was not measured; that
is unchanged.

**Three projects take a strategic resource as they start**
(`Project_ResourceCosts.StartProductionCost`): the Orbital Laser (our
`lagrange_laser_station`) 30 Aluminum, a Nuclear Device 10 Uranium and a
Thermonuclear Device 20 Uranium. They cost nothing here. The game speed scales
the bill as it does a unit's: at Online the Orbital Laser took 15 on the turn it
began (47 to 32, 24 to 9, 15 to 0), and 15 in stock is enough. No logged game built
a nuclear device; those two rest on the same column, and were listed with as little as 5
Uranium in stock for the first (its price on Online) and 12 for the second (10). A project that is set aside
and taken up again is not charged twice, and the next one of a repeatable project
pays again.

A pad without the Aluminum builds the Terrestrial station, which has no such row,
and a city without the Uranium is not offered the device.

## A City-State Emergency gives no Movement and no Strength (2026-12-24)

`EmergencyBuffs` has one row for `EMERGENCY_CAPTURE_CITY_STATE`:
`EMERGENCY_PREVENT_FREE_CITY_BUFF`, the 20 Loyalty that keeps the taken city from
rebelling. The member's +1 Movement in the target's land and the target's -2
Combat Strength belong to `EMERGENCY_MILITARY` and `EMERGENCY_NUCLEAR`, and to
`EMERGENCY_BACKSTAB` with -3 (`*_MEMBER_MOVEMENT_BUFF`,
`*_MEMBER_COMBAT_STRENGTH_ATTACK`, `*_MEMBER_COMBAT_STRENGTH_DEFEND`). We gave them
in every Emergency (`Emergency::arms_its_members`). The one logged game with a
City-State Emergency had a Military one at the same time, so this is read from the
table only.

## One Power Plant pays a city (2026-12-25)

An Oil Power Plant sends 3 Production to every city within 6 tiles and a Nuclear one
4. A Coal one sends nothing, and pays its own city what the Industrial Zone's adjacency
is. The engine kept the best of what was sent and then added the Coal Power Plant's
own, so such a city had 3 or 4 Production too much.

330 logged games say what a city with a Coal Power Plant of its own is paid when it
is in reach of an Oil or Nuclear one, by the city's own Production ledger:

| The city | paid for one plant | paid for two |
|---|---|---|
| without Vertical Integration | 6,004 turns | 0 |
| with Magnus and Vertical Integration | 0 | 449 turns |

It is the better one that pays. Magnus's Industrialist counts for the city's own
plant: Zaragoza's Oil Power Plant paid 5, not a Nuclear one's 4, on turn 241 of
`civvis-t12-20261214T220329Z`. Tervanna's Coal one paid only his 2 on turn 233 of
`civvis-t12-20261215T025820Z`, and the turn after an Oil one's 3 took its place.

**Tesla's 2 on a Coal Power Plant** go the same way. With Vertical Integration a city
has them beside its own plant's, on all 54 logged turns; the engine left them out.

**Zhang Qian and Marco Polo on a live board.** Each leaves 2 Gold for every foreign
Trade Route to the city he retires in. Simulated games had this. A board rebuilt from
a live game did not: Cairo's ledger in `civvis-t12-20261220T220542Z` read 8 Gold from
four incoming routes on turn 112, 6 from three on turn 130 and 4 from two on turn 167,
and the board had none.

## Who gets the Power when fuel is short (2026-12-23)

The board carries what each city needs and what its plants gave it, so a turn
short of coal shows whom the host serves first. The 60 live games of
2026-12-22 have 174 such turns, in ten games. The engine served the cities with
the fewest plants in reach first, a rule chosen on turns with fuel to spare.

| Rule | Every city's Power right |
|---|---|
| fewest plants in reach first (the engine) | 32 of 174 |
| in city order | 136 |
| plant by plant in city order, its own city first | 148 |
| the same, with Magnus as below | 173 |

**The order.** Plants burn in the order of their cities. Each serves its own
city first, then the others it reaches in city order. What the last unit makes
over goes to the next city that plant reaches, and to no other plant's. The one
miss had 45 coal left: a building finished on that turn. The same rule fits all
32 turns with Oil or Uranium plants, which do not show which fuel goes first.

**Magnus** (Industrialist, +1 Power a unit) counts for units burnt for his own
city, whichever plant burns them, and not for what his city's plant sends out.
In `civvis-t12-20261222T123730Z-cont1`, turns 191 to 201, seven coal made 29
Power while his city drew on the plants and 28 once it needed none.

**Reach.** A plant is a regional building of its district: 6 tiles from the
Industrial Zone, 3 more for the suzerain of Mexico City and 3 more for the
plant Tesla retired at. The engine stretched Factories and not plants. Under
Mexico City 95 of 97 city-turns at 7 to 9 tiles were fuelled. The 12 fuelled at
that distance without it were all in reach of Tesla's plant
(`civvis-t12-20261222T101856Z` turn 163, 9 tiles). None past 9 was.

On the city forecasts this moves, the next turn's Production is exact on 61%
from 5%, Science on 63% from 4%, and Gold on 67% from 8%.

## What burning fuel emits (2026-12-23)

The climate export carries our own lifetime CO2, so two boards give a turn's
emissions. The engine matched 22 of 846 such turns of the 60 live games of
2026-12-22, and was 13 points short on average.

**Game speed.** Every lump of fuel emits twice what we charged: 6.56 points for
coal in a plant, where 4 Power at 820 is 3.28, and 3.92 for oil. All logged
games are Online, whose costs are half of Standard's, so the engine multiplies
by 100 over the speed's cost percentage (`Game::emissions_factor`). The other
speeds follow from that reading and are not measured.

**Units** burn at half the plant's rate, as before. The host counts whole lumps
over the game, so one unit reads 6, 0, 7, 0. So does CIVVIS since 2026-12-26; it
gave 3.28 a turn.

**Fuel burnt outside a power plant (2026-12-26).** The library has one function for
carbon (`575788`) and twelve calls to it, each saying what burnt the fuel. We had two:
upkeep and power plants. The others:

| What burns | Share | Evidence |
|---|---|---|
| a unit's price, when its production starts, or when it is bought or upgraded | half | the counts below |
| a Railroad's Coal | whole | library alone: our seat laid none in 440 logged games |
| the Uranium of a nuclear device | whole | library alone |

In `civvis-t12-20261215T092536Z` two Ironclads were started on turn 122 and our CO2 went
from 0 to 6 on turn 123, with neither ship built. On 812 turns of 81 games with coal
ships and no power plant yet, upkeep alone gives the host's number on 374 and upkeep with
the prices on 782. Where the two differ it is 19 against 427. Only a major civilization's
fires count.

**A lump of coal is shared where its plant reaches.** We rounded the empire's
whole draw up once. The host rounds up at a plant, and what the last lump makes
over goes to any other city that plant reaches. Over 313 pairs of turns with
coal plants only and an unchanged army and demand:

| Rounding | All pairs | Pairs with a city out of the first plant's reach |
|---|---|---|
| each city alone | 60 | 16 of 54 |
| once for the empire | 253 | 24 of 54 |
| at each plant, shared in reach | 261 | 39 of 54 |

`civvis-t12-20261222T180605Z` t145 shows it plainest: two cities lacking 2
Power each, no plant in reach of both, and 2 lumps burnt. Which plant a city
with a choice draws on is settled below, in "Who gets the Power when fuel is
short".

**Rivals emit too.** The Favor charge is against the average civilization, and
a mirrored rival burns nothing, so the live board now takes the rivals' share
from what the host's world total grew by between two boards
(`ObservedClimate::co2_rivals_per_turn`; the board is rebuilt every turn, so
`mirror/climate_history.rs` reads the earlier one back from the event log). With
our own emissions read off the
host, the charge is exact on 57% of 843 turns that way against 18% with clean
rivals, and within 1 Favor on 74% against 41%. The world's total also holds
emissions that are no living civilization's: the surcharge below.

With all three, the forecast of our whole Favor income is exact on 88.2% of
7,566 turns, from 84.5%, and misses by 1.57 on average, from 1.72.

**The surcharge for lost forest (2026-12-24).** The host lifts the world's
total, and nobody's own, by -20% to +50% for the Woods, Rainforest and Marsh
the world has lost (`DeforestationEffects`). Its own event log
(`Game_RandomEvents.csv`) shows it: over turns 80 to 93 of one game buildings
and units emitted 1,709 points and the total grew by 2,562, with the surcharge
column at 50. In two of the 60 games nobody but us burned fuel for a while, and
the total grew by 1.5 times our own emissions; in a third by exactly ours.

We took the whole growth less our own for the rivals' smoke. On the 38 turns
where nobody else can have emitted, the charge read that way is exact on 18, and
on 30 with the surcharge taken off. Over all 853 turns we emitted, the best
single surcharge for each game is exact on 686 against 593 with none, which
flatters it, since it is picked after the fact. The bridge now exports the
host's own figure (`GetCO2FootprintModifier`), so nothing has to be guessed.

**How the surcharge is reckoned (2026-12-24).** The bridge's readings of two
whole games settle it:

- From the first CO2 on, each turn is given points for the forest gone by then
  (`DeforestationLevels`): -1 below 10%, 1 below 25%, 3 below 40%, 5 above.
- The average of all those turns picks the percentage (`DeforestationEffects`):
  -20% below 0, none below 1, 10% below 2, 30% below 3, 50% from there on. That
  is the host's figure on all 144 turns that had one.
- The percentage is on the whole total, not on each turn's emissions. In one
  game it went from 30% to 50% on turn 106: that turn 64 points were emitted and
  the total rose by 490. Read so, the total is right within 4.4% on all 59 turns
  of 100 points or more. With each turn at its own percentage the worst is
  14.4% off.
- Climate points are counted from the raised total (3,064 on a Small map is
  level 4; what was emitted, 2,050, would be 2).

A simulated world is now charged the same way (`src/game/deforestation.rs`).
The bridge took every jump of the percentage for the rivals' smoke: about 290
points instead of 27 on that turn 106. It now frees each total of its own.

Not settled: the exact count of forest. The text names Marsh, Woods and
Rainforest, and that is what we count, against the start. The five seats' joint
view had 29% and 31% of it gone when the host said 40%, and 21% when it said
25%. They do not see what falls in the fog or fell before they came.

## How often Influence earns Envoys (2026-12-24)

`Governments` gives Influence per turn and the Influence an Envoy payment
costs, at Standard speed. The engine used both as they stand at every speed.
Live games, all at Online, pay twice as often. Commonest gap in turns between
two payments, over 342 logs:

| Government | Diplomatic card | Host's commonest gap | Cost ÷ income | Halved |
|---|---|---:|---:|---:|
| Monarchy | none | 10 (354 of 1,719) | 20 | 10 |
| Monarchy | Charismatic Leader | 7 (161 of 267) | 14.3 | 7.1 |
| Communism | none, with Consulate and Chancery | 8 (97 of 271) | 16.7 | 8.3 |
| Fascism | none, with Consulate and Chancery | 8 (43 of 120) | 16.7 | 8.3 |

The other gaps are Envoys from civics, quests and other sources, which the log
does not tell apart. The buildings in the last two rows are inferred from the
gap; Communism and Fascism also show the 14 turns they take without them (37
and 11 cases).

The logs cannot say whether the host doubles the income or halves the cost, as
both give the same Envoys. The engine scales the cost, `Game::influence_threshold`,
which the AI's own forecast of Envoys now reads too.

## What a city's next tile costs in Culture (2026-12-24)

The shipped database gives `CULTURE_COST_FIRST_PLOT` 10,
`CULTURE_COST_LATER_PLOT_MULTIPLIER` 6 and `CULTURE_COST_LATER_PLOT_EXPONENT`
1.3, and leaves how they combine to the game's own code. The engine read them
as `10 + 6 × n^1.3`, at every speed, with `n` counting every tile past the
founding seven. All three readings were wrong.

Measured over 342 logs of live games, all at Online speed. The log says which
tiles a city owns at the start of each turn, so a tile that arrives between
turns came from Culture and one that arrives during a turn was bought. The
Culture the city made between two such arrivals is the price of the second.
Median, for cities that had bought nothing (450 tiles):

| Tiles its Culture had taken | Cases | Measured | `(10 + (6n)^1.3) / 2` | The engine had |
|---:|---:|---:|---:|---:|
| 1 | 253 | 10.3 | 10.1 | 16 |
| 2 | 126 | 17.1 | 17.6 | 24 |
| 3 | 38 | 25.7 | 26.4 | 35 |
| 4 | 15 | 36.2 | 36.1 | 46 |
| 5 | 7 | 46.2 | 46.6 | 58 |
| 6 | 5 | 57.3 | 57.7 | 71 |
| 7 | 3 | 68.3 | 69.4 | 85 |

The first tile costs 5, read off the openings of 281 capitals; the engine
charged 10.

- **Bought tiles do not count.** 154 tiles were taken by cities that had also
  bought some. Their cost is 0.99 of the price with the bought tiles left out
  (quartiles 0.96 and 1.04) and 0.60 of the price with them counted.
- **Free tiles do not count** (2026-12-26). The prices cities paid afterwards, in
  tiles above or below the price that leaves the free ones out:

  | Came free | Readings | Median | It would be, if they counted |
  |---|---:|---:|---:|
  | Russia's five opening tiles, at the first tile priced after them | 573 | -0.1 | +5 |
  | One Wonder's two tiles | 296 | -0.2 | +2 |
  | Two Wonders' four | 69 | -0.3 | +4 |
  | A Lavra's tile, one Great Person used up | 179 | -0.1 | +1 |

  Of the 296 only 4 were nearest +2. Ours counted a Wonder's and a Lavra's, so the
  sixth tile of a city with one Wonder cost 69 Culture where the game asks 46.
- **What is left over carries to the next tile**, and the price is rounded
  down: of the forms tried on the openings, that one explains the most turns.
- **Religious Settlements** made borders 0.89 of the price over 126 tiles,
  against 0.87 for the shipped 15%.

`City::border_tiles_grown` counts the tiles; `game/border_price.rs` has the
price. The live board cannot tell a bought tile from a grown one, so there every
tile counts past the founding seven, Russia's five and two for each Wonder in the
city, and its prices can still be too high.

**A Lavra's tile goes to the city where the Great Person is used up**, one for each
person, Prophets included. In 90 logged games of Russia a city with a whole Lavra
and free land on its border took one in 261 of 282 cases, and one without free land
in 0 of 116. Here only a General or an Admiral stands somewhere; everybody else
acts the moment they are recruited, so ours picks the place: the largest city with
a Lavra that has a tile to take. It used to be the largest of all, and the tile was
lost when that city had no land left.

## Which tile a city's borders take next (2026-12-24)

Two recorded games name every tile a city owns at the start of each turn, for
ten players. 1,350 tiles came alone between two turns, so Culture took them, and
the board of the turn before gives every tile the city could have had instead.
How often the tile it took is the cheapest, or tied for it:

| Price | Cheapest | Tied tiles, by chance |
|---|---:|---:|
| The engine had: 100 a ring, resources worth 105 | 62.3% | 24.5% |
| 200 a ring | 93.5% | 28.1% |
| + water with a Resource is not charged for being water | 94.5% | 28.1% |
| + a free tile beside any Resource counts, bonus ones too | 96.4% | 27.5% |
| + no price for the kind of ground | 97.0% | 24.0% |
| + such neighbours count to the fifth ring | 97.9% | 23.4% |
| + what lies under Ice yields nothing | **98.6%** | 23.4% |

- **A ring is 200:** `PLOT_INFLUENCE_DISTANCE_MULTIPLIER` 100 and
  `PLOT_INFLUENCE_RING_COST` 100 both count, and the engine read one of them. So
  a Resource (105) never outbids a free tile one ring nearer: 453 of 454 cities
  with such a choice finished the ring.
- **A Resource nobody can see yet does not count.** In 96 choices a strategic
  Resource its owner had not revealed lay in the nearest ring; 22 were taken,
  25.6 expected if they are plain ground.
- The `Terrains.InfluenceCost` column makes the fit worse and is left out.

## What an unpaid fuel bill costs (2026-12-24)

A unit that burns Coal, Oil, Aluminum or Uranium fights weaker when its owner
cannot pay for it. The shipped text says only "-N Insufficient Oil resource",
and the database gives the most it can be,
`UNIT_MAX_STR_REDUCTION_INSUFFICIENT_RESOURCES` 20. The engine took 1 for each
unit short.

The host's own combat previews give N. Over 342 logs, 1,068 different readings
in 87 games came from a unit of ours, whose stock, income and bill the log also
gives. The stock read 0 in all of them.

- N is **20 times the unpaid share of the bill, rounded down at each step**: the
  share to a whole percent, that to a 256th, and the Strength to a whole number. 8
  with 4 paid of 7, 11 with 2 of 5, 3 with 4 of 5, 20 with nothing paid. Rounding
  the Strength alone explained 1,003 of the 1,068 (94%); 1 for each unit short
  explains 16.
- The percent was found in the library (2026-12-26). In a second count of 355 bills
  it names 275 and the single rounding 216. Of the 78 where they differ it is right in
  59 and the single rounding in none.
- Three games fit 15 better than 20. RHAI v5 changes the cap to 15
  ([CHEAT_SCALE.md](CHEAT_SCALE.md)).
- 24 of the 65 misses were one game's Uranium, 10 where 4 of 9 gave 11: 5 of 9 is
  55%, and that is 10.

The live board now reads the same penalty for our own units, from a stock of 0
and the host's income (`Game::read_unpaid_fuel`). A rival's bill is not visible.

## What a first meeting shows (2026-12-24, corrected 2026-12-26)

Civilization VI opens a first meeting between two major civilizations with an
offer that depends on where it happened
(`Base/Assets/Gameplay/Data/DiplomacyStatements_FirstMeet.xml`). Over the 28 live
Deity games of December 23 and 24, 109 first meetings have a logged offer:

| Where | Offer | Meetings | A city of theirs known within 2 turns |
|---|---|---:|---:|
| our unit near a city of theirs | visit their city | 59 | 90% |
| neutral ground | exchange capitals | 11 | 91%, the capital in 10 of 10 |
| their unit near a city of ours | they visit ours | 39 | none; the median waits 25 turns |

The rest was a guess here, and `GameCore_XP2.dll` (`9ea2d8`) has it (items 2 and 10
of issue #10766):

| Rule | The game | CIVVIS before |
|---|---|---|
| Who gets an offer | exactly one of the two is a person | every pair, so two computer players learned where both capitals are |
| Measured from | the tile they meet on: the unit or the land that is seen, or the tile a computer player looks from when it sees a person's unit | the closest unit of either side to a city of the other, anywhere on the map |
| Near is | 6 tiles, `DIPLOMACY_FIRST_MEET_HOSPITALITY_DISTANCE` | 8 |
| With both near | the nearer city is visited, the computer player's if they are as near | the observer was the guest |
| Neither near | the capitals are exchanged | the same |
| A person is seen | they have met only if the person sees the place they are seen from, so two people meet when each sees the other | they had met |

On a map without a person nobody is shown anything (`src/game/visibility/first_meeting.rs`,
`strangers.rs`).

Two things are taken, not measured: the ring around a shown city is seen with it, and
the person accepts every offer. Our live seat shows no rival where it lives
(operator, 2026-12-25): it declines to show a guest its own city and to exchange
capitals, so a rival may know less than the engine says, and so may we. A contact the
World Congress makes shows nothing.

## Combat experience by difficulty (2026-12-25)

To separate 40% from 50% after rounding, a local test raised the base award
for a Warrior fighting another Warrior to ten points, removed the extra
point for initiating combat and raised both caps. Only the test games used
those changes. The AI difficulty modifiers were untouched. The first
nonlethal fights paid 11 through 15 XP from Prince through Deity. The
[recorded deltas](fidelity/native-difficulty-xp-2026-12-25.json) include the
control below Prince. In the simulator the base-rules Prince table with
only computer seats still plays without a bonus. A live Prince opponent,
or a controller explicitly matching one, receives the measured 10%.

## Experience: how an award rounds, and where it stops (2026-12-24)

`GlobalParameters` gives the amounts (`EXPERIENCE_COMBAT_RANGED` 1,
`EXPERIENCE_NOT_COMBAT_RANGED` 2, `EXPERIENCE_COMBAT_ATTACKER_BONUS` 1,
`EXPERIENCE_KILL_BONUS` 2, `EXPERIENCE_MAXIMUM_ONE_COMBAT` 8) and leaves the
arithmetic to the game's own code. 342 live games log our units' experience every
turn, with 40,761 turns on which a unit fought once and had no promotion waiting.
The engine paid the logged amount on 47% of them, and pays it on 75% now
(`src/game/experience.rs`). Most of the rest are units trained beside a Barracks or
Lighthouse, whose bonus the log does not record.

| | Live | The engine before |
|---|---|---|
| Rounding | up, the base first and then the product with the bonuses | once, to the nearest |
| Strength compared | the one the attacker used: Ranged Strength for a shot; with what a Corps or an Army adds, and an era's own for a unit afloat (library, 2026-12-26) | melee Strength of the unit's kind on both sides |
| A kill doubles the Strength part | for the attacker | for both sides |
| Surviving a city's shot | 2, whatever the unit's bonuses | 2 with the bonuses |
| Experience past the next promotion | lost: 5,159 of 5,159 stopped exactly on it | kept |
| A scout entering a tribal village | 5, no bonus | nothing |
| A scout revealing a natural wonder | 10, no bonus | nothing |
| A unit that has been upgraded | the next whole number, even when the award is whole | as any other |

The last row is odd and well attested. Of 5,814 fights by upgraded units, 69% to
74% paid exactly one more than the table says, against 5% to 7% for units that
were trained as they are. It is not a percentage: under Oligarchy a base of 4
(4.8) pays both kinds 5, while a base of 5 (6.0) pays a trained unit 6 and an
upgraded one 7. A second or third upgrade adds nothing. That is what a tiny
remainder in the unit's bonus would do before the game rounds up, so the engine
keeps one (`UPGRADE_REMAINDER_PCT`).

Healing was measured over the same games and needed no change: 5, 10, 15 and 20
in enemy, neutral, own and city ground, 20 for ships at home and none elsewhere,
and nothing for a unit that moved. "City ground" is the City Center alone, see "Rest on a
district, growth under occupation, a dominated partner's Gold, and clearings".

**Kabul's +100% joins the other bonuses** (2026-12-26, library `b8ccfc`): with a Barracks
and Kabul a fight pays 1 + 0.25 + 1 times its award. CIVVIS multiplied the two.

**The Free Cities teach little** (`ad5480`). From its first promotion a unit gets 1 for a
fight with one of their units, as with a Barbarian, and 1 before its bonuses for attacking
their city or even taking it. CIVVIS paid 3 and 10, and the full award for a unit.

Not measured: how a rival's difficulty bonus rounds.

## Combat rules taken from their own rows (2026-12-24)

Sixteen places where the engine had a rule narrower or wider than its row:

| Rule | Shipped | The engine had |
|---|---|---|
| Battlecry | `BATTLECRY_OPPONENT_REQUIREMENTS`: melee, ranged and anti-cavalry | no anti-cavalry, which the promotion's text leaves out too |
| Hold the Line | `ANTI_CAVALRY_OPPONENT_REQUIREMENTS`: light, heavy and ranged cavalry, so not the War Cart | no Keshig, and the War Cart |
| Cockpit Armor, Evasive Maneuvers | `OPPONENT_IS_ANTI_AIR_REQUIREMENT`, no side named | in defense only |
| Garrison | in a district, or an improvement with a defense of its own (Fort, Great Wall, Roman Fort, Pa, Alcazar) | districts only |
| Priority Target | `ABILITY_BYPASS_COMBAT_UNIT`: `CLASS_AIRCRAFT`, `CLASS_SNIPER` | two jets and the Spec Ops |
| Air strikes | 3 experience on a district; a kill pays what any kill pays | neither |
| An ally's land | heals like one's own: 15 on land, 20 at sea | 5 and 0 |
| Norway's melee ships | `MELEE_SHIP_HEAL_NEUTRAL`, 10 | 0 |
| Walls of an Encampment | open to Basil's cavalry and Akkad's infantry as a city's are | a Ram only |
| Barbary Corsair | `COASTAL_RAID_ADVANCED_MOVEMENT_COST` 0 | 3 |
| Janissary | `PrereqPopulation` 2: a city of one trains none | trained anywhere |
| Minas Geraes | `AntiAirCombat` 95 | none |
| Polder | `MovementChange` 2 | entered for 1 |
| Oppidum | `PlunderType` none | the Industrial Zone's 25 Science |
| Contamination | `NUKES_3` lets a Legion clean it, for a charge | Builders and Military Engineers |

**Corps and Armies** follow in every game what the live bridge already followed: the
unit that gives the order stays on its plot and takes the better experience, the two
must stand on neighbouring plots, and Health is the average of the two current values,
a half rounded up (473 combines and 453 readbacks of live games, 112 refusals on one
plot). A simulated game used to keep the veteran, move it to the other plot and weigh
Health by the number of units.

Two of these have no row that says so outright. That the War Cart is outside Hold the
Line follows from its tags, and that a Legion with no charge left stays on the board
from its other builds.

Neighborhoods, Mbanzas and Preserves exert no zone of control, though their rows have
`Districts.ZOC` 1 like the City Center's: "Whose zone of control stops a unit", below.

## Coastal Raids, escorts, Corps and nuclear strikes by the game's own functions (2026-12-27)

A visitor who read the game's library sent a list of places where CIVVIS differs. Those
about units were checked in the installed library one by one, and all of them hold. The
library has two versions of many orders, the base game's and Gathering Storm's; the second
is in force, and it is the one named here.

| Rule | The game | The engine had |
|---|---|---|
| A ship's Movement after a Coastal Raid (`fbecd0`) | none; a Barbary Corsair keeps all of it | 3 less; the same for the Corsair |
| What a raid asks for (`add2d8`) | all of the ship's Movement or 3 of it; nothing of a Corsair | the same, but a Corsair some |
| Where the ship is | at sea, not in port | anywhere |
| Who may stand on the tile (`fbf354`) | unarmed units of an enemy's | anybody |
| An enemy's Settler or Builder there | is taken aboard, and the raid plunders nothing | stayed, and the tile was plundered |
| A support unit there; one that can retreat | destroyed; retreats | stayed |
| Nobody's land | what another built there, and a tribal village, which the ship claims | no raid |
| A captured Settler or Builder (`36b514`) | no Movement left that turn | kept what it had |
| Pillaging nobody's land (`fbfae4`) | allowed | refused |
| A pillaged district with a whole building in it | cannot be pillaged further | the building could |
| A nuclear strike's nearest target (`be7d98`, a Silo's `2c9f1c`) | farther off than the blast reaches | any |
| Who a blast may touch (`adc710`) | on every tile, land and units of enemies and of the launcher alone | empty land of anybody |
| Who may join a formation (`b80d10`, `54f828`) | no religious unit, Trader or Spy | all three |
| Who needs Movement for a Corps or an Army (`b819cc`, `b7fbd0`) | the unit that gives the order | both |
| Who repairs an improvement (`fc0880`) | any unit with a build charge left, on its owner's land, that of a city-state it is Suzerain of, or nobody's; the charge stays | a Builder, not on nobody's land |
| Who clears Woods, Rainforest and Marsh (`bd6c74`) | any unit with a build charge, on its owner's land: a Legion, a Toa or a Military Engineer too. A harvest and new Woods are for civilians (`bccd04`, `bd3dc4`) | a Builder |
| Disbanding a levied unit (`b7ec04`) | refused; a wounded one too | allowed |
| A Scout's experience for a village and a natural wonder (`985aa8`, `bee3bc`) | 5 and 10, times what multiplies its experience, rounded down: 10 and 20 with Survey | 5 and 10 |
| A village's experience for a computer player's Scout | none | 5 |

The logs agree where they show it. In 330 games, 401 captured Builders and 66 captured
Settlers had no Movement in the turn they were taken, and 3 Builders had 2. Without
Survey a Scout that met nobody gained 5 or 10. With the card there are only three
readings, all of 10 and none of 5.

A seat plays as a person here when it has none of the computer's difficulty bonuses.

**More than two may go together.** A formation holds one land unit, one support unit, one
civilian and one ship at once (`54f828`), so a Warrior leads a Battering Ram and a Settler
together. A lone unit joins the formation of the one that gives the order, and one that is in
a formation leaves it for another (`b81140`). A civilian and a support unit cannot start one,
but may meet in one. All go as fast as the slowest (`550374`), and when one leaves or dies the
others stay together. CIVVIS linked two. The rule is in `src/game/formations.rs`; 250 games of
ours hold no formation of three, because no order of ours asks for one.

🟡 A civilian and a support unit whose soldier is gone go on together there. Here they part.

**A nuclear strike opens the surprise war by its launch.** Where the strike would change who
is at war, the game asks to confirm a surprise war, and what the confirmation runs is the strike
(`WorldInput.lua:2143`, `CombatManager.IsAttackChangeWarState`; `DeclareWarPopup.lua:94`: "WMDs
and ICBMs, which declare war differently"). CIVVIS refused the strike until the war was
declared. Now it goes ahead against everybody under the blast on whom a surprise war could be
declared, and is refused, with nothing spent, if there is one on whom it could not: a friend, an
ally, a partner in a treaty, somebody not met, Canada. The war is on before the device flies,
so their guns and fighters may shoot it down.

🟡 The list of legal orders still offers only strikes that open no war, so no CIVVIS player
starts one by picking from it, and on the page the war is declared first.

🟡 The game disbands without paying anything, and so does CIVVIS.

## Culture and religion rules taken from their own rows (2026-12-24)

Each of these had a row or a text of its own that the engine read differently.

| rule | shipped | the engine had |
|---|---|---|
| Writing's Eureka, Political Philosophy's Inspiration, city-state quests | `BOOST_TRIGGER_MEET_CIV`, `BOOST_TRIGGER_MEET_X_CITY_STATES`: contact | a city of theirs seen |
| Cross-Cultural Dialogue | `BELIEF_YIELD_PER_FOLLOWER`, 1 Science for 4 | foreign followers only |
| Reliquaries | `ScalingFactor` 300: "triple yield" | four times |
| Relic Tourism against The Enlightenment | all of it is religious | the Reliquaries part escaped |
| Holy Order, Missionary Zeal | `PLAYER_FOUNDED_RELIGION_REQUIREMENTS` | everybody of that faith |
| founding a religion | "Must found a Pantheon first." | no Pantheon needed |
| Evangelize Belief, Launch Inquisition | "Must still have 3 spread charges." | any Apostle |
| the Inquisition card | "Start Inquisition with 1 Apostle charge." | not modelled |
| Condemn Heretic | not a unit of "the Religion that you founded"; one order removes every other on the tile (`fb8098`, 2026-12-26) | any at war; one unit an order |
| Pilgrim | 3 spreads "when moving adjacent to a natural wonder for the first time" | 3 spreads at once |
| Indulgence Vendor | "for the first time" | every conversion |
| score | 5 for each belief; repeats of Future Tech and Future Civic | 10 for any religion; no repeats |
| Sky and Stars | "each Aerodrome building" | the Aerodrome |
| a Cathedral's slot | `GREATWORKSLOT_CATHEDRAL`: religious art only | any art |
| Disrupt Rocketry | "pillaging of the enemy Spaceport district" | also wiped the Production of every project there |
| Steal Tech Boost | "No Tech Boost to steal" | offered with every Eureka already known |
| Flower Power | 50% more Tourism from a concert, see "What a concert pays" | quoted, never paid |
| turning to another technology or civic | "Any research progress on a technology is not lost" (`LOC_META_69_BODY`); every node keeps its own | refused until the node was finished |

`ScalingFactor` is a percentage of the whole. St. Basil's Cathedral has 200 and
its text says "+100%"; every other row was already read that way.

**The Inquisition, live.** In 48 launches of November and December the Apostle
was gone afterwards in all 26 without the Dark Age card. With the card slotted
it paid one charge and stood there with no movement left, except in 3 of 22
where it was gone; those may have dropped the card on the same turn.

**Where it is launched, live.** Our Apostles launch it at the Holy City or one
tile from it, which is where our rule let them. On December 16, 2026 one launched
it from the Holy City's Holy Site two tiles out, and the game took it: an
Inquisitor was bought the same turn. No order was refused for the tile it stood on.
Since 2026-12-27 any tile of its owner's will do, as the library has it.

**Beliefs in the score, live.** In 92 turns that added a belief to our religion
the host's score rose a median 6 after Era Score, technologies and civics are
taken out, against 1 in 12,608 turns that did not.

**Disrupt Rocketry, live.** `docs/CLOCK_MARGIN.md` finds three to four turns
lost for each pillage of a racer's pad: a repair, not a project begun again.

**A Great Work Heist** takes a work the city houses ("Steal
{1_GreatWorkName} from this city"), with its own artist and era. Until
2026-12-25 it took the last of its kind the victim had made, wherever that was.
🟡 Which of several works in one city it takes is not named; ours is the first.

**World Religion's +10** is for religious combat only. The text says "Combat and
Religious", but its one modifier is
`MODIFIER_MAJOR_PLAYERS_ADJUST_UNITS_RELIGIOUS_STRENGTH_BY_RELIGION_TYPE`, so a
Warrior Monk's blow gains nothing from it. 🟡 No live fight shows either.

Who chooses the Holy City is below, under "Where a religion is founded, and how
strongly it starts".

## A blow passes over a peaceful civilian (2026-12-24)

A blow is aimed at a plot. We refused any plot a unit we were at peace with
stood on, for fear the host would pick that unit and start a war. In the live
games of August 24 to October 15, 2026 our blows fell some 200 times on a plot
that a Trader, Builder, Settler or religious unit at peace with us shared with
an enemy soldier. The soldier took every one. No bystander lost a hit point,
and each war that followed was one we or a rival declared for its own reasons.

- A peaceful civilian or religious unit no longer spares an enemy soldier on
  its plot; it still spares the plot when no enemy soldier is there.
- A peaceful soldier on the plot still spares it. We have three such blows on
  record, too few to say whom the host hits.
- A melee winner does not move onto a tile a unit at peace still holds.



## What conquest costs in Grievances (2026-12-24)

| Rule | Shipped | CIVVIS before |
|---|---|---|
| Holding a city taken in war | `GRIEVANCES_POSSESS_CAPITAL_PER_TURN` 3 or `GRIEVANCES_POSSESS_NON_CAPITAL_PER_TURN` 1, one term of the change each turn. Live: a balance of 6 a turn's fading moved by -3 with an original Capital held, and by nothing at 3 | taken off the fading and then added again, so a held Capital could make Grievances grow from the Industrial era on |
| A city that came over by Loyalty or a trade | not occupied: in `civvis-t12-20261222T085007Z` one gained on turn 110 left the fading at the plain 7 | slowed the fading like a captured one |
| A captured city at the end of the war | `WARMONGER_STOP_OCCUPYING_REFUND_PERCENT` -100: "either refunded or doubled at the end of the war depending on whether or not you keep the city", and everybody charged for it gets their own charge again, or back. See "Kept, returned or taken back" below | doubled when kept, never refunded |
| A civilization's last city | twice what a Surprise War charges for that city, with every major that has met the taker; razed, the razing price once. See "When the last city falls" below | 150 with everybody, whatever the city, the casus belli and who was fighting |
| Razing a city-state | 100, twice the 50 of keeping it (`WARMONGER_RAZE_PENALTY_PERCENT` 200) | could not be done at all; it said 140 here until 2026-12-27, from games with RHAI, which asks 280 percent |
| Bringing a civilization back | `FAVOR_FOR_LIBERATE_PLAYER_CITY` 100 and `FAVOR_FOR_REVIVE_PLAYER` 200 (`RazeCity_Expansion2.lua:42`) | 200 in all |
| Geneva | `PLAYER_IS_AT_PEACE_WITH_ALL_MAJORS` | a war with a city-state ended it too |

`City::won_in_war` remembers how the owner came by a city; a treaty does not
clear it.

**What a taken city costs** (2026-12-26). Read in the shipped library (`927c00`), which
the city's menu and the ledger both ask:

| The war between the two | Charged for the city |
|---|---|
| Reconquest | nothing for a city the taker founded, a Formal War's 50 or 150 for any other |
| Liberation | a Formal War's 50, and 150 for razing. Its own row says 600 percent for razing, and is read only while the city is still its founder's, which a taken one no longer is |
| a Defensive Pact, a Suzerain's, an Emergency's | a Formal War's, and nothing for a city the taker founded and keeps |
| every other | its own row, also for a city the taker founded |

In 700 logged games 193 cities were taken from their founders in a war with no other city
changing hands that turn. In 179 of them (93%) the balance moved by exactly 75, 50, 37 or 12
less that share, or twice as much under Public Relations. The average is known to within 1
or 2 only, as we do not see every city, and the same moves dealt out to the cities at
random fit 39%.

CIVVIS let every founder take a city back for nothing, charged nothing for any
city in a Reconquest War and 300 for razing in a Liberation War. The charge falls short
of the full one by the city's share below the average population, in whole numbers. The
average runs over the cities of the civilizations still in the game; ours counted the
city-states' too.

One logged city shows it. We founded Birmingham, lost it to the Free Cities and took it
from the rival it had joined (`civvis-t11-20261213T130646Z`, t165, 5 Citizens): the
balance moved 35 against us, which
is a Surprise War's 75 less 40 for a city of 5 where the average is 11. Arpinum, the
rival's own, had cost 138 five turns before: 75 less 6 for a city of 10, twice, because
Public Relations was in force against the rival.

**Friends and allies feel a quarter of their share** (`SHARE_WAR_GRIEVANCES_DEFENSIVE_PERCENT`
25) when the one who takes or razes a city holds Grievances against its loser, and when
war is declared on somebody who holds Grievances against the declarer (`9190b0`,
`919c18`, `92a4e0`). The game asks one player after the other and books each charge at
once. A friend who comes after the victim in that order therefore finds the victim's own
charge for the war there already, and feels a quarter whatever stood before.

What the other civilizations gained against us on turns we declared a Surprise War on one
that held nothing against us (150 for the victim, a turn's fading of 4 or 5 included):

| Comes | Gained 70 or 32 to 34 (all of an ally's or a friend's share) | 12 to 15 (a quarter of an ally's) | 19 or 20 |
|---|---:|---:|---:|
| before the victim | 4 | 0 | 2 |
| after the victim | 0 | 7 | 2 |

One gain of 96 fits neither. Gains of 5 to 8 came as often before the victim as after it
(12 and 10) and have another cause.

CIVVIS did not read the row, and gave everybody the whole share. The shares are cut to
whole numbers.

**Kept, returned or taken back** (2026-12-27). The city itself remembers what each
civilization was charged for its taking (`city+0x348`): the former owner, and its friends
and allies with their own shares.

- **At the peace a city is ceded or returned**, and nothing else. The deal's peace item puts
  every city occupied between the two into the deal as ceded, whoever makes it (`41d0dc`);
  taking that out puts the city in as returned (`41faec`). A ceded city charges every one of
  them the same again (`919b3c`). On turn 174 of `23T082112Z` a deal ceded four cities:
  their owner went from 546 to 896, the 100, 100, 50 and 100 it had been charged, and an
  ally that was not in the war from 56 to 140, its own 24, 24, 12 and 24. CIVVIS charged the
  friends and allies of that day a share instead. Of 53 counter-offers that ceded towns of
  ours, 39 moved by what the cities had cost. 🟡 Four computer players' offers named no
  town and charged nothing; how they leave it out is not read. A peace that returns
  one is under "What a deal may hold".
- Peaces that we had asked for ourselves moved by *twice* the price in 37 of 49 games: our
  live mod had them enacted twice. An offer sent as PROPOSED is carried out as soon as a
  computer player accepts it (`428350`), and the mod then accepted it again, which it no
  longer does. Five of seven such offers also took twice the Gold they named.
- **The fall of a civilization** cedes all cities still occupied from it (`af0ba0`).
  🟡 Read, not seen.
- **Handing the city over in a deal** takes each one's charge off (`919f58`). The charges
  stay with the city, so a later deal takes them off once more. 🟡 Read, not seen: no
  logged peace returned a city.
- **Lost any other way, nothing comes back.** 7 of 7 peaces after a captured city had been
  retaken left the balance where it was. CIVVIS paid the charge back at the peace.
- **Whose city it was** is asked of the holder before the occupation, not of the one it was
  just taken from (`9190b0`, `377924`). A city its holder takes back in the same war is
  therefore charged to nobody and is not occupied: 56 of 56 in the logs. Three more came
  back to their founder after the Free Cities had had them, so that somebody else was the
  holder, and all three were charged. CIVVIS charged the holder and took the 5 Loyalty of
  an occupied city off it. A city taken from its occupier is charged with its
  holder, and is occupied only if the two are at war (`2c27e4`). 🟡 Read, not seen.

The peace itself is the control: of 626 that ended a war of ours without a captured city,
603 moved the balance by 8 at most.

🟡 Not modelled: `9190b0` would charge the friends and allies of one who takes back a city
that somebody else had founded.

**When the last city falls** (2026-12-27). Read in the library (`91940c` kept, `919c18`
razed) and held against 340 logged games without RHAI, which rewrites these rows
(docs/CHEAT_SCALE.md). The first version of this table was measured with it.

- **A civilization's last city, kept**: every major that has met the taker is charged twice
  (`WARMONGER_FINAL_MAJOR_CITY_MULTIPLIER` 200) what a *Surprise War* charges for the city,
  whatever war it was: two taken in Golden Age Wars, whose own price doubled could not pass
  25, cost 119 and 97. One who had denounced the fallen leader, or was denounced by them, holds
  a fifth less (`WARMONGER_REDUCTION_IF_DENOUNCED`): 146 and 117, 132 and 105, 97 and 77.
- **No discount for being at war with the fallen one.** `WARMONGER_REDUCTION_IF_AT_WAR` 40
  asks for a war with a leader who is still alive, and this one is not. The button's text
  promises it. Rivals at war with the fallen leader paid in full: 118, 145, 97 and 68, the
  last beside 55 for one who had denounced it.
- The first living civilization that signed a Joint War on the fallen one with the taker is
  passed over. 🟡 Read, not seen.
- **Razed**: the razing price of the war's own kind, once and whole, with every major that
  has met the one who did it.
- **A city-state's city**: 50 when kept, with whoever had met the city-state, and 100 when
  razed, with whoever has met the one who razed it. Where a rival held the city afterwards
  we were charged 50 in 121 cases and 100 in 14; where the city was gone, 100 in 22 and
  never 50.
- The last of the Free Cities is nobody's last city: we took it 75 times, and nobody
  charged us for it.

One charge is not explained: 89 beside 119 in `civvis-t12-20261214T132751Z` on turn 174.

**What can be razed** (2026-12-27) is `CanRaze` (`af0d1c`): anything but a major's original
Capital and a city that the taker or an ally founded *or held before the occupation*. The
button says so: "You cannot raze a major civilization's original capital or a city that you
or an ally founded or owned at the start of this war." CIVVIS refused every city a
city-state had founded, and let a player raze a city they had themselves held when the war
began. The CPL's own rule that a second conquered city-state must be razed could not be
followed.

Not modelled: Alexander's and Gorgo's Grievances fade twice as fast
(`TRAIT_SHORT_LIFE_GRIEVANCE_DECAY`, `TRAIT_WITH_SHIELD_GRIEVANCE_DECAY`). The two
rows hang on agendas, which only a computer player has.



## What the World Congress offers (2026-12-24)

`DLC/Expansion2/Scripts/WorldCongress.lua` has a validator for each resolution,
and the live log keeps what each of our ballots offered. All 2,770 ballots of 256
games match the validators. The engine differed in eight lists
(`src/game/congress.rs`):

| Resolution | The game offers | The engine offered |
|---|---|---|
| Military Advisory | seven land classes | ships, aircraft and religious units too |
| Public Works Program | the ten space race and nuclear projects | every project but repairs |
| Urban Development Treaty | fourteen districts, less those of a later era than the world's | every district, at any time |
| World Ideology | the twelve governments with a Wildcard place, in use or not | only those in use |
| Heritage Organization | eight types of Great Work | five, with all art as one |
| Patronage | the classes with somebody left | all nine, so Great Prophets after the last |
| Deforestation Treaty | all three features | those still on the map |
| the six that name a civilization | the voter and those it has met | every civilization |

The Heritage Organization now doubles or ends the Tourism of one type of art, piece
by piece (`src/game/art_museum.rs`).

**The draw.** Two resolutions come up in a session. In 7,481 pairs of sessions, one
right after the other, 1,380 share one resolution and none share both. A free draw
from 8 to 14 candidates would share in about a third.

`RandCalls.csv` shows how (2026-12-25). The game draws three, without putting any
back, from the candidates in the order of their table. The first two sit. If the
last session had the first one, it is dropped and the second and third sit. So a
repeat only ever sits second. This gives both resolutions of all 24 sessions that
could be read, and lists of the logged length (10, 10, 12, 14 and 13 as the eras
pass). With `n` candidates a session repeats one with odds of 2 in `n - 1`, or 1 in
`n` when an era has taken the other out of the pool. The engine had the first odds
right and gave 1 in `n - 1` for the second.

**Special Sessions** stand 17 turns apart at every speed.
`WORLD_CONGRESS_MIN_TIME_BETWEEN_SPECIAL_SESSIONS` is 15, with no row in
`GameSpeed_Durations`. In 1,500 Online games 956 pairs of sessions are exactly 17
turns apart and none are closer. (A resumed run logs its last session once more when
it starts, which looks closer.) The engine scaled the 15, so Online could have one
every 10 turns.

**A Military Emergency is won by taking the city** (`GoalTrigger`
`EMERGENCY_TRIGGER_TAKE_CITY`). The engine asked its members to liberate it, which
is the City-State Emergency's goal, and paid the target when a member kept or razed
the city. Who has to take it, and when that counts, is in "How an Emergency is called
and won", and the other kinds are in "The three other Emergencies".





### How a vote is decided (2026-12-26)

Read in the library (`c28d78`) and held against 4,957 votes of 420 logged games.

**Who says nothing has voted.** A living civilization without a vote has one for option A,
on the first target it could have named. CIVVIS left it out. No log shows one.

**The option with more votes carries** (4,934 of 4,934). Level, it is the one whose best
target has more votes, and level again, the one that the first voter in the order of play
chose. In all 20 such votes of the logs that was the option of player 0: B in 16, A in 4.

**The target with the most votes among those of its option carries.** Of level ones:

1. the one whose voters gave the greater share of their Favor to it,
2. the one that cost more,
3. the one whose voters hold less in all,
4. the first on the list.

So where nobody bought a vote, **the poorest backers win**. In 25 such ties our own seat's
target won all 12 it was in with no Favor, and with some it won 5 (25 to 75 Favor) and lost
3 (32, 61 and 196). What the others held is not in the logs. CIVVIS
took the greatest share of any single voter, for options as for targets, and then the
order of the alphabet.

**For option B the library adds up the voters of option A**, by the targets those named.
It looks like a slip. In all four such ties of the logs the target nobody named under A won,
or the first on the list where that was true of both, so CIVVIS does the same.

Every vote of a session is decided before any Favor is paid back
(`src/game/congress/decision.rs`). 🟡 The order of the list is known for civilizations
alone.

## Promises and refusals (2026-12-24)

`DiplomaticActions_XP2` has four rows a leader can be asked to promise, all with
the same prices: 30 Favor to ask, 25 Grievances for a refusal and 25 for each time
it is done after one. The live log keeps which stand with each rival and the
balance of Grievances: 736 of them in 361 games.

| | The game | The engine had |
|---|---|---|
| What can be asked | not to spy, settle too near, convert cities or dig up Artifacts | attacking city-states in place of Artifacts |
| Asking | 30 Favor, returned on a refusal | free |
| Refusing | 25, each time | 25, 50, 75 |
| Doing it again after refusing | 25 each time, for 30 turns | nothing |
| Not answering | the same as refusing | nothing |
| Breaking a promise | 100, each time | 100, 125, 150 |
| How long either stands | 30 turns at every speed | 20 on Online |
| Settling too near | within 8 hexes (`CITY_MIN_DISTANCE_FOR_INCURSION`) | 9 |
| Spying | a Spy caught or killed | any mission, from its first turn |
| At war with the one who asked | nothing counts | counted |
| A refused demand for Gold | no Grievances | 25, 50, 75 |

A Spy lost in peacetime no longer costs 25 by itself. Of 211 of ours that were
caught 117 drew a request at once, and the 25 came with our refusal. Of 150 that
got away 2 did. A third of the cities we founded within 8 hexes of a rival drew
one (131 of 386), and 1 of 80 at 9 hexes.

**The live seat.** The export calls these `promises_received`, and the mirror took
them for promises the rival had made to us. They are what it asked of us, and our
controller answers every request with a refusal. `src/mirror/rivals.rs` now books
them as such. 🟡 No computer player asks for a promise in CIVVIS yet, so between
them a caught Spy costs nothing. That is a choice for its strategy, not a rule.



## Aid Requests are voted on (2026-12-24)

`EMERGENCY_SEND_AID` and `EMERGENCY_SEND_MILITARY_AID` are requests to the World
Congress. The engine opened one the moment a citizen died or the war began, let every
major compete in it, and ran nothing else beside it.

| Rule | Source | Live |
|---|---|---|
| A Special Session votes on the request; a tie refuses it | `Emergencies_XP2` | 1,828 votes in 1,500 games, 303 refused; every tie among them was refused |
| One session hears every request that waits | | 449 of 3,198 sessions heard two or more, up to seven |
| Those who vote for it take part, nobody else | "If the Discussion passes, you will join the resulting Scored Competition" | 1 to 5 members in 87 requests |
| The one that asks may only vote for it, the target of a hostile request only against | `VotingBlockers` | |
| Nobody votes on a civilization it has not met | `WC_VOTING_BLOCKER_HAVENT_MET_TARGET` | |
| It runs beside the Congress's competition and beside other requests | | in 149 games, 617 recorded boards show one beside a World's Fair and 57 beside another Send Aid |
| A target asks again 30 turns after its last request ended, others when they like | `LockoutTime` 30 | of 44 repeats in 2,400 games the soonest began 32 turns after the last one ended and 52 after it began; 206 for another target after 17 turns |
| One that never began counts from the turn it was asked for | library `c1db98` | after a vote that passed with nobody joining the next comes 31 to 34 turns later |

A Gold gift counts for the request of the civilization it went to, and a finished Send Aid
project for every request its owner takes part in.

**A request waits until somebody calls a Special Session for it**, for 30 Favor
(`FAVOR_COST_FOR_EMERGENCY`; the live menu asks 30 for every kind, aid as well, though
`FAVOR_COST_FOR_REQUEST` is 20). Aid is its target's to ask for. A hostile request is
anybody's who is asked to join, one for each target in a call. The session opens at the end
of the turn, and others may add their requests until then. Calls are blocked from the last
special session's result until 15 turns after it (`WC_PROPOSAL_BLOCKER_CONGRESS_LOCKOUT`).
In 149 earlier live games our own seat left an offer to request aid waiting for tens
of turns. The engine once put every request to a vote for free. 🟡 The AI now calls
what it would vote for and can pay. On a live board the control mod passes only an
enabled, unblocked request for the acting seat's **own** disaster aid at the observed
30 Favor price. It reads the menu on the opening board and checks the offer and
balance again before submitting. A submission does not establish that a vote passed.

**Our live seat votes on no hostile Emergency.** The control mod joins Aid Requests and
the peaceful competitions only. In 435 games there were 714 hostile Emergencies
(Military 279, City-State 188, Religious 161, Nuclear 64, Betrayal 22) and it voted on
none, 44 of them aimed at us. The simulated seat voted for them, and a member is at war
with the target: on 24 Deity maps as Canada, on whom nobody may declare a Surprise War,
12 of its 14 wars began with its own vote. A seat in `Game::congress_host_joiners` now
can request its own disaster aid and votes on aid alone.

**A disaster gives a request for aid only from four losses** (2026-12-25).
`WORLD_CONGRESS_REQUEST_FOR_AID_DAMAGE_MIN` is 4. The files do not say what counts. The live
seat logs the turn its menu first offers the request (`wc_available`), so 44 games of
2026-12-23 and 12-24 say what it had just lost: citizens and pillaged buildings that turn, added
up, from the Medieval Era to the first offer.

| Lost that turn | Offered | Not offered |
|---|---:|---:|
| 4 or more, with a citizen | 12 | 3 |
| Less than 4, with a citizen | 2 | 48 |
| Buildings, but no citizen | 0 | 80 |

Citizens alone do not decide it: three offers came after one citizen and three buildings, and
43 of 46 turns that cost one citizen brought none. Improvements in place of buildings fit worse,
and districts fall with their buildings too often to tell. 🟡 The two offers below four followed
two and three citizens; a citizen born on the same turn hides one that died. The three turns
without an offer (seven, five and four losses) are not explained. Whether units killed count is
unknown: those lost on these turns were nearly all Settlers that founded a city and Builders used
up. The engine asked after any citizen: in 150 simulated Deity games 3.1 requests had passed by
turn 130, against 0.95 in 66 live games. With this rule 1.1 have, on the same maps.

**The Congress's own competitions are voted on in a regular session**, and those who vote
for one take part in it. Live: 2,908 passed, 229 refused. The engine opened one without a
vote, for every major, and always the newest the era had. The recorded sessions of 1,500
games settle what the shipped tables leave to the compiled game:

| World era | Offered |
|---|---|
| Modern | World's Fair |
| Atomic | World Games |
| Information | Climate Accords, World Games |
| Future | Space Station, Climate Accords, World Games |

- **One is free again `LockoutTime` 60 turns after it ends, and those turns do not scale
  with the game speed.** On Online one runs 20 turns, and all 142 repeats of the
  World Games, Climate Accords and Space Station came 80 turns after the first or later.
  158 sessions 60 turns after the World Games held no World Games. The engine waited 40
  turns, scaled for Online.
- **A refused one is free 60 turns after the vote** (41 cases, none sooner).
- **With several free, one is drawn**: World Games 15 times against 12 for the Climate
  Accords, 4 against 2 for the Space Station.
- **Something is offered whenever something is free.** One session of about 3,500 is an
  exception. The engine also asked whether anyone could score in it.

A Religious Emergency waits as well: `LockoutTime` 10 turns after it ends, for the same
target. The soonest repeat after one that passed is 22 turns, after a refused one 17.

## The three other Emergencies (2026-12-24)

CIVVIS had the Military and City-State Emergencies. In 1,500 live games the world
was also asked for a Religious one 549 times, a Nuclear one 119 and a Betrayal one
30. `EmergencyAlliances`, `EmergencyBuffs`, `EmergencyRewards` and
`EmergencyScoreSources` in `Expansion1_Emergencies.xml` describe them:

| | Religious | Nuclear | Betrayal |
|---|---|---|---|
| Called by | another faith taking a Holy City | a nuclear weapon used on a city | a war on a partner of an Alliance that reached level 2 |
| Asked to join | founders of a religion | everyone | everyone, the target's friends and allies too |
| Friends and allies of the target | not asked | not asked | asked |
| Turns (Online) | 30 (20) | 60 (40) | 60 (40) |
| Members must | keep the city off the new faith for more than half the turns | see the target lose its Capital | see the target lose its Capital |
| War, open borders, shared sight | no | yes | yes |
| Meanwhile | nothing | target's units -2 against a member's, +1 Movement in its land | -3, +1 Movement, +2 Production on a route between members |
| Members who scored win | 100 Favor and a Relic | 100 Favor, and -3 for the target's units from then on | the same as Nuclear, in attacks on cities as well |
| The target wins | 200 Favor and 250 pressure in every city within 9 | 200 Favor, and members' Citizens press 1 less on Loyalty | 200 Favor and the row below |

**Whom a Military Emergency is called on.** Anybody. See the next section. Its members
need a city on the continent of the one that fell
(`REQUIRES_EMERGENCY_TARGET_IS_ON_CONTINENT`); the engine asked everybody.

**Score.** An attack on a city of the target is 5 points and a unit killed 5. The
engine gave 1 for any blow and 1 more for a kill, so a member that only scratched a
unit took the reward. A Religious Emergency scores 1 a turn for each religious unit in
the land of the Holy City.

**Unit against unit.** All the running buffs ask for
`REQUIRES_COMBAT_UNIT_VS_UNIT`. The engine also took them off an attack on a
member's city.

**A nuclear strike costs no Grievances of its own.** The engine charged 150 to each
civilization whose land was hit. The live log has 59 strikes by one rival
that halved one of our cities. In 48 of those turns the Grievances between us did not
move, and in the other 11 they moved by anything from -147 to 258.

🟡 `BACKSTAB_EMERGENCY_TARGET_WAR_WEARINESS_REWARD` is +50. Every row that lessens
weariness is negative (Propaganda -25), and Fascism's +20 adds to it, so the target
that holds out tires *faster* at war with a member. The text promises the opposite.
CIVVIS follows the row.



## How an Emergency is called and won (2026-12-26)

The rows say what calls an Emergency and who may join. How many must be there, which city
it is about, when it is called off and when it is won are in the installed game's library
only (`507d9c` asks, `504560` runs once a turn, `50522c` calls it off, `507630` picks the
city, `505ce0` pays). An outside reader of CIVVIS found that these differed.

| Rule | The game | The engine had |
|---|---|---|
| Who must be there to be asked | two who have met the target, for aid as well; one may then join alone | one, met or not |
| How many at once | one of a kind for each target, about whichever city, until its lockout is over | one for each city |
| A Military one while the taker answers for an Emergency of any kind, or takes part in one about the city's owner | none | called |
| A Military one on whom | anybody | the leader in some victory type |
| A City-State one | the city-state's own first city | any city it held |
| A Religious one | whenever another faith takes the Holy City, by pressure too, if its founder still holds it | after a religious unit's spread only |
| On whom | the civilization that founded the new faith | the one that sent the unit |
| A Betrayal one | not for a Protectorate War | any war |
| The city of a Nuclear or Betrayal one | the target's Capital when it begins | when it was asked for |
| Called off before it begins | the city is back with who founded it or who lost it, or destroyed | whenever the target no longer had it |
| Won | the target loses the city, to anybody and for however short a time, or is gone | a member takes it |
| Lost | nobody is left in it, or the time is up | also when the city was destroyed |
| When it ends | at the start of the next turn | at once |
| A Religious one on Online | won after 11 turns off the new faith, counted from the second turn, and lost once too few are left | after 10, from the first |

**"Leading in some victory type".** `REQUIREMENT_PLAYER_IS_WINNING_ANY_VICTORY` (`d59cd8`)
goes through all seven rows of `Victories` and compares each player's progress with the
others'. One row is `VICTORY_DEFAULT`, being the last civilization standing. Its first
requirement counts the teams left and has no progress to give (`c7904c` returns nothing),
so everybody's is 0 of 0. No rival's quotient is then found to be as high as the target's
own, and the target leads. That settles the 45 of 220 live Military Emergencies whose
target led in no lane the log can show.

**In the live log.** Never two of a kind on one target in 759 rows. In 900 games the next
vote of a kind on the same target came 17 turns or more after a refused one, which is the
spacing of Special Sessions, and the aid requests' 30 turns are in "Aid Requests are voted
on". (A resumed run logs its last session again, which looks sooner.) All 22 Religious
ones against our own seat fit: 14 were lost on turn 11, six won on turn 12 and one each on
13 and 14. Eight Military ones against it ran out after 20 turns.

🟡 Whether pressure alone calls a Religious one is read in the library (`32db3c` raises
the event at every change of a city's majority). In 260 games our own Holy City was turned
11 times, all before the log kept the requests.

🟡 What counts toward a request for aid after a disaster is still open.



## Friends and allies share the Grievances of a war only (2026-12-24)

`SHARE_WAR_GRIEVANCES_ALLY` 50 and `SHARE_WAR_GRIEVANCES_DECLARED_FRIENDS` 25 are the
share of an offence that the victim's allies and Declared Friends feel. The engine
applied them to denouncements and to refused and broken promises as well, after the
Civilopedia's "a percentage of those Grievances". The rows are named for wars, and
the only text for a share is the one about a declaration ("one of your friends or
allies").

In 1,500 live games, what every other civilization at peace with us gained in the turn
one of them gained at least 20:

| The turn's event | Readings | A quarter (within 1.5) | A half (within 1.5) |
|---|---:|---:|---:|
| we denounced it | about 2,200 | 5 | 0 |
| any at peace: a denouncement, a promise refused or broken | about 9,500 | 20 | 1 |
| a war: a city taken, razed or ceded | about 900 | 7 | 11 |

Now a denouncement and a promise are between the two. A declaration, a captured or
razed city and a cession at peace are shared as before.

## Who a nuclear strike kills, and what fallout stops (2026-12-24)

**Citizens.** The engine halved a city whose center was in the blast and spared every
other. The Civilopedia (`NUKES_2`) says "Citizens "working" the affected tiles are
eliminated". Since 2026-12-23 the live board carries each contaminated plot, and eight
strikes on our cities since then show who died. Each citizen counts once, on its tile
or in its specialist's district:

| City | Citizens before and after | Lost | At work in the blast |
|---|---:|---:|---:|
| Helsingborg | 4, 2 | 2 | 2 |
| Pella | 13, 10 | 3 | 4 |
| Methone | 9, 4 | 5 | 5 |
| Pydna | 9, 5 | 4 | 5 |
| Alexandroupoli | 8, 7 | 1 | 1 |
| Alexandria by the Latmus | 8, 2 | 6 | 6 |
| Methone again | 4, 3 | 1 | 1 |
| Amphipolis | 1, 1 | 0 | 0 |

Six agree and two are one short, which a citizen grown on the same turn explains. Half
was right for two of the seven that lost anybody. `Game::detonate` counts
them before the first tile is hit, in every city whose land is in the blast. A city
whose every citizen works there loses **none**: the game takes the loss in one piece, and
its function for that (`2f6498`) does nothing where fewer than 1 would be left. Until
2026-12-26 CIVVIS left one.

**Work.** `CITY_CENTER_TRAIN_WHEN_CONTAMINATED` is 0, and `NUKES_3` says "Production
cannot be applied to anything in tiles containing contamination". Here only repairs of
walls and of the center waited. Five live games list the menus of our cities, 132 of
them with a contaminated center:

| On the menu | Center contaminated | Center clean |
|---|---:|---:|
| Builder | 123 | yes |
| any other unit | 0 | yes |
| a City Center building | 0 | 221 |
| Repair Outer Defenses, or the center's own repair | 0 | 41 |
| a Wonder | 72 | 82 |
| a building or project of a clean district | 54 | 141 |

No building or project of a contaminated district was offered (0 of 195), and no new
district had a contaminated plot (0 of 543). Of the units offered for Gold with the
center contaminated, all 34 were Builders. `Game::contamination_stops` holds this for
Production, purchases and sites. A city drops the work a strike or an accident stops
and keeps what was paid into it, as the live cities did.

Read off texts alone: a contaminated Aerodrome trains no aircraft
(`LOC_UNIT_TRAIN_REQUIRED_DISTRICT_CONTAMINATED`), and Wonders are kept off
contaminated plots.

## Plundered Trade Routes (2026-12-24)

`src/game/trade_routes/plunder.rs`, `src/ai/trade_raids.rs`. A Trader left the
board when its route began and came back when it ended, so no war or raider ever
touched one: CIVVIS had no order for `UNITCOMMAND_PLUNDER_TRADE_ROUTE`. In 330
logged Online games 5,153 of our routes were followed from turn to turn, and 1,044
of them ended with the Trader taken.

| Rule | Shipped | Live games |
|---|---|---|
| A Trader walks one tile a turn, out and home again | - | 96,310 of 96,388 steps between two turns |
| The route ends at home, after the first whole trips past the minimum of the era it ends in | `TRADE_ROUTE_TURN_DURATION_BASE` 20, `Eras_XP2.TradeRouteMinimumEndTurnChange` | 2,949 of 3,109 finished routes last whole trips, 2,918 of them just as many as the era's minimum asks |
| The trip is the tiles it walks, not the distance | - | 980 of those 2,949 walked further than the line |
| An enemy combat unit on its tile plunders it: the route ends and the Trader is lost | the command's text, "plundered your Trader unit" | a raider stood where the Trader was in 644 of the 1,026 losses with an enemy in sight |
| One order takes every Trader on the tile | - | 113 of 121 that shared a tile with one taken went with it |
| Barbarians do it too | - | 98 losses had a Barbarian on or beside the tile |
| It pays 5 for each point of the route's Gold and 10 for each point of its other yields, 50 at the least | none, it is in the program | exact in 44 of 461 turns, for 50 up to 240 Gold; a flat 50 or 75 fits 19. The other turns also hold what the raider bought or sold |
| Total War +50% | `TOTAL_WAR_PLUNDER_BONUS` 50 | 13 of those 44 are half as much again (75, 90, 105, 165), every one to a rival with The Scorched Earth |
| Francis Drake +50%, Ching Shih +60%, Elizabeth +100%, for naval units | `ABILITY_*_PLUNDER_BONUS` | none logged |
| Safe: a Golden Age with Reform the Coinage; at sea under Mogadishu's Suzerain; within 4 tiles of the owner's Bireme at sea or Mandekalu Cavalry on land | `ADJUST_TRADE_ROUTE_PLUNDER_IMMUNITY` rows | none logged |

The logs are all Online. The shipped library (`b5a668`) has the other speeds: a point of
Gold pays half of `TRADE_ROUTE_TURN_DURATION_BASE` 20 at the game's speed, in whole
numbers (6 on Quick, 10 on Standard, 15 on Epic and 30 on Marathon), a point of another
yield twice that (`GOLD_EQUIVALENT_OTHER_YIELDS`), and the least is 50 Gold **at every
speed**. Until 2026-12-26 CIVVIS scaled the least too, to 100 on Standard. The order
also ends the raider's turn (`b86498` sets its movement to 0).

Gilgamesh's `TRAIT_ADJUST_JOINTWAR_PLUNDER`, which shares pillage with an ally, is in
"What Poundmaker, Qin, Jadwiga and Gilgamesh were never given".
On a board that mirrors a live game the host moves the Traders and the order is not
offered yet.


## A route to an enemy ends (2026-12-24)

In 40 logged games 97 of our Trade Routes had a goal that turned hostile, 91 in a
civilization and 6 in a city-state that followed its Suzerain. All 97 were gone in
the first state that showed the war, with the Trader alive in the city it started
from, and none of 26,506 sightings of a route had an enemy at its end.
`Game::recall_routes_to_enemies` does it for the city-states when a player's turn
ends; before, their routes ran on through the war.

A levied unit stays on its tile, even when its city-state has a Builder there
(`civvis-t12-20261224T205307Z`, turn 153), so `audit` no longer reports the two.


## Every volcano by its own rows (2026-12-25)

Vesuvius, Kilimanjaro and Eyjafjallajokull have rows of their own in
`RandomEvent_Damages` and `RandomEvent_Yields`. The engine read their frequencies
and then let them erupt like any other volcano, and no eruption left Science or
Culture.

| worst eruption of | citizens and civilians killed | units, garrison and walls lose | Food | Production | Science | Culture |
|---|---|---|---|---|---|---|
| an ordinary volcano | 35% | 60 to 80 | 75% | 35% | 15% | 0 |
| Eyjafjallajokull | 40% | 60 to 80 | 75% | 35% | 15% | 0 |
| Kilimanjaro | 20% | 40 to 60 | 50% | 35% | 15% | 0 |
| Vesuvius | 100% | 70 to 90 | 25% | 25% | 25% | 50% |

What the ground beside each gained in 330 logged games, on unimproved plots of
which nothing else changed that turn:

| beside | enriched | Production for each Food | Science for each Food | Culture |
|---|---|---|---|---|
| an ordinary volcano | 1,765 | 0.51 (rows, at Moderate: 0.46) | 0.14 (0.13) | 9 |
| Eyjafjallajokull | 101 | 0.35 (0.48) | 0.29 (0.20) | none |
| Kilimanjaro | 66 | 0.51 (0.58) | 0.20 (0.12) | none |
| Vesuvius | 103 | 1.33 (1.00) | 1.90 (1.00) | 74 |

Vesuvius' Food is lower than its row on so few plots; the others agree.

**The second ring.** On Heavy and Hyperreal (`RealismSettings.ExtraRange`) the
engine let every eruption do its full damage two tiles out and leave soil there.
Only the worst eruption of each volcano has `ExtraRangePercentage`: 30% for an
ordinary volcano, 40% for Eyjafjallajokull and 50% for the other two, in place of
each kind of damage's own chance. 🟡 Nothing says whether that ring gains soil: the
texts speak of "adjacent" tiles, so here it does not. No log has such a game.

**What an eruption reaches** (2026-12-26). Beside a volcano the library (`f90d50`,
`f915cc`) strikes and enriches bare ground, what a Builder can clear
(`Features.Removable`: Woods, Rainforest, Marsh) and Volcanic Soil. It takes a Bonus
resource off such a tile, every time. Water is struck and not enriched. Anything else
that lies there is left alone. We buried Floodplains and oases, enriched and struck
fissures, struck Floodplains, passed over water and kept the resources. In 1,200
logged games, on the turns an eruption laid soil:

| beside the volcano | logged |
|---|---|
| Bonus resource on bare ground, Woods, Rainforest or Marsh | gone, 235 of 235 |
| Bonus resource on water | gone, 7 of 7 |
| Bonus resource on Floodplains | kept, 10 of 10 |
| Luxury, strategic resource, Artifact, on any ground | kept, 439 of 439 |
| Floodplains | still there, 95 of 95, and their improvements whole, 19 of 19 |
| Geothermal Fissure | still there, 34 of 34 |
| improvement on water | pillaged or gone, 5 of 5 |
| improvement whose Bonus resource goes | left standing, pillaged, 52 times; destroyed with it 29 times |

Liang's Reinforced Materials keep the damage out and let the soil and the fertility
in, from a storm too: the library asks for them inside each kind of damage. The
second ring (above, Heavy and Hyperreal only) is every passable tile, whatever lies
on it.

**A later start.** `StartEras_XP2` opens a game with 4, 6, 10 or 14 Diplomatic
Victory points from the Industrial era on. Nobody had them here.

## What a strike ruins, and the way back (2026-12-24)

`src/game/nuclear_blast.rs`. A detonation pillaged the districts and buildings in
its blast and passed over the Wonders and the Palace, so only a mirrored board ever
held a ruined one, and nothing could repair it. Read off 330 logged games, in which
our City Centers were ruined 311 times:

| Rule | Live games |
|---|---|
| Everything in the blast is ruined and nothing outside it, Wonders like districts | one circle of radius 1 or 2 parts the two exactly in 280 of the 285 strikes on cities with a district or Wonder. In 172 of them it has to lie off the center, so a ring round the center looks half spared |
| The Palace is ruined with its City Center | 58 of 58 capitals |
| A ruined Wonder is repaired at its full price | 90 for the Great Bath, 200 for the Colosseum, 725 for the Hermitage on Online: half of `Buildings.Cost`, as Online asks for any Wonder, for all 28 seen |
| The repair is on the menu when the district the Wonder had to be built beside (`AdjacentDistrict`) stands there whole, and so does the building it needed (`BuildingPrereqs`) | all 4,637 readings: offered on 3,430, left out on 1,207 |
| Contamination does not keep it off the menu | offered from the turn of the strike |

The Eiffel Tower and St. Basil's wait for the City Center itself. A Wonder that asks
for no neighbour never waits.

**The City Center's own buildings are pillaged with it** (2026-12-25). In 314
strikes on our City Centers 1,296 of the 1,301 buildings there were pillaged that
turn, the other five one each of the Granaries, Monuments, Sewers, Walls and
Medieval Walls. The engine pillaged the Palace alone. Nothing else
does it to a city that stays ours, in 272,557 city-turns; storms and floods pass
the City Center by, as they do here.

Pillaged Walls keep their room for Outer Defenses. `REPAIR_OUTER_DEFENSES` was
offered and filled the pool while the Walls themselves stayed pillaged (four
cities, 2026-12-24).

**A ruined Palace stays ruined.** Its repair was on the menu in none of 1,242
readings. One city, Pella, did repair its City Center: from the next turn it was
offered its Monument, Granary, Walls and Water Mill and not its Palace, which was
still in ruins four turns later, when the next device fell. 🟡 That is one city; no
other lived to repair its center. A Palace that moves to another city stands whole.

🟡 No city ordered a Wonder's repair, so whether contaminated ground takes the
Production (`NUKES_3` says "Production cannot be applied to anything in tiles
containing contamination") is not known. CIVVIS follows the menu.

The controllers weigh the repair as they would the Wonder itself, for it costs the
same. It is not one of the cheap repairs that go before everything else.

The shipped panel orders the repair with no plot, because the city "already has the
building" (`BuildBuilding` in `ProductionPanel.lua`). The control mod looked for
ground instead and would have refused its own order; it asks the city first now.

## Two incomes that are the player's (2026-12-25)

The library adds a civilization's Science, Culture, Gold and Faith up from its cities and
then from a list of its own: beliefs, Envoys, tributaries, Delegations, alliances
(`a391dc`, `8ddeb4`, `9fda90`). Two of ours were off.

**Gold for each Envoy** (Merchant Confederation, a City-State Emergency's prize) counts
every Envoy that counts in the city-state (`9a8714`): Amani's two and Puppeteer's doubling
with those sent. CIVVIS counted those sent. In 420 logged games the card went in or out
three times with Amani established in a city-state. Gold a turn moved by 57.0 for 57
Envoys and by 10 for 10, her two among them both times; the third time four other Gold a
turn moved with it.

**The Faith of a Religious Alliance at Level 3**, 1 for each citizen who follows the
religion the ally founded, is paid to the player (`925d04`). CIVVIS paid it into the city,
where Amenities and a rival's handicap took their percentages of it. None of the 420
games had a Religious Alliance to measure.

## An Alliance is a Defensive Pact (2026-12-24)

`LOC_DIPLOACTION_ALLIANCE_DESCRIPTION`: "Allies may not go to war, automatically have
Open Borders, automatically form a Defensive Pact". Gathering Storm deletes the pact
that could be signed on its own (`DIPLOACTION_DEFENSIVE_PACT`). We had it the other way
round: an Alliance did nothing when an ally was struck, and a separate pact, open from
Mobilization, did.

48 of 330 logged games held an Alliance of ours, for 1,400 turns:

| What happened | Our ally and we |
|---|---|
| Somebody declared war on one of us (15) | both at war with them, on the same reading 13 times and on the next one twice |
| We declared war ourselves (2) | the ally stayed out |
| Our ally came to be at war with a friend of ours (5) | we stayed out, and stayed friends |
| Our ally came to be at war with somebody else (10) | we stayed out. The log does not name who declared; our Grievances with them did not move in 7, so the ally had not been struck |

So `Game::pact_allies` (`src/game/actions/diplomacy.rs`) answers a declaration with the
allies of the side that is struck. It is one hop, as the Civilopedia's example with
Gilgamesh and Peter has it: an ally's allies stay out, and so do the attacker's. A peace
treaty or a Declaration of Friendship with the attacker keeps an ally out, and an
Emergency calls nobody ("Emergencies do not trigger Defensive Pacts, either"). The order
for a separate pact is always refused; its name stays, because saved games hold every
order given.

**An Alliance needs a declared friend** (`DiplomaticStateActions` has it in
`DIPLO_STATE_DECLARED_FRIEND` alone): all 78 of ours were signed by one, 3 of them on the
turn of the friendship itself. One offer may still ask for both.

**The third level of a Research Alliance** pays "when you
or your ally are researching a tech that the other has completed, or are researching the
same tech" (`LOC_ALLIANCE_LV3_RESEARCH_EFFECT_1`); we paid it always. What it pays is
under "What a Research Alliance pays" below.

The controllers do not yet count the allies who would answer when they choose a war.





## Delegations, visibility, Envoys in a Suzerain's war, and a trade ban (2026-12-24)

| Rule | Shipped | CIVVIS before |
|---|---|---|
| Delegation after Diplomatic Service | `DiplomaticActions.InitiatorObsoleteCivic`: ended, and none can be sent | stayed, and could be sent |
| Delegation or Embassy after a denouncement | `DiplomaticStateActions` has neither under Denounced | could be sent |
| Most Diplomatic Visibility | `Visibilities`: None and four levels above it | no limit |
| Alliance and Listening Post | "These two actions do not add separate Diplomatic Visibility levels" | added up |
| Several Listening Posts on one rival | the best one counts | added up |
| Envoys to a city-state its Suzerain brought into a war against us | allowed: "as long as you were not the aggressor" (`LOC_CITY_STATES_DIPLO_WAR`) | refused |
| Trade Policy, outcome B | `INTERNATIONAL_MAJOR_TRADE_ROUTES_DISABLED`: `InternationalMajors` 1, `InternationalMinors` 0, `Domestic` 0 | also ended and refused routes with city-states |

A level is worth 3 Combat Strength, 6 to Mongolia, so an ally with a spy in every
city fought far above what the game allows.

**Live**, 330 games:

- Our Delegations ended 336 times on the reading that first showed our
  Diplomatic Service, and a rival's 219 times on the one that showed theirs. The
  other 177 ended in a war, all but one. None of the 822 sent came after the
  sender's Diplomatic Service, no Embassy came before it, and none of either went
  to a rival whose state read Denounced.
- None of 101,079 readings of our visibility on a rival is above 4. With a
  mission, a Trade Route, Printing and two to four Listening Posts, all 112 stand
  at 4. With a Trade Route and two posts, all 18 stand at 2. Without a post, our
  sum gives 93,043 of 95,735 exactly and is never too high; the rest stand one
  level above what the script counted, which left out Great People and
  leaders. No reading has a post in an ally's city, so that rule rests on the
  Civilopedia's sentence.
- All 19,783 readings of a city-state at war with us through its Suzerain let us
  send Envoys. All 24 of one we had declared war on did not.
- In 900 games, none of 341,265 readings of a city-state whose Suzerain we were has
  it at war with us. So whoever frees a conquered city-state is at peace with it,
  also after a war of their own on it: `Game::give_city_back` (2026-12-28).
- The World Congress banned our trade 34 times. In the 658 readings from the 20
  turns after each ban we never had a route to a rival, and in 196 of them we had
  one to a city-state. In the 10 turns before, 79 of 325 had one to a rival.

The mission tooltips named the Online prices at every speed. They read the game's
own now (`mission_gold`).





## Giving a captured city back (2026-12-24)

| Rule | Shipped | CIVVIS before |
|---|---|---|
| Whom it can go back to | the founder, and the owner before the occupation when that is somebody else (`RazeCity_Expansion2.lua:45` and `:54`) | the founder only |
| Favor for bringing a civilization back | `FAVOR_FOR_REVIVE_PLAYER` 200, once for each civilization (`GetHasRevivedPlayer`, `:41`) | every time |
| Loyalty afterwards | "This city will be immune to Loyalty pressure from your cities and governors" (`LOC_RAZE_CITY_LIBERATE_EXPLANATION`) | the liberator pressed on it like anybody else |
| Grievances against the liberator | `WARMONGER_LIBERATE_POINTS` 32 | up to 50 by population, 50 for a city-state |

**Live and in the library** (`919810`, 2026-12-27). Every other major that has met the
liberator holds 32 less against it, down to nothing, for any city: a major's or a
city-state's, taken from a rival or from the Free Cities. Seen in games without RHAI:

- Chuncheon, which we gave back in `civvis-t12-20261215T073116Z` on turn 168: 322 to 290
  with its last holder, at war with us, and 286 to 252 with its owner, whose Grievances
  also fade by 2 a turn. It paid 100 Favor.
- A city-state freed by a rival on turn 235: what we held against them went from 124 to 90,
  32 and a turn's 2.

This section said 96 for a city-state until then. All its cases (710 to 614, 704 to 608,
563 to 467, 138 to 42) came from games with RHAI, which sets the row to 96. It also said
that a city out of the Free Cities relieves nothing. The 138 was one such city, and the
library asks nothing about the last holder.

No log shows a major brought back, a major's original Capital freed, or how long the
Loyalty rule lasts: here it holds until the city changes hands again. Eleanor's
Great Works still count.

The AI does not use the second choice. The control mod can order it
(`LIBERATE_PREVIOUS_OWNER`), but the live board does not offer it yet, because the
log does not say who held a city before.





## Paradrops and airlifts (2026-12-25)

The Spec Ops could not paradrop at all, and an airlift ran only from the tile of one
Aerodrome to the tile of another. Both rules now live in `src/game/airborne.rs`.

| Rule | Shipped | Before |
|---|---|---|
| Paradrop | `ABILITY_PARADROP` on `CLASS_PARADROP`, the Spec Ops alone | missing |
| Range | `PARADROP_SHORT_RANGE` 7; `PARADROP_LONG_RANGE` 12 on or beside an airfield | |
| Where it starts | own land, a Suzerain's city-state, an ally's land, or on or beside an own airfield | |
| What it needs | all its movement, and no enemy zone of control over the tile | |
| Where it lands | land in sight that the unit may enter, with no foreign unit, city or Encampment on it and its own place in the stack free | |
| After it | no movement left; a unit in a formation leaves it | |
| Airlift, where it starts | on or beside an Aerodrome with an Airport, or an own Airstrip | on the Aerodrome only |
| Airlift, where it lands | any free tile on or beside another such field | on the Aerodrome only |

Range and refusals are in the shipped texts and `GlobalParameters`:
`LOC_UNITCOMMAND_PARADROP_FAILURE_REQUIRES_FULL_MOVEMENT`, `_IN_ZOC` and
`_FRIENDLY_TERRITORY` ("Must be in friendly territory or adjacent to a Airstrip or
Aerodrome."). The rest is read from the game's own library in the Steam install, which
is older than the last patch, so take it with medium confidence. An airlift needs only
some movement left, as before, and no zone of control stops it. It takes no Trader and
no Great Person (`b7c3cc`, 2026-12-26).

- 🟡 The text promises the 12 tiles for an Aerodrome or an Airstrip. The library asks for
  any own district with room for aircraft, and `Districts.AirSlots` gives the City Center
  one, so a drop from a city or beside it reaches 12 here as well. The logs do not settle
  it. Two logged Spec Ops with 4 movement ended 8 tiles away, both from beside a City
  Center with no Aerodrome near: by the roads we know of, one could have walked it for
  exactly 4 and the other needed 5.5.
- 🟡 An embarked Spec Ops does not drop here. Nothing shipped says either way.
- No computer player uses either yet, and the live bridge has no verb for them.

## The Giant Death Robot jumps (2026-12-26)

Cybernetics gives the Robot Enhanced Mobility: "+3 Movement. Can perform a Jump action to
cross over mountain terrain." We had the movement and not the jump. It is an order of its
own now, `Action::Jump` in `src/game/airborne.rs`.

| Rule | Shipped | Before |
|---|---|---|
| Who | `PROMOTION_GDR_BONUS_MOVEMENT`, `GDR_JUMP_ABILITY` | nobody |
| Range | `Range` 5, counted straight across whatever lies between | |
| What it needs | all its movement, and no enemy zone of control over the tile | |
| Where it lands | a tile in sight that the Robot may enter, with no foreign unit, city or Encampment on it and its own place in the stack free | |
| After it | no movement left | |

The name, the text and the range are in the shipped files. The rest is read from the game's
own library in the Steam install, which is older than the last patch, so take it with medium
confidence 🟡: `Jump::CanStart` asks for less than the paradrop's test. It has no word on
whose land the jump starts from, asks for no mountain between, and does not refuse water,
which a Robot wades through.

It matters where no soldier gets in. Of 100 worlds played on until one civilization owned
every city, two came down to a city shut in by mountains and cliffs, one of them with an
Encampment in its only pass. It was bombed to its last health every turn for hundreds of
turns. Computer players jump there and only there. The live bridge has no verb for it.

## A city starts afresh with each owner (2026-12-26)

The game makes a new city, with a new id, for whoever takes one over. The hand-over in the
installed library (`0x320840`) destroys the old one and copies its people, religion, land,
districts, buildings and their damage. What the last owner had saved up in it is not on that
list, nor are modifiers fixed to the old city or its districts. Read off the first turns of cities that came to our seat, by
war, by Loyalty or in a deal:

| What | Live | CIVVIS before |
|---|---|---|
| Food box | empty: 83 of 90 cities showed no more than a turn or so of surplus at first sight; the other 7 were nearly full, as a city is that has just starved a citizen away | kept |
| work begun | none: of 66 cities no menu showed progress on anything but the build its new owner had just begun, and repairs at the usual quarter of the price | kept, except on districts; what was at the head of the queue went into the new owner's first build |
| price of the next tile | as for a city whose Culture has taken none: 92 cities that came with 17 tiles or so were 0.0 tiles off that price at the median, -0.3 to 1.0 from the 10th to the 90th percentile | the tiles taken before still counted |
| Housing and Amenities from Great People | none: 508 of 508 cities, where 65 of 7,097 of our own had some | kept, like all else a Great Person had left there |

The city keeps its land, people and buildings; the next section has the rest. Cities of
rivals show none of the three, so a city that rebels or that a rival takes is assumed to do
the same 🟡, and strategic resources paid into an unfinished unit are assumed lost 🟡. A
board read from a live game does not say how many tiles a city has taken since it came, so
one that somebody else founded counts none there, and a city of ours lost and taken back is
still thought to have what our Great People left 🟡.

**The space race.** One handler attaches the effects of every finished project to the city that
finished it (`d9ae20`), so the light year a turn of the launch, of a Lagrange station and of a
Terrestrial one is gone with that city, and its new owner gets none. #11229 saw it for the
launch in `rhai5-ffa-20261227T061532Z` (1 a turn, then 0 from the turn after the city fell).
CIVVIS kept the Lagrange stations' for good, and gave the other two back to whoever retook the
city. 🟡 No log shows a Lagrange station's city falling, nor a launch city retaken: both rest
on the code.

**BBG: the Spaceport carries the ship after launch too.** Since 2025-07-07
`xp2__gathering_storm.sql` puts `BBG_CITY_HAS_DISTRICT_SPACEPORT` on the light year of the
launch and of each Lagrange station, and the same with Power on that of each Terrestrial
station. A pillaged one does not count. In `rhai5-ffa-20261231T135110Z` the Spaceports of
Scotland (turn 157) and Rome (turn 163) were pillaged in cities both still held, and their
ships stood still from those turns on, at 1 and 6 of 25 light-years. CIVVIS flew on
(`Game::pad_counts`). 🟡 No log shows a repaired pad under a waiting ship: that it flies on
rests on the requirement being asked every turn.

## What a city keeps when it changes hands (2026-12-25)

Read off the frame each city first appears in as ours, 158 of them in 330 logged
games: 110 that joined and 48 taken in war.

| What | Live | CIVVIS before |
|---|---|---|
| Walls of a city that joins | 36 of the 70 that Loyalty brought had theirs, three with a Castle and a Star Fort | gone at every change of owner |
| Walls of a conquered city | none, 48 of 48 (`CaptureRemovesCityDefenses`) | the same |
| a district its new owner cannot build yet | stays, 8 of 8: Neighborhoods, a Harbor, a Holy Site, an Industrial Zone | removed, with its buildings |
| an improvement its new owner cannot build yet | stays, 14 of 15 | removed |
| another civilization's unique improvement | stays, 60 of 60 | removed |
| City Center buildings of a conquered city | pillaged, 27 of 27 | the same |
| Encampment buildings of a conquered city | whole, 11 of 11 | the same |

Two districts have `CaptureRemovesDistrict`: the Government Plaza and the
Diplomatic Quarter. No log shows either change hands, and the engine takes them out
of a city that joins as well 🟡.

**The damage the Walls had** depends on whether the new owner has Steel. The last
reading before the change against the first one after it:

| | the new owner has no Steel | has Steel |
|---|---|---|
| a city that rebels (71 with Walls) | whole, all 18 that were damaged | the same damage, all 17 |
| a city that joins | whole, all 11 | the same damage, 10 of 11; the other one took more that turn |
| a conquered city | no Walls | the same damage or a little more, 23 of 26 |

So Walls that were down, 100 of 100, are at 300 of 400 for a conqueror with Steel,
and a city that never had any stands at 400. The engine left a conqueror 100, and
nothing when the loser had Steel too. The last three of the 26 read as undamaged,
and nothing in the log says why 🟡. An Encampment follows the same rule: 7 of 100
became 7 of 400, and a pillaged one that had lost 288 of 400 still had. The city's
own hit points stay as they were, except in a conquest.

**A Free City keeps the Urban Defenses of whoever lost it.** The Free Cities inherit no
technology, so the game notes for each city what its owner had as it turned free (`5600b8`
writes it, `2c1490` reads it before the Walls that stand). Of the cities that went from
us to the Free Cities without a rival in between, in 420 logged games:

| The owner had | Outer defenses as a Free City |
|---|---|
| Steel (24) | 400, all 24, five of them without any Walls |
| no Steel (67) | those of the Walls it had, 66; one without Walls stood at 100, and Free Cities do build Walls |

CIVVIS asked whether the Free Cities themselves had Steel, so every such city fell back
to its old Walls and a Battering Ram worked on it again. Who takes the city in goes by
their own Steel, as before.

**A Free City raises its own army.** (2026-12-26) The same note holds what the city could
train and build under the owner it lost, whether or not the resource for it was in stock.

| When | What rises within 3 tiles, on free land without a district |
|---|---|
| it breaks away | 2 of the best melee unit it could train |
| every fifth turn after (`560794`) | 1 more: the best melee, ranged or light cavalry unit, each as likely |
| the same, with a pillaged improvement within 3 tiles, no dangerous enemy within 5 and no Builder of its own | a Builder instead |
| six of them stand, Builders and those on a raid aside | none, until one falls |
| it joins anybody or is taken (`5605e4`) | all of them are gone, wherever they are |

"Best" is the most Combat Strength, so the Field Cannon goes before the Ranger, and a
civilization's own unit counts as the one it replaces. With nothing in production, the
city repairs its districts, then its buildings, then builds the next Walls its last owner
could have built. All else it makes is the computer player's choice, from what the Free
Cities have learned themselves.

Measured on the newest 420 logged games without a mod that changes the rules, 167 of
which show a unit of theirs:

- Of 294 units seen the turn a city broke away, 264 stood one to three tiles from it and
  23 inside it.
- With one revolt in the game, new units were first seen 4 turns after it (28), 5 (13)
  and 9 (14), more than on any other turn.
- Slingers and Warriors came beside Musketmen and Infantry, 29 of those Slingers after turn
  140: the Free Cities did not know Archery.
- In 32 of 592 spells as a Free City the outer defenses rose, 100 at a time.
- In 117 of 127 cases the last units known of were gone with the last city known of. In most
  of the rest a Slinger, a Warrior, a Catapult or a Builder stayed, for up to 34 turns. So
  what a Free City trained itself outlives it.

CIVVIS handed the Free Cities every technology and civic of whoever lost a city, placed
two melee units (the first in the city, if nobody was there), and raised no more: they
trained modern armies with the city's Production. When a city joined somebody, only the
units inside it went, and with the last city every unit they had.

**A Free City strikes back, and its soldiers know their city.** (2026-12-28) A visitor listed
these (#12155). The addresses are the Windows library's.

| Rule | In the game |
|---|---|
| Whoever first attacks a Free City or its Encampment, or pillages an improvement, a building or a district on its land, is raided in turn | `Free Cities Raid`, started by `19aa00`, `19a420`, `19a640` and `19a190` |
| Once for each city that breaks away, whatever comes of it | the player struck is noted and never cleared |
| The raid goes to the first city of whoever did it, and a player without a city is spared | `TARGET_ENEMY_COMBAT_DISTRICT` with that target |
| A raid from the sea calls for none | the game asks whose unit stands on the pillaged tile |
| 2 to 6 soldiers, the nearest to the hurt city first, until they are at most 40 weaker than what awaits them | `Free Cities Assault Force`, `InitialStrengthAdvantage` -40; `4be7e0`, `4bf0d0` |
| Those on a raid are not among the six | `560794` skips units that belong to an operation |
| An enemy is dangerous with some city of theirs in its range, or less than two turns' walk from it | `4f6190`, "Prioritize Units Near My Cities" |

A soldier that rose in a city stays by that city, up to 6 tiles from it. All of them gathered
at the oldest Free City here, so a second one stood empty. One that a city trained goes to
the nearest (`Game::home_of_a_rebel`). 🟡 What awaits a raid is the city and the soldiers
within 3 tiles of it here, and the game's own map of influence there.

The Walls a revolt keeps are right as they were: `5602ec` in the newest library asks for each
wall without the one before it, so Medieval Walls are kept by a city that has no Ancient Walls,
and only building them later goes in order.

**A city taken from the Free Cities is not occupied.** (2026-12-26) "Keep" marks a city as
occupied only if whoever lost it is still in the game and is not the Free Cities (`c5d644`;
`COMBAT_CITIES_OCCUPIED_FOREVER` is false). So a garrison brings it no Loyalty for martial
law. In 340 logged games without a mod that changes the rules, by how much a garrison that
came or went changed the Loyalty per turn of a city we had stormed:

| Stormed from | Changes seen | Nothing | 8 |
|---|---:|---:|---:|
| a civilization (137 cities) | 390 | 116 | 86 |
| the Free Cities (18 cities) | 89 | 46 | 2 |

CIVVIS had such a city occupied for good, for there is no peace with the Free Cities.

**The city asks.** The game puts "Keep or Free City" to its new owner
(`ENDTURN_BLOCKING_CONSIDER_DISLOYAL_CITY`), and only the end of the turn waits for
the answer. CIVVIS never asked. A refused city "will remain a Free City. This city
will be immune to Loyalty pressure from your cities and governors, and will not ask
to join your civilization again. It could still be won over by a different"
civilization (`LOC_DISLOYAL_CITY_CHOOSER_REFUSE_EXPLANATION`).

Our seat was asked on 66 logged turns and never answered. The city stayed, and
`MOMENT_CITY_TRANSFERRED_DISLOYAL_FREE_CITY` came with the next turn in 63 of them,
so the moment is for keeping the city and not for its arrival. CIVVIS does the same:
a turn that ends without an answer keeps it. The AIs never refuse one, and neither
does the live seat.

No log shows a refusal. The engine sends the city back as it does any that rebels,
with two defenders 🟡, and the refusal holds until that civilization takes the city
itself 🟡.

## Peace takes both sides (2026-12-27)

Peace with a civilization is a deal, and every leader has a line for turning it down
(`LOC_DIPLO_MAKE_PEACE_AI_REFUSE_DEAL_*`). Only a city-state's own screen has a button that
makes peace (`CityStates.lua:811`, `DIPLOMACY_MAKE_PEACE`).

| Asked for peace | Logged | CIVVIS had |
|---|---|---|
| a civilization, 2,340 turns with a request in 330 games | at peace the next turn on 360 | always at peace |
| a city-state we had declared on, 990 games | 4 of 4 at peace the same turn | the same |

`Action::MakePeace` ended any war at once, on the word of one side. The page had it as a
button and the baseline computer player (`BasicAi`) used it whenever it was losing. Now it
is for a city-state alone, and a civilization is offered peace with `propose_deal`, which
is on the menu with nothing paid by either side. The other side answers on its own turn.

**A city-state does not ask.** Its computer player used the same order, so a weak one ended
a siege after the ten turns a war has to last. Of our own 15 wars on a city-state in 990
logged games none ended without our asking or their Suzerain's doing, and three ended with
the city-state gone. 🟡 Few cases, and we did not ask in most of them.

`AdvancedAi` always made offers. The chairs that stand in for RHAI (`rival_war_pace.rs`)
end their wars with each other at the same measured rate as before, by an offer the other
chair signs.

## A person answers a rival's trade (2026-12-27)

A leader who wants to trade opens the deal screen, and the person on the other side takes
it, changes it or turns it down (`DiplomacyDealView.lua`).

`Action::Trade` settled at once whenever the engine found that both sides gain. For two
computer players that is their agreement, and for a person who proposes, the rival's
answer. But a rival who proposed to a person took the luxury, the Great Work or the Open
Borders at the engine's price without asking. Now a trade with a seat a person holds
(`Game::human_seats`) waits among the proposals until they answer, one from each rival at a
time. It is checked again when they accept: it must still be possible, and a computer
player must still gain by it. What it is worth to the person is for them to say.

A computer player that sits in for the person, as in Auto-play, answers by the engine's
price as before.

The same holds for a trade the person proposes (2026-12-30): it was refused unless the
engine found that they gain by it, so a rival's only Iron could be had for no sum. Now the
rival alone has to gain. Quick Deals lists every good of every rival at the least it takes.

🟡 A person cannot change the terms of an offer and send it back.

**A rival lets turns pass between its offers to a person.** `GlobalParameters.xml` has
`AI_TURNS_BETWEEN_FRIENDSHIP_OFFERS` 5, `AI_TURNS_BETWEEN_PEACE_OFFERS` 3 and
`AI_TURNS_BETWEEN_TRADES` 10. In the installed library each player keeps one turn number for
each other player, that of its last offer to them of any kind below, set when the offer is
sent and whatever is answered (`926c58`). No test there scales with the game's speed. In 738
logged games our seat had a second offer from the same rival:

| Offer | The number it goes by | First turn after the last offer | Seen then | Seen sooner |
|---|---|---:|---:|---:|
| Friendship (`4d90e4`) | friendship, 5 | 5th | 43 | 1, after a trade |
| Alliance (`4d91e0`) | friendship, 5 | 5th | – | – |
| Peace (`4c9dc4`) | peace, 3 | 3rd | – | – |
| Delegation (`4cab04`), Embassy (`4caf58`) | peace, 3, and more than that | 4th | 111 | 2, after a trade |
| A trade (`4cddb0`) | trades, 10, and more than that | 11th | 3 | 21 of 82 |

CIVVIS had no such gap, and a refused offer came back on the next turn. It is
`game/gaps_between_offers.rs` now. 🟡 The log calls every deal `MAKE_DEAL`, so a sooner one may
be a peace or an alliance. Eight came after two turns, which no number allows, and in none of
them was the rival at war with us.

The game's computer players never open a talk about a Joint War, joining a war, Open Borders
alone, a research agreement, a defensive pact, a demand or a request for help: for those the
function that would send it is empty (`4cb308`, `4cc290`, `4cd4c4`, `4cd7e8`, `4ca570`,
`4ca868`, `4ce44c`). In 1,400 logged games rivals asked our seat for 3,207 Embassies, 1,230
Delegations, 248 friendships and 164 deals, and opened none of those. 🟡 Ours may
propose a Joint War or make a demand, and wait as long as for a friendship. Between computer
players there is no gap here, where the game has the same one: one that is refused asks again
as soon as it likes.

**A Delegation and an Embassy are asked for in the same way.** The rival's request opens a
session of its own (`DIPLOMATIC_DELEGATION`, `RESIDENT_EMBASSY`) with a choice, and closes
as `HUMAN_ACCEPT_DEAL` or `HUMAN_REFUSE_DEAL`. In 330 logged games our seat was asked 446
times, 143 for a Delegation and 303 for an Embassy, and said yes every time; 440 of those
sessions are logged to their end, all as accepted. CIVVIS opened the mission and paid its
Gold at once. Now a person answers it among the proposals (`TradeTerms::mission`), one from
each rival at a time. Nothing is paid before they agree, and it lapses if by then the
sender lacks the Gold, or the two have denounced each other or gone to war.

🟡 A computer player takes in every mission here, and in the game not. `DiplomaticStateActions`
gives each mission a price for the side that lets it in, and in 660 logged games a rival said
yes whenever the Gold it brings (10 and 25 at Online speed) is more than that:

| Our mission | Neutral | Friendly | Declared friend or ally |
|---|---|---|---|
| Delegation, price | 10 | 5 | −10 |
| Delegation, taken in | 142 of 1,067 | 99 of 99 | 271 of 271 |
| Embassy, price | 15 | 10 | −10 |
| Embassy, taken in | 365 of 365 | 65 of 65 | 370 of 370 |

What decides the neutral Delegation, where the two are equal, was not found. The prices for
an unfriendly rival are 75 and 100; we asked none.

## What a deal may hold (2026-12-27)

Read in the installed library (the item tests `420448`, `420c44`, `424d98`, `41ecd8` and
the list of cities a player may offer, `41f05c`) and measured on the logged games.

| | Civilization VI | CIVVIS before |
|---|---|---|
| First instalment of Gold a turn | with the next turn's income: 555 logged sales raised our treasury by the lump alone on the turn they closed, none by the lump and an instalment | at the signing |
| Last instalment | on the thirtieth turn after it: of 29 sales that lapsed on time, 25 brought it on turn 30, and none came short by it | on the twenty-ninth |
| The most a turn | the payer's net income: 1,679 of 1,691 logged instalments are within it, 77 are all of it | 4 Gold a city and a hundredth of the treasury, less upkeep |
| Gold in hand for the first instalment | not asked: 59 of the 1,691 were larger than what the payer had left | asked |
| A strategic resource handed over | the receiver has to be below its cap; the stock may pass it, and is cut to it once a turn (`a14530`) | the whole of it had to fit |
| A city taken in this war | may go only to the civilization it was taken from | anybody |
| A city with damage to its center, its Walls or its Encampment | not offered, but in a peace deal | offered |

So each side counts its instalments in its own income, as the game's treasury does, and an
income that covers one pays it from an empty treasury. One that cannot leaves the payer in
the red like any other bill, and the receiver has it all the same 🟡: no log shows it.

The old limit read zero for a large empire from about turn 100, so its quotes with a
fraction to pay by the turn vanished, and two genes were written around that
(`trade-quotes-pay-the-lump`, `advanced/culture_open_borders.rs`).

A village's gift and the refund for a unit that can no longer be built may pass the cap
until the next turn too: the game adds to the stock without looking at it (`a103b4`).

CIVVIS also kept a city at the center of an emergency out of deals. Nothing in the two
functions asks that, and the emergency ends when the target no longer has the city.

🟡 The library lets a damaged city go back to the civilization that held it last, in any
deal. CIVVIS remembers that only while the city is occupied.

**A peace may be paid for** (2026-12-27). No item asks whether the two are at war, and at war
`DiplomaticStateActions` leaves two actions, both of them peace. So a peace can hold Gold,
Favor, resources, Great Works, captured Spies and cities, from one side or both. CIVVIS took
Gold alone. `Action::PeaceTerms` offers the rest, and the other side answers it like any
offer. What a city does:

| A city | In a trade | In a peace |
|---|---|---|
| occupied | goes to nobody but the one it was taken from | the same: it is returned, and the charge for its taking comes off |
| occupied and not returned | | ceded with the peace |
| damaged | stays, unless it is occupied | may go |
| a civilization's first Capital (`+0x2a0` in `41ecd8`), or the city with the Palace (`+0x288` in `41f05c`) | stays | may go back if it is occupied |
| a city-state's first city | may go | may go |

CIVVIS kept every first Capital out of deals, a conquered city-state's too.
🟡 Open Borders are left out of a peace: the table does not list them for a state of war, and
the library's test of the item was not found to ask. 🟡 A player keeps at least one city here.
Our own players offer no such peace. They answer one by what its goods are worth to them.

## Joining a war that is already running (2026-12-24)

`DiplomaticActions` has two agreements to fight a third civilization together:
`DIPLOACTION_JOINT_WAR` and `DIPLOACTION_THIRD_PARTY_WAR`, "Join another player's war
against a target civilization". Both have Foreign Trade, 30 turns and the same
Grievances (100, 100 and 300 percent). CIVVIS had the first only, so whoever was
attacked could not ask for help and nobody could offer it.

`DiplomaticStateActions` lists both for every state but Denounced and War. A
civilization could propose a Joint War to one it had denounced. The coalition
planner leaves such partners out too, so it is not refused.

The one already fighting declares nothing new and owes no more Grievances. It
signs for the same 30 turns, so it cannot make peace before they are up either;
that follows from the row's `Duration` and no log shows it. The scripted
controllers answer such an offer as they answer any Joint War, and do not make
one.



## A religious fight, term by term (2026-12-24)

The host previews a fight between two religious units with every term it counts.
In 2,366 of them, from 64 logged games, the terms add up to its totals, to the
rounding of one point. So the list below is all there is.

| Term | Host | CIVVIS before |
|---|---|---|
| Holy Ground | the defender only: 15 on the land of its Holy City (242), or else 5 on that of a city of its faith (487), never both | both sides, all added: 5, 5 beside a Holy Site, and 15 |
| Flanking | +2 for each other religious unit of the attacker's beside the target (943) | none; +2 for each unit of its faith, anybody's, beside the attacker |
| Support | +2 for each other religious unit of the defender's beside it (440) | the same, anybody's of its faith |
| Visibility | +3 a level, on either side (489 and 857) | none |
| Difficulty | as in any fight (0 to +4) | none |
| Military Alliance | +5 (2) | none |
| Philip II's +5, Ba Trieu's +10 and +5 | on every religious unit (6 and 27) | none |
| Wars of Religion's +4, Defender of the Faith's +5 | on Inquisitors only (40 and 4) | none |
| A Varu beside it | -5 (2) | none |

`COMBAT_RELIGIOUS_FOLLOWING_CITY_TILE` is 5 and `COMBAT_RELIGIOUS_HOLY_CITY_TILE`
15. The Civilopedia also says "in or adjacent to a Holy Site following their
Religion", and that works for a **Lavra** only (2026-12-26). The host (`ad90cc`)
looks for the district whose row says `AllowsHolyCity` and keeps the last it finds,
which is the Lavra. A defender on or beside one, in a city that follows its
religion, adds the Faith of that district and of its working buildings, on top of
the 5 or 15; of several the best counts. In the newest 450 games 41 defenders
beside a Lavra had Holy Ground: 23 of them 10, 11, 13, 16 or 25. Of 2,943 fights
away from one every reading was 0, 5 or 15. CIVVIS had no such bonus.

- **An attacker has no Holy Ground.** 561 attackers struck from right beside a city
  of their own faith and none had it. An Apostle on its Holy City's land used to
  attack 25 too strong here, about 2.7 times the damage.
- **Plots are the defender's.** An Inquisitor's +35 at home came in 12 of 12 strikes
  into its own land and in 0 of 4 out of it. A Grand Inquisitor's +10 reached 8
  Apostles who stood outside his player's land and struck into it.
- **Flanking does not wait for Military Tradition**: 137 fights had it before the
  civic. Where none of the attacker's units nearby had a move left since the last
  reading, the count is right in 146 of 147. For Support it is right in 2,313 of
  2,366. Soldiers never count, nor another player's units of the same faith.
- **Inquisitors are not `CLASS_RELIGIOUS`**, the class both army beliefs and Wars of
  Religion leave out, so those reach them and no other religious unit.

**+6 on a fortified tile (2026-12-26).** A religious unit has no Strength, so it can
never fortify by itself (`GameCore_XP2.dll` 0xba8ac0): 1,248 logged defenders had stood
still for one to five turns and had nothing. But a Fort, a Roman Fort, a Great Wall, a
Pā, an Alcázar, the Alhambra and Mont St. Michel fortify whoever walks in
(`GrantFortification` 2, for 3 each). Of the 60 logged defenders with +6, 59 stood on
one of these, 52 of them since that same turn; the log does not have the other's tile.
A pillaged Fort gave nothing in 3 of 3. This page had called it rest.
`theology-fights-count-the-host-edge` gave the AI's own reading some of this, and
has nothing left to add.



## A starved city grows back at once (2026-12-24)

When a city's Food ran out CIVVIS took a citizen and left the bank empty, so the
citizen cost a whole growth to win back. In 330 logged games our own cities ran out
and lost one citizen 862 times. In 830 of them the bank then held the growth cost of
the smaller size less that turn's deficit: 16 - 1 = 15 at three citizens, 89 - 11 = 78
at fifteen. In 22 more it was a whole number of Food short of that cost, so the
deficit had changed since the last reading. What was left in the bank is lost. All 41
cities that came to exactly 0 Food kept their citizens, but for one whose deficit
changed too.

So a city that can feed five and not six is five and six by turns. Live city-states
do that: their capitals shrink about 10 times in 1,000 turns, and about half are back
within two turns. Ours shrank 0 to 5 times in 1,000 turns, over two games.

No log shows a lone citizen starving; here it stays. Only Online was measured, and
the other speeds use their own growth costs.

**One citizen at a time, and the rest is cut** (2026-12-26). The shipped library puts
all Food in a city's box through one function (`2e8118`), the turn's surplus and a
Builder's harvest alike. A full box grows the city by one citizen, and if what is left
would fill the next growth too it is set to one less than that. So a harvest grows a city
at once, not at the end of the turn. Two cities of 300 logged games had lost citizens and
held more than two growths: Pella went from 45 of 12 to 15 of 16, and Arretium from 23
of 7 to 11 of 12. CIVVIS kept all of it and grew the city turn after turn.

## Improvements that house more later (2026-12-25)

Six improvements carry a row of `MODIFIER_SINGLE_CITY_ADJUST_IMPROVEMENT_HOUSING`, each for 1
Housing more once their owner has one technology or civic. CIVVIS had three of them right.

| Improvement | What brings it | CIVVIS before |
|---|---|---|
| Stepwell | Sanitation (`STEPWELL_HOUSING_WITHTECH`) | never |
| Golf Course | Globalization (`GOLFCOURSE_HOUSING_WITHGLOBLIZATION`) | never |
| Kampung | Mass Production (`KAMPUNG_HOUSING_WITHTECH`) | at Civil Engineering, which brings its Production |
| Mound | Cultural Heritage | the same |
| Mekewap | Civil Service | the same |
| Monastery | Colonialism | the same |

India learned Sanitation on turn 161 of `civvis-t12-20261220T200345Z`. Agra and Delhi had a
Stepwell each, and `housing_from_improvements` went from 2 to 3 and from 4 to 5 on that turn.
In three games of 300 Indonesia learned Mass Production with Kampungs standing, and seven
cities of seven gained 1 for each (one of them had three). The other civics and technologies
moved nothing. No Golf Course was there to see.

## Where Appeal's steps lie for a home (2026-12-25)

`AppealHousingChanges` gives the least Appeal of each step: 4, 2, -1 and -3. A tile is Average
from -1 to 1, Uninviting at -2 and -3, and Disgusting below. CIVVIS had the lower steps one
too high, so a Neighborhood at -1 or at -3 housed 1 too few, and a Preserve at -1 none.

| Appeal | Neighborhood | Preserve | Turns in 300 games with one Neighborhood |
|---|---|---|---|
| 4 and more | 6 | 3 | 6 on all but 7 |
| 2, 3 | 5 | 2 | 5 on 1,358 |
| 0, 1 | 4 | 1 | 4 on 1,194 |
| -1 | 4 (CIVVIS 3) | 1 (CIVVIS 0) | 4 on 389 |
| -2 | 3 | 0 | 3 on 223 |
| -3 | 3 (CIVVIS 2) | 0 | 3 on 192 |
| -4 and less | 2 | 0 | 2 on 85 |

Every other reading but 13 is a city with Liang's Water Works, 2 more for the
Neighborhood and 2 for an Aqueduct, or with a Dam, 3 more.


## What a lake counts for (2026-12-25)

A lake's tiles are Coast in the game, and `Plot:IsLake` tells them apart. The library has
three tests, and a lake passes two of them.

| Test | Asks for | Who uses it |
|---|---|---|
| `REQUIREMENT_PLOT_ADJACENT_TO_COAST` (`d0838c`, `a8ea78`) | a neighbour whose terrain is shallow water, so a lake counts | the Lighthouse's 2 more Housing, the City Park's Amenity, the Moai, Nan Madol, Gitarja's Faith and her Entertainment Complexes, the Aquatics Center's Wonders |
| Coastal land (`a8e338`, size `-1`) | a neighbour of water a ship can enter, in a body of `OCEAN_MIN_WATER_SIZE` (10) plots or more, so neither a lake nor the sea under Ice counts | the Housing of the site, Australia's coastal Housing, Sailing's Eureka, the Seaside Resort, Kilwa Kisiwani, fighting on the coast |
| A port (`82450c`: the same test, size `1`) | the same neighbour in a body of any size, so a lake counts and Ice does not | whether a City Center trains and holds ships without a Harbor |

CIVVIS asked for the sea in three of the first row: the Lighthouse, Gitarja's Entertainment
Complexes and the Aquatics Center. In 240 logged games a Lighthouse finished beside a lake
and no sea raised its city's Housing by 3 in 43 of 46 cities, and beside the sea in 272 of
285 (other sources of Housing can change on the same turn).

**Ice makes no coast, and a wonder that is a lake does** (2026-12-25). In the newest 420
logged games of 60 turns or more, by the best water beside the plot:

| Beside | Housing from water of a dry city | Ships on the menu, no Harbor | Kilwa offered to a city with such a plot | Seaside Resorts standing |
|---|---|---|---|---:|
| the open sea | 3 | yes | 1,044 of 1,398 | 480 |
| nothing but Ice | 2, in 8 of 8 cities | in none of 1,541 readings | 0 of 5 | 0 |
| an ordinary lake | 5, being fresh | yes | 2 of 163 | 0 |
| Crater Lake, the Dead Sea or Lake Retba | 3, in 4 of 4 | | 13 of 16 | 21 |

The Mayans' 2 is left out of the last row, as their cities get nothing from any water. Those
three wonders are one or two plots of water, so they should fail the test for size. But none
of the 14 Gathering Storm map scripts calls `AreaBuilder.Recalculate` after it lays the
wonders, as the base game's do, so their plots keep the size of the land they were laid on.

CIVVIS took Ice for the sea in all of these but the resort, which it allowed by any water,
and it took the three wonders for lakes. A city between Ice and dry land had 3 Housing for 2
and trained ships that had nowhere to go. The Lighthouse, Gitarja's Faith and the others of
the first row ask for the terrain alone, so for them Ice and lakes still count.

**Sailing's Eureka** ("Found a city on the Coast") asks for the sea. In the same games the
first city with water beside it brought the Eureka 117 times of 117 by the sea and 2 times
of 49 by a lake. CIVVIS gave it for a lake. Only a city the player founds counts: the
handler (`58440`) leaves out one that comes from another player. CIVVIS counted any it held
(2026-12-27, issue #11321).

## Whom Cyber Warfare and an alliance's strength are against (2026-12-25)

Both tests are compiled, and were read in the game's own library.

- **Cyber Warfare** (`REQUIREMENT_OPPONENT_ERA_AT_LEAST`) looks up the era of the unit
  type it meets, by the later of its technology and civic, and is not met where there is
  no unit. So its +10 is for a Modern Armor and not for a Warrior of a rival in the
  Information Era, nor for that rival's city. CIVVIS asked the era of the owner. Its text
  says "against units from the Information and Future Eras".
- **A Military Alliance's +5, and Gilgamesh's** (`ALLIANCE_AT_WAR_WITH_COMBAT_TARGET`)
  are against a civilization or a city-state that both allies are at war with. The
  Free Cities are neither, and CIVVIS paid it against them.

The same reading found these right: the Golden Age of an opponent (Lautaro, Suleiman), an
opponent of a religion that is neither ally's, a Varu or Toa next to a unit, and
"wounded", "fortified" and "stronger" opponents.

## Historic Moments that come once (2026-12-25)

`src/game/actions.rs`, `src/game/visibility.rs`, `src/game/disasters.rs`. The
exports of 330 logged games list the player's Historic Moments with their count
and their Era Score. All 137 kinds that turned up pay what
`data/historic_moments.json` says, 1 more for those of 2 or more with the Taj
Mahal. Seven came too often or too seldom in CIVVIS. Five of them:

| Moment | CIVVIS | Live games |
|---|---|---|
| `CITY_BUILT_NEAR_FLOODABLE_RIVER` | every such city | the first: 228 of 231. After it: 1 of 494 |
| `CITY_BUILT_NEAR_VOLCANO` | every such city | the first: 102 of 111. After it: 2 of 49 |
| `CITY_BUILT_NEAR_NATURAL_WONDER` | every such city | the first by each Wonder: 147 of 148. By one that has paid: 0 of 54 |
| `MITIGATED_RIVER_FLOOD` | every flood | 43 games in 1,871 turns with a Dam or the Great Bath, and no second one in the 3,131 turns after it |
| `FIND_NEW_CONTINENT_FIRST_IN_WORLD` | rivals' homelands paid, and nothing counted before the first city | below |

**A new continent** pays 4 Era Score to the first who sees it. CIVVIS never noted
the continent a player starts on, so the first rival to sight it was its finder.
After the first turn the logged players sighted 259 continents that were some
rival's homeland and none paid; of 79 with no known capital 3 did, as rivals had
mostly seen them before. Of 15 games with a second continent in sight on the
first turn, 12 paid for it on that turn; the other three have no export of the
Moments before turns 2, 7 and 10. CIVVIS now does the same: the continent under a
player's Settler is theirs, any other is a find, and players look in their
seating order.

**A hostile Suzerain toppled** pays 2, and so does ending its levy. CIVVIS asked
that the player become Suzerain in its place. As many Envoys as the Suzerain are
enough, though the city-state then follows nobody. In 586 logged turns the player
sent Envoys to one city-state whose Suzerain they were at war with: reaching its
count paid 282 times of 285, 8 of them on a tie, and stopping short never did (0
of 301). A levy ended on 74 of the 998 turns that passed another Suzerain, and on
4 of the 82 that tied one.

A levy pays 2 and not 1 when the city-state has an enemy's city within 6 tiles:
129 of 129 logged levies up to 6 tiles away and none of the 94 further off, as
here.

**A city that takes a religion** pays its founder for an enemy's city, in a war
(`CITY_CHANGED_RELIGION_ENEMY_CITY_DURING_WAR`), and for another religion's Holy City
(`CITY_CHANGED_RELIGION_OTHER_HOLY_CITY`). The library (`60f7e8`, 2026-12-26) asks whether
the founder had the first for the same tile and the second for the same religion. A city of
the Free Cities is no enemy's, and a Holy City counts whoever holds it. CIVVIS paid for
every conversion, for Free Cities too, and only for a Holy City its religion's founder held.
In 330 logged games, on turns when one city at war with us took our religion:

| The city | It paid | It did not |
|---|---:|---:|
| for the first time | 119 | 24 |
| again | 4 | 13 |
| of the Free Cities | 0 | 5 |

**A city that changes hands** (`610b78`, `6122e4`, 2026-12-26):

| Moment | Shipped | CIVVIS had |
|---|---|---|
| `CITY_TRANSFERRED_TO_ORIGINAL_OWNER` | to the founder who has it again, once for each city | also to who gave it back, and every time |
| `CITY_TRANSFERRED_FOREIGN_CAPITAL` | for an original capital taken from its founder | from anybody, the Free Cities too |
| `CITY_TRANSFERRED_PLAYER_DEFEATED` | for the last city of a civilization, in place of the one above, each time | once for each civilization, and not if the city was then given back |

In 340 logged games all 25 cities of the player's that came home paid. Of the capitals taken
by the player, the 6 from a founder with other cities paid as a capital and the 2 last ones
as a defeat; the 14 from the Free Cities and the 18 of city-states paid nothing. One
liberation is logged, and it brought its 100 Diplomatic Favor and no Moment.

**A kill** pays one Moment at most (`61ff64`, 2026-12-26), and only to who attacked: the
first kill under a General, a Comandante or an Admiral, else a victim two levels up, else
one in a larger formation. CIVVIS paid all that applied, and to defenders too. In 330 logged
games:

| Turns with | No Moment | One | Two |
|---|---:|---:|---:|
| one kill by an attacker of the player's | 6,029 | 325 | 0 |
| kills by their defenders alone | 399 | 1 | 0 |

The nearest General or Admiral without such a kill has it. CIVVIS asked only the first that
helped.

**When the others pay** (2026-12-26). Each is the library's own test for the Moment, and
the counts are of logged games:

| Moment | Shipped | Logged | CIVVIS had |
|---|---|---|---|
| `PLAYER_MET_ALL_MAJORS` | in place of `PLAYER_MET_MAJOR` for the last civilization met; the first in the world unless a third player knows them all (`60b714`) | with five rivals 4 of the one and 1 of the other, in 146 games; in 90 duels the one alone | both for the last |
| `TRADING_POST_CONSTRUCTED_IN_EVERY_CIV` | in place of `TRADING_POST_CONSTRUCTED_IN_OTHER_CIV` for the last civilization (`616d78`) | alone in 30 of 30, all of them duels | both |
| `TECH_RESEARCHED_IN_ERA_FIRST`, `CIVIC_CULTURVATED_IN_ERA_FIRST` | not for the era the game starts in (`616930`, `61107c`) | 0 of 446 | paid |
| the same, `_IN_WORLD` | while no other player knows a node of that era. The Barbarians know Shipbuilding from the start | no Classical technology in 277 games; with every rival known, of the later technologies and all civics 1,214 of 1,215 plain ones had a rival ahead, and none of 372 world firsts had | asked only which civilization was first |
| `WAR_DECLARED_USING_CASUS_BELLI` | not for a Formal, Surprise or Joint War (`60c1c4`) | 8 of 8 Golden Age and Protectorate Wars, 0 of 2 Formal | paid for Formal and Joint Wars |
| `PLAYER_EARNED_DIPLOMATIC_VICTORY_POINT` | for the World Congress's Diplomatic Victory resolution alone | 0 of 255 gains outside the Congress | paid for winning a competition too |
| `UNIT_HIGH_LEVEL` | a unit's fourth promotion, level 5 (`626ab8`) | 13 of 13; at level 4, 0 of 69 | the third |
| `CITY_BUILT_NEW_CONTINENT` | a city where none of the player's others is on its continent (`60f0c8`) | | once for each continent |
| `GREAT_PERSON_CREATED_*` | by the era of the person, a Prophet of Stonehenge too; Gold or Faith from half of the points up | 25 of 28 such Prophets were the one on offer, and the next was offered after | the Prophet on offer stayed, and always counted as of the present era |
| `GOODY_HUT_TRIGGERED` | for a village the borders take too (`60be24`) | 13 of 13 in the Ancient era, and 208 of 7,276 turns without one | only for one a unit entered |
| `GOVERNOR_ALL_APPOINTED_FIRST`, `GOVERNOR_FULLY_PROMOTED_FIRST` | a governor with `AssignToMajor`, Ibrahim, counts for neither (`614124`, `613bcc`) | nobody logged had him; the one seat with all seven was paid, and 106 of 106 full promotions | for both |
| `ARTIFACT_EXTRACTED_SHIPWRECK_FIRST` | in place of the plain one (`60d650`) | | both |
| `EMERGENCY_WON_AS_MEMBER` | for every member (`612f84`) | | for those who scored |

The rest agrees: cities on Desert, Snow and Tundra pay each time (610 of 623), a
city within 5 tiles of another civilization's each time (180 of 186), the first
city on each new continent (43 of 43).

`MITIGATED_COASTAL_FLOOD` came once in each of the 6 games that had it, and the library
asks for an earlier one as it does for the river's (`6114c0`, `6162f0`).

**Not settled.** No game founded a city beside two Natural Wonders at once; here both pay.

## Ground shown all at once (2026-12-25)

`src/game/visibility.rs`, `show_ground`. Two things show a player ground that no
unit of theirs has seen. Both find its Natural Wonders, meet the owners of its
land and leave nothing in sight afterwards.

**An Earth Satellite** "reveals the geography of any unexplored corner of the
world". CIVVIS uncovered the tiles and stopped there. In 33 logged launches the
player had found every Natural Wonder of the map once the satellite was up, and 22
of them were paid for finding the last ones. The launch introduced rivals not yet
met in 2 games and city-states in 17. It is no voyage around the world: where the
launch uncovered the last columns of the map no `WORLD_CIRCUMNAVIGATED` came, then
or later (0 of 9), and in every other game that saw all columns it did (158 of
158).

**A new Suzerain** gets the city-state's map, all it has ever explored. CIVVIS
showed only what the city-state sees now. New tiles in the turn, in games logged
from the start:

| Turn | Turns | Median | Most | 150 or more |
|---|---:|---:|---:|---:|
| becomes Suzerain of a city-state for the first time | 512 | 57 | 969 | 9.4% |
| becomes its Suzerain again | 990 | 4 | 431 | 0.9% |
| any other, from turn 30 | 26,059 | 2 | 1,105 | under 0.05% |

Most city-states never leave home, so most maps are small. The large ones are far
more than a city-state's land and units can have in sight. That they are its
explored map is our reading, as the log does not hold that map. They are not its
last Suzerain's, or nearly all that had one would be large, and 84% are not. They
pay for Wonders and complete a voyage around the world as any other ground does.
A city-state first met at war shares no sight ("What is in sight"), and here it
keeps its map too, which no log settles.

## Home tourists count Culture spent, not earned (2026-12-25)

`src/game/study.rs`. A Culture Victory needs more visitors than any rival has
tourists at home. A player's home tourists are one for every 100 Culture put into
civics (`TOURISM_CULTURE_PER_CITIZEN`), less those abroad. CIVVIS counted Culture as
it was earned, and a Moon Landing's bonus all at once.

In a logged duel the count can be read whole: our tourists at home plus the rival's
visitors, who are ours. 87 duels logged from the start, until the tree is finished:

| Count | exact before turn 120 | exact from turn 120 |
|---|---:|---:|
| turns | 6,628 | 5,231 |
| Culture earned, Inspirations included | 74.8% | 34.5% |
| Culture put into civics | 99.8% | 97.7% |

The second is within one tourist on all but 12 turns. What "put into civics" means:

- **A civic counts at its price as it finishes**, which is the new era's when an era
  begins that turn. Progress counts as it is made, an Inspiration as it is awarded.
- **What is left over waits uncounted.** A civic finished on the turn of all 26
  logged Moon Landings, which pay ten turns of Science. The rest went into later
  civics, about one a turn, and the tourists came with them.
- **A free civic counts at its price too.** The 15 turns that finished a Bolshoi
  Theatre in those duels all fit, some with 20 tourists more from its two civics.
- **What a civic holds stays counted when its price falls.** The part over the price
  is handed to the next civic: Medieval Faires held 202 when its price fell to 168,
  and the next civic had 112 a turn later, 34 of them from it and 78 from two turns'
  Culture.

Two rules of both trees came out of the same turns:

- **A boost pays no more than the study still asks.** CIVVIS kept the rest for the
  next one. In 148 finishes where that would show (92 Inspirations, 56 Eurekas), 81
  brought nothing over, 29 at most that turn's yield, and one fits a boost kept whole.
  The other 37 brought some other amount.
- **A windfall goes into what is under study.** Progress rose by more than the yield
  and 12 points on 342 turns for civics and 241 for technologies, with no new boost.
  CIVVIS left pillaged Science and Culture lying until the next choice.

With the tree finished the game's count goes on rising as `CIVIC_FUTURE_CIVIC`
repeats, and so does ours. The logs do not show what the free civics of a later
start count for, and CIVVIS counts nothing for them.

## Luxuries go down one queue, the widest first (2026-12-25)

Each luxury serves the four neediest cities, or six. With more cities than that it
matters which of two level cities it serves, and CIVVIS took the older one each time.
The live log has every city's luxury Amenities every turn (`amenities_luxuries`),
over 330 games:

- **The game keeps one list of cities and sorts it again for each luxury.** Level
  cities stay as the last luxury left them, so those just served stay ahead. The
  list starts in the order of the empire's cities. On 5,901 turns when no city's need
  or split had moved since the turn before, this gives the whole empire's split on
  5,630. Taking the older city each time gave 2,326.
- **Luxuries that serve six cities go first.** Of 203 such turns with more than six
  cities and Cinnamon and Cloves or Perfume in hand, 196 fit that. Our order, by name,
  fits 174, and going last fits 91.
- **A turn's split is made before that turn's growth**, by the Amenities of the new
  turn. Where only the need had moved, 2,920 of 4,069 turns fit the need before the
  growth and 1,743 the need after. CIVVIS takes the split when it is asked for, and the
  city yields of a turn are worked out before growth, so what a turn pays is the
  same. The split it shows between turns can be a turn ahead.

All Amenity sources count toward a city's need, war weariness included.

Why the other 271 differed is settled in "Whose luxuries, and in what order".

`deal_luxuries` in `src/game/amenities.rs`, and
`luxuries_go_where_the_recorded_games_sent_them` has six of the recorded splits.

## How far a Governor's Loyalty reaches, and two leaders' (2026-12-25)

Read from `loyalty_per_turn` of our own cities in 40 logged games, 37,603 readings.

**Ten tiles.** Garrison Commander pays each of Victor's owner's cities near him 4. The
Civilopedia says within 9 tiles, and CIVVIS did too. The shipped constant is
`CITIZEN_IDENTITY_PRESSURE_RADIUS_CUTOFF` 10. Citizens press with a tenth less for each
tile, so at the tenth they weigh nothing and the two readings agree. A Governor's 4 is flat:

| Tiles from Victor, established | Paid the 4 | Not paid | Unclear: other terms differ too |
|---|---|---|---|
| 9 | 273 | 0 | 64 |
| 10 | 288, in 9 cities | 1 | 165 |
| 11 | 0 | 310 | 18 |

Amani's Emissary and Toqui have the same effect type
(`ADJUST_GOVERNOR_IDENTITY_PRESSURE`) and now reach ten as well. A log does not show where a
rival's Governors are, but one game gives Amani away: on turn 199 of
`civvis-t12-20261220T211408Z` Canada's Envoys in Nazca went from 9 to 18 (Puppeteer), and our
six cities 4, 4, 8, 8, 9 and 10 tiles from it lost 2 Loyalty a turn. The five from 12 tiles
on lost none. Eleanor's great works have a constant of
their own, also 10 (`CITIZEN_IDENTITY_GREAT_WORK_RADIUS_CUTOFF`), and stay at 9 until a
game shows it.

**Tokugawa** (`TRAIT_TOKUGAWA_LOYALTY_NEAR_CAPITAL`): his cities within six tiles of the
Capital are always loyal. All 1,039 readings at 0 and 4 tiles say 0 a turn at 100 Loyalty,
none from 8 tiles on does. CIVVIS had his Tourism and Trade Routes and not this.

**Wilhelmina** (`TRAIT_IDENTITY_FROM_DOMESTIC_TRADE_ROUTES`): a city gains 2 for each route
it sends to another city of hers, from the turn it leaves to the turn it ends. CIVVIS had
only her Culture.

Wrong readings fell from 7,575 to 6,128. Outside the games of Tokugawa and Lautaro 5,394
are left: 3,500 are fractions, from Citizens near the city, 1,227 are a turn early or late,
and 660 are whole steps.

Not built: Lautaro moved his only Governor on turn 45 of `civvis-t12-20261224T201046Z`, and
Toqui's 4 was gone from every city, also once the Governor was established, until he
appointed a second on turn 69. One game shows it, once.

## Every Governor's promotions, row by row (2026-12-26)

All 48 abilities of the eight Governors were compared with their shipped rows, as most
of the rows differ between the two expansions. One paid too little:

- **City Park.** `CITY_PARK_GOVERNOR_CULTURE` adjusts the plot's yield by 3 while Liang
  has Parks and Recreation in the city. That comes on top of the Park's own 1
  (`Improvement_YieldChanges`), so it is 4 in all. The simulator took 3 for the whole.
  The logs agree: three rivals built one, on two Hills and a Snow Hill, and each tile went
  from 0 Culture to 4 (350 games; only a city with Liang's promotion can build a Park).

One was in doubt and is right:

- **Victor's 5 Strength** (`DEFENDER_ADJUST_CITY_DEFENSE_STRENGTH`) names the collection
  of all his player's cities. The game gives it to his own alone: on the turn he became
  established, his city gained exactly 5 in 234 of 278 logged cases and the other cities
  nothing in 1,396 of 1,543. The rest changed for reasons of their own, such as new Walls.

## What a city's founder still charges (2026-12-25)

`IDENTITY_PER_TURN_FROM_OCCUPATION_MULTIPLIER` is 25, and CIVVIS took 25% of the
Grievances of whom the city was taken from, while it was occupied. It is 25 thousandths,
of the Grievances the city's **founder** holds, for as long as somebody else has the city.
Issue #9962 said so; read from `loyalty_per_turn` of cities we did not found, in the 403
logged games since 2026-12-10 that have one:

| Turns on which the founder's Grievances changed and the population did not | Count |
|---|---|
| Loyalty moved by exactly 6/256 a Grievance (the host keeps 0.025 in 256ths) | 1,092 of 3,584, in 201 cities of 116 games |
| moved by 25% of the change, up to 10 | 0 |

On the other turns something else changed too. Both sides at 430 or more, where the charge
has reached its most, 10, Loyalty stood still on 514.

| How the city came to us | At war with its founder: exact | At peace: exact |
|---|---|---|
| stormed (first seen at 50 Loyalty), from a civilization | 76, in 55 cities | 500, in 71 cities |
| joined (first seen at 100), from the Free Cities | 45, in 23 | 340, in 46 |

- Where a third civilization held it last and nothing else changed, Loyalty never followed
  that one's Grievances: 32 turns. On 16 it followed the founder's; on 16 it stood still.
- At 100 Grievances a conquest loses 2.3 a turn. CIVVIS took 10.
- Open: whether a founder who has fallen still charges. No log says; CIVVIS charges nothing.

## Who presses on a city, and how hard (2026-12-25)

Three corrections to the pressure of Citizens near a city. Issue #9962 named the first two;
all three are read from `loyalty_per_turn` of cities we founded, in logged games since
2026-12-14.

**A civilization not met yet presses on nobody.** 14 cities had such a neighbor near enough
to tell. All 14 read a whole number, most of them 20, until the turn we met it, and a
fraction from then on: Bergen 20, 20, 20, then 1.9 beside Ulundi.

**A culturally dominant one presses 25% harder**
(`CITIZEN_IDENTITY_PRESSURE_MOD_CULTURAL_DOMINANCE`). It is dominant when more tourists visit
it, from everywhere, than the city's owner keeps at home. Every other part of these cities'
Loyalty is a whole number, so the right pressure leaves one. Of 6,519 readings beside a
dominant neighbor, in a sample of half the games:

| Weight of its Citizens | Leaves a whole number |
|---|---|
| as usual | 34 |
| a quarter more, the Capital's extra included | 926 |
| a quarter more, the Capital's extra left out | 773 |

On the rest a rival city we had not seen, or a turn's delay, changes the sum too.

**The balance is 10 for each time over** the greater side outweighs the lesser, at most 20:
`10 * (more / less - 1)`. CIVVIS added 0.5 to the lesser, which made the balance a little too
flat. Beside neighbors not dominant 67% of 28,357 readings now come within 0.1 of a whole
number, and 53% did.

- The host counts in 256ths and cuts each step, which CIVVIS does not follow: a few
  hundredths a turn. The order it cuts in is not known.
- A live board hears only whom our own seat has met, so there two rivals pass for acquainted.
- Not known: whether anyone can be culturally dominant over a city-state or a Free City.
  CIVVIS says no.

## No rebels rise for want of Amenities (2026-12-26)

The base game had them: `Happinesses.RebellionPoints` (4 in Revolt, 1 in Unrest),
`REBELLION_CHANCE_PER_POINT` 2 and "The lack of Amenities ... has caused people to take up
arms against us". Those rows and that text still ship, but the Gathering Storm library reads
neither the chance nor the text. It uses the notification for a city that turns free, and
`Unit_RebellionTags` for a Spy's partisans alone (`f78ca4`). In 200 logged games a new
Barbarian stood within two tiles of a city of ours in 4 of 667 turns of Revolt, and in 562
of 103,655 turns of a content city: 0.6% against 0.5%. CIVVIS has no such rebels, and that
is right.

## A fraction above a Loyalty step does not count (2026-12-26)

`LoyaltyLevels` runs from whole number to whole number: 0 to 25, 26 to 50, 51 to 75, 76 to
100. A city's Loyalty has a fraction, and the library drops it before it looks for the row
(`2cf144`, for yields and growth alike). In 300 logged games a city of ours stood a fraction
above a step 126 times (13, 22 and 91 above 25, 50 and 75), and it paid for the lower level
every time. CIVVIS had it a level higher: at 75.4 it lost nothing where the game takes a
quarter of the yields other than Food, and of the growth.

## Who gets a city whose Loyalty is gone (2026-12-26)

Item 28 of issue #10766, read in `GameCore_XP2.dll`. No logged game settles it.

**A Free City keeps a tally** (`2cdd04`). Every turn it adds, for each civilization, what
presses on it for them: the Citizens of their cities near by, their Governors that take
Loyalty abroad (Amani as an Emissary 2, a Governor of the Mapuche's 4) and Eleanor's
Great Works. A city of 10 Citizens four tiles away weighs 6, and 12 if it is the Capital
(`2d1850`), so Amani's 2 counts. CIVVIS counted the Citizens alone. At 0 Loyalty it joins
the one with the most. **If two are level it joins nobody** and stays a Free City; it went
to the first of them here.

**A major civilization's city goes to an Eleanor** (`2cf1e0`) if the same three, on that
turn alone, are more for her than for anyone else. Her Great Works did not count here.

**What a Governor and a Great Work do not press on** (`2d0a88`, `2d0de4`):

| The city's owner is | Citizens | Governors | Great Works |
|---|---|---|---|
| their cultural ally or team mate | no | no, and CIVVIS had yes | no, and CIVVIS had yes |
| host to a Grand Vizier of theirs that keeps pressure out | no | no, and CIVVIS had yes | no, and CIVVIS had yes |
| not met yet | no | yes | no, and CIVVIS had yes |

A city they set free, or that they did not take when it asked to join, feels neither
their Citizens nor their Governors. For the Mapuche's Governors CIVVIS forgot that.

**Free Cities hold each other up** (`2d7e84`, 2026-12-26). The Citizens of one weigh for the
next as those of any empire do for its other cities; so do a city-state's for a city it
took. CIVVIS had each stand alone. On anybody else's cities a Free City presses only in the
Dramatic Ages mode (`FREE_CITY_INFLUENCE`, missing without it, and then the factor is 0).

**Neither hunger nor Amenities move a Free City's Loyalty** (`2cfb38`, `2cfbd0`). Both did
here.

**A Free City defends itself with its founder's best unit** (`4e5a84`): 10 less than the
strongest its original owner ever trained. CIVVIS asked what the Free Cities themselves had.
It also keeps the Urban Defenses of the civilization it left, whatever that one learns
later (`2c1490`), and raises its own units ("A Free City raises its own army").

**Great Works reach ten tiles.** The text says nine.
`CITIZEN_IDENTITY_GREAT_WORK_RADIUS_CUTOFF` is 10 and ten tiles are within it, as for a
Governor.

## A civilization hands out only the tourists it has (2026-12-25)

Items 4, 7, 12 and 13 of issue #9962, read in the logged games.

**The cap.** What every rival would draw from a civilization is added up, and past the
tourists its Culture has made each share is cut to fit. CIVVIS gave every rival its full
count. In 17 logged duels our own home tourists ran out for eight turns or more. Until the
end of those stretches the rival gained:

| | Visitors |
|---|---:|
| in the game | 808 |
| our Culture for each 100, Inspirations left out | 645 |
| what its Tourism would have drawn at the rate from before | 2,529 |

The host's count of home tourists then reads 0, and now and then -1 or -2.

**Teammates send and draw tourists like anybody** (2026-12-26). The library adds up the
visitors from every living major civilization that has been met (`8dd390`), and the
victory only leaves teammates out of those whose home tourists must be beaten
(`COLLECTION_MAJOR_OPPOSING_PLAYERS`). CIVVIS gave none from a teammate. At the turn limit
a team's score is that of its living members (`REQUIREMENT_TEAM_HAS_HIGHEST_SCORE`,
`d13c9c`); ours went on counting the fallen.

**A team wins by Domination when it holds every original Capital between its members**
(`d68d70`, 2026-12-26), whoever of them holds which. CIVVIS asked each teammate to keep
their own, and was content when an opponent's had gone to another opponent. A living
civilization that never held a city keeps the victory closed, as before. 🟡 The library
may ask that of a fallen one too, which here no longer counts.

**A Trade Route either way** brings both civilizations the Tourism bonus. CIVVIS counted
only the source's own routes. A rival's visitors from us, in logged duels, against 400
Tourism a visitor less what differing late governments cost:

| Routes between us | Turns | Visitors | Due without the bonus |
|---|---:|---:|---:|
| none | 13,341 | 3,976 | 3,594 |
| ours only | 2,350 | 1,235 | 711 |
| its own only | 860 | 413 | 210 |
| both | 2,205 | 2,065 | 1,047 |

The first row shows how far that estimate runs low, about a tenth. Even so scaled, 786 were
due with only our route. More than the 25% came with a route of either kind: policy cards and Great People that pay
for trade partners add to it, and a log does not name a rival's.

**The Favor penalty is for net Grievances**: those held against us less those we hold
against other civilizations. It fits all 239 turns with more than 150 held against us, in a
sample of 134 logged games; the total CIVVIS used fits 124. At 561 against us and 343 of our
own the game charged nothing, and CIVVIS 7 Favor a turn.

- The Enlightenment's and another religion's halves of religious Tourism multiply, and
  another religion is the one most of the other's cities follow: see "Tourism, city by
  city". From #10017 on, a live game records the host's own account of each rival's
  tourists (`tourists_sources`), against which both can be checked.

## What Pingala's Grants doubles (2026-12-25)

Grants doubles the Great Person points of the city Pingala is in
(`EFFECT_ADJUST_CITY_GREAT_PERSON_POINTS_MODIFIER`, 100). CIVVIS doubled every point a
building or district there earns. The game keeps two kinds apart by effect type:

| Effect type | Where it adds | Rows | Doubled |
|---|---|---|---|
| the tables of districts and buildings | the city | all | yes |
| `ADJUST_DISTRICT_GREAT_PERSON_POINTS` | the city | Oracle, Divine Spark for a Holy Site, Taxis, a level 2 Cultural Alliance | yes |
| `ADJUST_GREAT_PERSON_POINTS` | the empire | Divine Spark for a Library and an Amphitheater, cards that name a building, Stockholm, Bologna, the Nobel Prize, the Lavra's | no |

| `board_great_person_points` in 40 games, 18,311 readings | Before | After |
|---|---|---|
| right | 15,193 | 15,572 |
| ours a turn early or late: the game reports what it paid last turn | 2,184 | 2,305 |
| 15 or more apart, as when a district's project pays | 353 | 360 |
| wrong | 581 | 74 |

The wrong ones were a point too many in every class for a Suzerain of Bologna, one for
Divine Spark, and six for the Nobel Prize card's 2 and 4 (University and Research Lab,
Factory and Power Plant).

Scotland's points for happy cities have an effect type of their own, no logged game
shows them in Pingala's city, and they stay doubled. The Dark Age card Collectivism has
Grants' effect type with -50, so it halves what each city earns and nothing the empire
adds. No game of 300 held it.

## Units that arm no city (2026-12-25)

Every city defends with the strongest unit its owner ever had, less 10, and strikes
with the strongest ranged one. Two kinds of unit do not count. CIVVIS left aircraft out
of the defence alone, and counted a robot for both.

| Unit | Strike | Defence |
|---|---|---|
| Giant Death Robot (130, ranged 120) | never 120, in 59 games with one | the other cities' did not rise when one came: of 2,240 readings 1,997 did not move and 2 rose by 20 or more |
| Aircraft (Biplane, Fighter, Jet Fighter) | never the aircraft's, on 163 turns of 4 games where it was the strongest | known before, "Aircraft do not count toward a city's Strength" |

A robot does garrison the city it stands in: Salamanca read 137 with one inside, and
two others of that empire 96. `UnitSpec::arms_cities` is the one place that says which units
count; the engine, the live board's history of rivals and the AI ask it.

In `civvis-t12-20261222T202908Z`, 52 turns with a robot, `live_divergence` had the strike
wrong on all 580 readings by 30 to 50 and now has all 580 right. Of 612 readings of the
defence it had 16 right and now has 439; 171 of the others are 10 too low.

## The units one starts with arm no city (2026-12-27)

The game remembers a unit's Strength for its owner's cities in two places: where a unit is
made for one, by a city or by a Great Person's gift (library `a2c6c8`), and where one is
upgraded (`a2cc54`). A player's first units come another way, and so does a prisoner. The
only soldier anyone starts with that is stronger than the 20 every civilization begins at is
the Aztec Eagle Warrior (28):

| First Aztec city up to turn 60, nobody inside, nothing stronger than an Archer besides | Banner below 21 | 21 or more |
|---|---|---|
| Only the first Eagle Warrior ever seen | 1,209 readings, 998 of them 13 | 4 |
| Another one trained | 1 | 476 |

That is 48 games. A Capital reads 13 with a Warrior's 20 and 21 with an Eagle Warrior's 28,
less 10 and with 3 for the Palace; districts add to both. CIVVIS took every new unit, so
an Aztec Capital stood at 21 from the first turn, 8 too strong. Armies set out for a
Tactics battle still arm theirs. 🟡 That a prisoner arms no city is from the library alone.

## A unit upgraded at sea (2026-12-26)

**A land unit can upgrade while it is embarked.** The host asks for friendly land or
water, Gold, material and Movement left, and nothing about the sea (the installed library,
`0xbf1c58`). In 110 logged games 268 of 2,903 upgrades were of embarked units. CIVVIS
refused them in simulated games; a live board already took the host's word.

**It lends the cities its embarked strength, not its own.** The game records a new unit's
Strength as it stands, and a land unit at sea stands at its era's embarked strength: 15 in
the Medieval era, 50 in the Modern. A Man-at-Arms upgraded at sea therefore leaves every
city where it was, for good. The same upgrade ashore would have raised them. A ranged unit
upgraded at sea still lends its full shot, by the library's code alone 🟡.

| Upgrade that made a new strongest unit | Cities rose to 10 below it | They did not |
|---|---|---|
| on land | 823 | 0 |
| at sea | 6 | 47 |

Nine more units that seemed to come from nowhere were upgrades at sea as well. The other
twelve that raised nothing were **levied** from a city-state. A levied unit was trained by
somebody else and lends its new master's cities nothing, in the game and in CIVVIS.

`Game::strength_an_upgrade_lends` holds the rule, and the AI's own forecast of what an
upgrade lends its cities asks it. 🟡 The six at sea that did reach it are not explained one
by one.

## Promotions of Apostles, Spies and Rock Bands come from a deck (2026-12-25)

Civ VI offers these units three promotions. CIVVIS drew the three evenly each time (a
Spy's were neighbours in the alphabet). The offers of 450 live games show a deck for
each empire and kind of unit: a promotion it has taken is not offered again until fewer
than three are left that it has not, and then those come with others at random.

| Not taken yet | Offers of three | Taken ones among them |
|---|---|---|
| 3 or more | 1,841 | none in 1,814 (98.5%) |
| 2 | 1,536 | one in every offer |
| 1 | 100 | two in every offer |

In 18 of the 27 others, the promotion was taken by another unit after this one had
appeared: an offer is dealt when the unit appears and then stands (458 of 458 readings
of a waiting unit). CIVVIS deals when it is asked, so there an offer can still change
while two units wait. Seven more are in two games, and games continued from a save show
the same, as if the deck starts over there; that is not settled.

`Player::promotions_taken` holds what an empire took, `Game::deal_promotions` deals.
What the game does once all are taken was not seen: CIVVIS then draws evenly. Yerevan,
Hallyu and Non-State Actors still open the whole list, and a live board still uses the
offer the game reports.


## What a concert pays (2026-12-26)

Everything on the tile adds up (`af22c0` in the shipped library, and `af3810` for the
band's level): every row of `Building_TourismBombs_XP2` standing there, the band's own
bonus for the district or improvement, 1,000 on a World Wonder, and 1,000 each for a
National Park and a natural wonder with Music Festival. CIVVIS played for the best
building alone, so a Theater Square with an Amphitheater and a Broadcast Center paid 750
and not 1,000.

In 1,500 logged games 1,734 concerts were played. Without Flower Power, those in a
Theater Square, an Entertainment Complex or a Water Park and their replacements started
from:

| Tourism | Concerts |
|---|---:|
| 250, the first building alone | 354 |
| 750, the third alone | 0 |
| 1,000, both | 194 |

A stage opens for one building that is not pillaged, or for the band's own bonus
(`af1bac`), and the pillaged ones then count in the sum. No logged concert shows that.

**A band plays in the land of a civilization at war with its owner too.** The library asks
only for land of another major (`af1bac`). In 990 logged games 84 of our 1,102 concerts
were played in such land and paid as elsewhere. CIVVIS refused them, except on a live board
that had been given the game's own list of plots.

**Flower Power.** The card says "All Civilizations not currently at war receive +100% of
the Tourism from your Concerts". Its row says 50, and the game (`91de90`) adds it to what
the host of the concert receives, if that host is at war with no other living
civilization or city-state. 18 of 41 concerts on Wonders under the card started from 1,500, and 1 of
703 without it. CIVVIS sent half to every civilization at peace with the band's owner
and nothing more to the host.

**What it counts for.** A concert's Tourism joins the running total toward its host as it
is (`8e89e0`, from the concert's start `fc2e5c`; the turn's own goes through `8e8694`
first). Open borders, trade routes and governments change what a turn sends, and the
visitor count (`8e8c78`) only divides the total by 200 and by the number of players.
CIVVIS put the concert through the turn's percentages too, up to half as much again with a
route and open borders, so a Culture victory by concerts came early. A turn's own Tourism
arrives between turns, so the visitors gained inside one turn across our concerts show it. In 43 logged games of six
players, by the civilization that owns the tile:

| | Stretches | Tourism, shared by the six players | Visitors | Tourism for one |
|---|---:|---:|---:|---:|
| A route of ours to it, and open borders | 253 | 147,759 | 724 | 204 |
| A route alone | 225 | 114,493 | 567 | 202 |
| Open borders alone | 22 | 17,136 | 85 | 202 |
| Neither | 80 | 35,583 | 175 | 203 |

With 25% each for the route and the borders the first row would show about 133. The half that "Goes to 11" sends to the
neighbours and a Court Festival's Tourism use the same function and count the same way.

## The luxuries a live board holds, and Buenos Aires (2026-12-25)

A live board counted the Luxuries on our own plots, in the city-states we lead and
from Great Merchants. It has no deals on it, so a Luxury we had bought was missing and
one we had sold was still there: `live_divergence` now lists the copies of each
(`board_luxury_copies`), and in 40 logged games 9,571 of 23,070 were wrong. 4,887
readings had a Luxury the board did not know at all. The log has the game's own count
(`luxury_counts`, `GetResourceAmount`), and it explains the Luxury Amenities of the
whole empire on 4,501 of 5,175 turns; most of the others are the World Congress's
Luxury Policy and Buenos Aires.

- **The board takes the game's count** (`Game::observe_luxuries`), kept as the
  difference from its own, so a Plantation planned here still adds a copy. Who is asked
  what a Luxury is worth, which one is improved or researched first, and which city it
  serves now start from what we hold.
- **War weariness and bankruptcy are on the board too**
  (`Game::observe_war_weariness`): the game reports what they take from each city, and
  the Luxuries go to whoever that leaves short. The report does not say which war it
  comes from; what a captured city pays is put down to its first owner.
- **A bonus resource of Buenos Aires' Suzerain gives one Amenity, in one city.** The
  modifier is `MODIFIER_PLAYER_OWNED_BONUS_RESOURCE_EXTRA_AMENITIES`, `Amount` 1.
  CIVVIS dealt each kind to four cities like a Luxury, and counted it as one for
  Montezuma's Strength and in trades. In the four games where we led Buenos Aires,
  197 turns, the empire had one Amenity more for each kind improved on its own land;
  those of the city-states it led did not count. Dealt after the Luxuries, to the
  neediest city, that gives the whole split on 152 of the turns; dealt before them,
  on 99.

| Same 40 games, wrong of 37,603 city readings | Before | After |
|---|---|---|
| Amenities | 16,672 (44%) | 4,020 (11%) |
| Loyalty a turn | 14,692 (39%) | 7,575 (20%) |

What is left of the Amenities is mostly one Luxury at the other of two cities that need
it as much: which one goes by the turns before, and a board has one turn.

## A blast and the sea pillage roads (2026-12-25)

`Tile::pillage_road` in `crates/civvis-world/src/world.rs`, called from `detonate_tile` and
`flood_lowland_band`. Nothing here could harm a road. A nuclear strike left every road and
Railroad under it whole (`WMDs.AffectRoutes` is 1 for both devices), and so did the rising
sea. In 73 of 110 logged games 1,505 roads we had seen whole were pillaged:

| What happened | Roads | |
|---|---|---|
| the sea flooded the tile | 381 | every road it flooded |
| anything else | 1,124 | in 230 places, 229 of them no wider than a blast; 204 in City Centers, 57 Railroads |

The logs do not name the blasts, so the second row rests on its shape and on the shipped
column. Storms, river floods and raiders are not in it. Where something other than the sea
pillaged an improvement on a road and no other road within two tiles was hit, 657 of 659
roads stayed whole. No road was pillaged before turn 111.

A tile that goes under for good loses its road. All 316 roads that vanished went that way,
292 of them pillaged before.

**A pillaged road is no road.** None of 93 steps of our own units onto or off one paid the
price of a road. 67 paid exactly that of the ground; the other 26 are unexplained. Here
`road` is 0 and `pillaged_road` keeps the level, so all that reads a road finds none.

**Only a better road mends it.** 1,199 were still pillaged when the log ended, 437 of them
after 20 turns or more. Not one came back as the road it had been. The 15 that did come back
were a better kind, 11 Modern Roads and 4 Railroads. Traders walked over a pillaged Modern
Road 8 times and left it so. Here a Trader, too, mends one only with a better road, and a
Military Engineer with a Railroad.

**A new era betters it and leaves it pillaged,** as with 16 of 16 at 9 new eras.

**A unit may pillage a road and another repair it (2026-12-27).** The rows name neither the
units nor a price; the library's own functions do. `UNITOPERATION_PILLAGE_ROUTE` (`bd3ad0`):
any unit that pillages, for the same Movement, on the land of an enemy or of nobody, where no
district stands. It brings no loot. `UNITOPERATION_REPAIR_ROUTE` (`bd8ed8`): any unit with a
build charge, on anybody's land; the charge stays and the Movement goes. The same units clear
an improvement away for nothing (`UNITOPERATION_REMOVE_IMPROVEMENT`, `fc05d8`), on land they
may build on, but no Feitoria and nothing contaminated or flooded. CIVVIS had none of the
three orders. 🟡 No log shows any of them for certain, and our own controllers give none.

## Artifacts lie where history happened (2026-12-25)

CIVVIS scattered six Antiquity Sites and two Shipwrecks for each civilization
over the map when it was made, and a dig brought up an Artifact of a random
past era and a random people. The game lays them during play, where something
happened, and the Artifact remembers it: `ChooseArtifact.lua` names a tribal
village, a Barbarian camp, a battle fought, a ship sunk or a "heroic relic",
with the era and the people of it, and lets the digger pick a side of the two
that fought.

How the plots are picked is in the game's library alone (`566c58` and the
functions after it). It was read there on 2026-12-26, after a visitor reported
that wrecks touched each other here. Until then the engine drew lots, with odds
measured in 184 logged games.

- **How many, and when.** `ARCHAEOLOGY_SITES_PER_CIV_LAND` 6 for each full
  civilization there has ever been, when the first one learns Natural History, and
  `ARCHAEOLOGY_SITES_PER_CIV_SEA` 2 when the first one learns Cultural Heritage.
  The engine laid both with Natural History.
- **What counts as an event.** For a site: a tribal village taken, a camp
  dispersed, and any battle, also one against a city and one at sea in which no ship
  went down. For a wreck: a battle at sea in which one of the two did. The place
  is the defender's.
- **The plots on offer.** The events are gone through in their order. Each offers
  its own plot, at 100, or, where that plot cannot hold a site or lies beside one
  already on offer, each of the six around it, at 50. Only if all of them together are
  fewer than the sites wanted is every other plot of the world offered too, at 1.
  No plot is on offer beside another, so no two sites and no two wrecks touch.
- **Which of them.** The highest scores. A plot's is the number above, times the
  sum of its terrain's and its feature's `AntiquityPriority` and **the last digit of
  the plot's number**, times 2 without a road, times 3 on nobody's land or 2 on
  a full civilization's, times 2 with no unit on it. Where two are level the engine
  takes the first on the map. 🟡 The game's order there is its sort's, which we have
  not copied for long lists.
- **What cannot hold one.** A plot with a resource, an improvement or a district, an
  impassable one, a natural wonder; for a wreck also a lake.
- **What lies there.** The event, with the people who acted and those it was done
  to. The era is the older of the two that these had reached, the Industrial one at
  the latest (`ARCHAEOLOGY_MAX_ERA` 4).
- **Where nothing is remembered:** a battle, or at sea a wreck, of the two peoples
  whose starts are nearest, city-states among them. Every site that names a people
  puts it 2 tiles farther off. The era is one the first of them has reached: with
  `n` eras behind it the present one has 2 lots, the one before 3, and the Ancient
  one `n` + 2. The engine takes a people's first city for its start.

**The last digit shows in the logs.** In 184 games with sites or wrecks in view:

| Last digit of the plot's number | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 3,916 Antiquity Sites | 76 | 131 | 226 | 260 | 372 | 425 | 495 | 583 | 675 | 673 |
| 383 Shipwrecks | 9 | 8 | 18 | 12 | 29 | 32 | 42 | 53 | 65 | 115 |
| open land plots, % | 10.2 | 10.1 | 10.1 | 10.1 | 10.0 | 9.9 | 9.9 | 9.8 | 9.9 | 10.0 |

The rest of what those games show agrees as well. 18.3% of the plots where we saw
something happen had a site and 6.6% of the others; 3.7% of those where a ship sank
had a wreck and 0.37% of other coast. The nearest other site to 3,787 of them was
never closer than two tiles, and at two for 1,983. 92 of 383 wrecks lay in the
ocean, 16 on reefs, 48 sites on fissures and 52 on volcanic soil, which the
resources' own rows leave out.

🟡 **Whose Artifact it is.** In an event of two sides the digger picks one, and
there is no order for that choice: the engine takes the other side when the digger
already has a piece of the first people from that era and none of the second, as a
themed museum needs three peoples.

No player's view shows what lies in the ground. A mirrored board gets its sites
from the host and lays none. A game that opens in the Modern era or later has
its sites from the first turn, and one that opens in the Information era or later
its wrecks.

## Where a religion is founded, and how strongly it starts (2026-12-25)

A Great Prophet founds "at a Holy Site district or Stonehenge", and that
"establishes this city as a Holy City". So a player with two such cities chooses
between them. We always took the older one. `Action::FoundReligion` now names the
city when there is more than one. Without a name it is still the oldest, and that
is what our controllers ask for. In both live games with two finished Holy Sites
the Holy City was the one whose Holy Site the Prophet stood on.

100 of the 330 logged games have a founding of our own with a state on either
side of it:

| in the founder's cities | the host | the engine had |
|---|---|---|
| Pressure of the new religion in the Holy City | 200 a Citizen (`RELIGION_SPREAD_HOLY_CITY_PRESSURE_PER_POP`), exactly in 96 | 1,000 |
| The founder's other city with a finished Holy Site or with Stonehenge | 200 a Citizen too, in all 4, one with that turn's gains on top | 1,000 |
| A Holy Site still being built | only the turn's passive pressure, 16 at most, in all 9 | the same |
| Pressure of other religions there | gone, in 30 of 31 | kept |
| Pressure of no religion | unchanged, in all 100 | unchanged |

Four Holy Cities were off the 200 by what else happened that turn. Two had 50
more, as a new Citizen brings; one had the first turn's 4. The last had 2,880 of
its 3,200 with 200 of the rival religion back, which looks like a rival
Missionary's spread. A founder with neither a Holy Site nor Stonehenge is no
longer offered a founding that would be refused.

🟡 A Prophet of ours is not a unit and walks nowhere: it founds on the turn it
comes.

## Mountains are improved from beside them (2026-12-25)

`Improvements_XP2` gives `BuildOnAdjacentPlot` to three improvements, the Ski
Resort, the Mountain Tunnel and Qhapaq Ñan (`IMPROVEMENT_MOUNTAIN_ROAD`). The
unit that builds one stands on the next tile. A mountain is impassable to it as
to everyone.

We had it the other way round. Once Professional Sports was in, every Builder
could walk onto any mountain on the map, whether or not there was work on it;
Foreign Trade did the same for an Incan Builder and Chemistry for a Military
Engineer. The improvement was then laid under the unit's feet, and the route
finder sent Builders straight across mountain ranges on their way to other work.

The logs agree with the table. In 330 live games:

- all 110 Ski Resorts our own seat built, in 16 games, went up with the Builder
  on a tile beside the mountain and none on it;
- no Builder of ours was on a mountain at the start of any logged turn.

So the order is now `ImproveBeside { unit, improvement, pos }`, for a peak one
tile away, and no unlock opens a bare mountain to any unit. It takes one charge
and all the unit's Movement, as building does everywhere. A Mountain Tunnel and
Qhapaq Ñan may still stand on neutral ground (`CanBuildOutsideTerritory`), and
our controllers walk a Builder or an Engineer to the nearest tile beside the
mountain. `tools/civ6_fidelity.py` now compares the column for every improvement.

The rule had been worked around for the live seat alone, by the gene
`builders-route-around-mountains`. That gene now has nothing to decide.

What a finished tunnel does is the next section's.

## Mountain Tunnels are portals (2026-12-25)

`game/movement/tunnels.rs`. The Mountain Tunnel and Qhapaq Ñan "act as a
movement portal on a mountain range, allowing units to move into it and exit
from another portal at the cost of 2 Movement"
(`LOC_IMPROVEMENT_MOUNTAIN_TUNNEL_DESCRIPTION`; `MOVEMENT_PORTAL_COST` 2). Here
a finished one was ground like any other: a unit walked onto the mountain, could
stop and fight there, and had to walk every tile of the range between two
portals, each of which needed a portal of its own.

71 of 330 live games had one, 391 in all, and 16 of them logged 81 trips of our
own units.

| | the game | how it shows |
|---|---|---|
| standing on a portal | never | no unit began a logged turn on any of the 391 |
| a trip | one step from ground to ground | one `host_move` event, up to six tiles long with the steps after it |
| where it leads | beside any portal of the same range, the one gone in by included | 7 trips began and ended beside one portal |
| a range | mountains that touch, with or without portals | 58 of the 63 turns below fit; 56 if only portals side by side are joined; 51 if any two near each other are, and then 11 cost more than they should |
| going in | what the road under the unit costs, 2 without one | 58 of 63 whole turns with a trip cost exactly this in all; one less, four more |
| between portals | nothing | the same 63 |
| coming out | nothing onto a road, else what the ground costs | the same 63 |
| whose portal | anybody's. Closed borders count on the tile a unit comes out on, not on the mountain (`55bcb0`, `55bd0c`, 2026-12-26; CIVVIS asked at both ends of the tunnel) | all 81 went in by another player's, 72 of them religious units |

A search reads a trip as one more neighbour of the tile it starts from, so what
stands at the far end, zones of control and stacking are asked as for any step,
and a board without a portal is searched as before.

🟡 Not seen, and so chosen:

- **A trip dearer than all the unit's Movement**, such as a Warrior's from bare
  ground (2 to go in, 1 or more to come out). The host makes a trip one step, and
  a unit that has not moved may always take one step, so it may go.
- **Water.** None of the 81 began or ended on it, so nobody goes in from the sea
  or comes out on it.

Traders go through as well: "Traders go through Mountain Tunnels".

## Whose zone of control stops a unit (2026-12-25)

330 live games, our own soldiers on land, neither cavalry nor afloat, that step onto a
tile with one enemy thing beside it. "Went on" is those that took another step in the
same turn, and "stopped" those a later look in that turn finds there.

| beside | stopped | went on |
|---|---|---|
| City Center, Encampment, Ikanda | 451 | 1 |
| the same, across a river | 85 | 0 |
| an Encampment not finished yet | 151 | 65 |
| a pillaged Encampment or Ikanda, with or without other districts | 18 | 8 |
| Neighborhood | 131 | 62 |
| Mbanza | 19 | 14 |
| Preserve | 6 | 1 |
| Campus | 162 | 57 |
| a unit whose row has `ZoneOfControl` | 1,483 | 56 |
| the same, across a river | 173 | 48 |
| a Builder, a Settler or a Battering Ram | 246 | 97 |

So the engine has it right. The defensible districts stop a unit, over a river too, while
they stand; other districts do not, whatever `Districts.ZOC` says; and a unit's zone ends
at a river. The 56 are mostly units seen a moment too late: the list of enemies is from
before the step.

## A unit nobody sees bends no path (2026-12-27)

`game/unseen_units.rs`. The game's test for a zone of control (`aeb988`) goes over the
enemy units beside a plot and counts one only if the mover's side sees the plot it stands
on (`a7e050`) and, for a unit that hides, has found it out. So a move is planned as if an
enemy in the fog were not there. The walk stops beside them once they are seen. A
district's zone counts in the game's test whether or not anybody sees it, and here too:
only units are left out.

CIVVIS planned on the whole board. The tiles offered to a person stopped short of an enemy
nobody had seen, which told them where it stood, and an order past it was refused as
"unreachable". Now the page's `reachable` and `reach_steps`, and `MoveTo`, leave out the
foreign units the seat does not see, at peace or at war, and the walk itself meets whoever
is there. The report was issue #10766, point 7.

**`MoveTo` is an order for one turn** (point 11 there). The game takes an order to a far
tile and goes on next turn. Here that is the page's `/travel`, which walks this turn's
stretch and is asked again; `MoveTo` to a tile further than this turn's Movement is an
error.

🟡 The computer players still read `reachable` and `path_to` off the whole board when they
choose a move.

## The Giant Death Robot's own class, and the last level (2026-12-25)

The Robot's one tag is `CLASS_GIANT_DEATH_ROBOT` and its class
`PROMOTION_CLASS_GIANT_DEATH_ROBOT`. The engine filed it under melee.

| rule | shipped | the engine had |
|---|---|---|
| Robot on anti-cavalry | nothing: 130 besides Intel and flanking on two AT Crews and a Modern AT | +5 |
| Oligarchy, Thrust, Battlecry, Twilight Valor and the rest for or against melee | not the Robot | the Robot |
| Battering Rams and Siege Towers beside it | for melee and anti-cavalry | for the Robot too |
| Free Cities' defenders, a leader's gift of the best melee unit | a melee unit | a Robot, once Robotics was known |
| Its shot at a city or an Encampment | 17 off, as any land unit's: nine live previews | the same |
| the same with Advanced Power Cells | `GDR_SIEGE_LASER` lifts the 17, `GDR_SIEGE_LASER_RANGE_STR` adds 30 | 30 more, 17 off |
| an Encampment's walls under that shot | "100% effective" | half |

Two more things the previews say were right: a shot at a ship keeps the 17 with every
upgrade, and a Robot with none of its 3 Uranium a turn paid fights with 20 less.

The row of the 30 names no side, and a Robot has it under a city's fire too ("What a unit
brings under a city's fire"). It has it in melee as well, whatever the text's "ranged
attacks" says (2026-12-27): of the 6,994 blows with a Robot on either side in 255 logged games,
22 were melee blows of ours with the cannon at a city or an Encampment, in 12 games, with both
strengths in the forecast. All 22 name the 30, and the damage the Robot takes back fits it in
all of them and without it in none. Ours had it for shots alone.
`MajorCivOnly` keeps the Robot from city-states ("Shipped columns nobody read", below).

**Levels.** `EXPERIENCE_MAX_LEVEL` is 6, so a unit takes five of its class's seven
promotions. Ours went on to level 8. None of 17,463 fighting units in the logs is past
level 6: four reached it, and one of them went on earning experience there, 225 to 247.
🟡 No log has a unit with the 315 that a seventh level would ask, so the limit rests on
the row and on a player's guide that says the same.

## Shipped columns nobody read (2026-12-25)

Columns and tables of the shipped rules that `tools/civ6_fidelity.py` did not
compare, checked one by one against the engine. It compares all but the winds now.

| shipped | what it says | the engine had |
|---|---|---|
| `Improvements_XP2.DisasterResistant` | a disaster never destroys the Great Wall, the Rock-Hewn Church or a Corporation, only pillages them; the Ski Resort, Mountain Tunnel and Qhapaq Ñan not even that | all six destroyed like a Farm |
| `RandomEvent_PillagedImprovements` | nine improvements a drought pillages, among them the Mound, Terrace Farm, Mekewap, Hacienda and Outback Station | Farm, Camp, Plantation and Pasture |
| `RandomEvent_Damages` of a drought | an extreme one destroys three in ten of those | none destroyed |
| `Technologies.BarbarianFree` | Sailing, Bronze Working and Shipbuilding are the Barbarians' from the start | theirs once half the majors knew them |
| `Units_XP2.MajorCivOnly` | no city-state builds a Giant Death Robot | any with the Uranium |
| `PrevailingWinds` within 5° of the equator | a storm goes west or leans to the pole, evenly | also towards the equator, one step in five |

**Whom the texts keep from pillaging.** "Can only be pillaged (never destroyed)
by natural disasters" had been read as "only a disaster may pillage it", so no
unit could pillage the Great Wall, a Corporation, the Roman Fort, the Pā or the
Feitoria. The sentence says a disaster cannot destroy them. The Great Wall's row
has a `PlunderType` and 50 Gold, which its Civilopedia page prints as what a
pillage pays; no pillage pays anything for a Fort, and our own units pillaged
three in the logs. 🟡 No log shows a unit pillaging a Great Wall: every one of
ours that was hit had no enemy soldier within three hexes.

In 330 logged games, improvements ever seen pillaged: Ski Resorts 0 of 1,216,
Mountain Tunnels 0 of 1,100, Qhapaq Ñan 0 of 90; Great Walls 32 of 151,
Rock-Hewn Churches 8 of 50, Forts 148 of 1,550.

A Barbarian Quadrireme, the ship of Shipbuilding, is first seen on turn 15, and
by turn 70 in 77 of the 330; a Galley on turn 11, and in 131.

What a drought does is read off its rows, and the logs agree on the Food: fifteen City
Centers read 1 Food while one lay on them, for 2 to 5 turns at Online, and 2 before and
after. CIVVIS kept a City Center at 2.

**What keeps a city's Food in a drought** is one function of the library (`2e87e4`), which
the yield of every plot asks (`af53b4`) before it takes the 1 Food off:

| | The game | CIVVIS had |
|---|---|---|
| Stepwell | keeps the Food of its whole city, from any plot within the 3 tiles the city works; not while pillaged | its own tile's |
| Aqueduct, Bath, Dam | finished is enough, pillaged or not | not while pillaged |
| Liang's Reinforced Materials | is not asked: it keeps things from damage | kept the Food as well |

The Civilopedia says it too: "A city with an Aqueduct, Dam, Bath District, or Stepwell
improvement will not suffer the -1 Food yield during a Drought". 🟡 The pillaged Aqueduct
and the Governor rest on the library alone.

**What one plot pays** is one function of the library (`af53b4`), read whole. In its order:
the terrain, twice over beside a wonder that doubles it; the feature; the silt; the
resource; the improvement; **then the least of a City Center, 2 Food and 1 Production**;
then what the features beside it give, what the Preserves beside it give, and every bonus
of the city and the empire; and the 1 Food of a drought last of all. CIVVIS raised a City
Center to its least after everything but Russia's Tundra and the pantheons:

| City Center | The game, logged | CIVVIS had |
|---|---|---|
| Desert, its city has Petra | 4 Food, 2 Production | 2 and 1 |
| Desert, beside Yosemite | 3 Food | 2 |
| Plains, beside Yosemite | 3 Food | 2 |

The same goes for St. Basil's Cathedral on Tundra, Etemenanki on Floodplains and the
Palgum beside a river.

**A Preserve claims free land only (2026-12-27).** When one is finished, the unowned tiles
beside it, up to three from its city, join the city. A rival's do not
(`MAJOR_PLAYERS_ACTIVATE_PRESERVE_CULTURE_BOMB`, `CaptureOwnedTerritory` False). In 990
logged games Preserves of the rivals we could see claimed 168 free tiles and none of the
85 that belonged to somebody else. CIVVIS took those too.

**A Preserve pays every tile of its empire beside it**, whichever city the tile belongs to,
and each Preserve pays for itself: the library asks who owns the plot, and whether the
city of the district has the Grove or the Sanctuary. CIVVIS paid the tiles of the
Preserve's own city, once. 🟡 One logged game had a Grove, with no other city beside it.

Read and right already: `Unit_RebellionTags` (two anti-cavalry units rise for a
Spy's partisans: 291 of the 333 bands in the logs are those two alone),
`Improvement_InvalidAdjacentFeatures`, `Resource_Consumption`.

## Four leaders' missing rows (2026-12-24)

`game/leader_grants.rs`, and where the last column says.

| row | what it does | live | in |
|---|---|---|---|
| `TRAIT_NO_SUPRISE_WAR_FOR_CANADA`, `TRAIT_NO_SUPRISE_WAR_ON_CANADA` | Canada declares no surprise war, city-states included, and none is declared on it | no war allowed on 17,059 of 17,059 turns with a rival nobody had denounced, in 27 games as Canada; 1,400 of 1,400 facing Canada | `surprise_war_allowed` |
| `TRAIT_EMERGENCY_FAVOR_MODIFIER` 100 | Canada: twice the Favor of an Emergency won as a member or a scored competition | not seen | |
| `UNIQUE_LEADER_ADD_VISIBILITY` 1 | Catherine: one level of visibility more with everybody she has met | 76 of 81 rivals stood at one on the turn they met; at none for 103 of 131 of Eleanor's | `diplomatic_visibility` |
| `UNIQUE_LEADER_ADD_SPY_UNIT`, `_ADD_SPY_CAPACITY` | Catherine: a Spy and a place for it with Castles | the place on that turn, 5 of 5 games; the Spy too in the 2 that had none yet | |
| `UNIQUE_LEADER_SPIES_START_PROMOTED` | Catherine: a promotion for every new Spy | offered on the first turn, 5 of 5; to Eleanor's never, 4 of 4 | `grant_spy` |
| `SUGUBA_CHEAPER_DISTRICT_PURCHASE` 20 | Mali: districts too are a fifth cheaper in a city with a Suguba | not seen | `Shop::district_price` |
| `Improvements.BuildInLine`, `BuildOnFrontier` | China: the Great Wall stands at the edge of the owner's land, in a line | 276 of 280 segments of 57 games on the edge when first seen; none with more than two others beside it, and those two never side by side | `wall_may_stand` |

The Spy capacity was given to Eleanor's France as well.

Open: Hojo's units take no damage from a Hurricane, and those of civilizations at
war with him twice the damage in his land (`TRAIT_HURRICANE_PREVENTION_CAT_4`,
`_DOUBLE_DAMAGE_CAT_4` and the same for `_CAT_5`).

## The last city is the end (2026-12-24)

A civilization is out when its last city falls, with a Settler elsewhere or not. The
engine kept it in the game as long as one Settler lived. `DEFEAT_DEFAULT` asks
`REQUIREMENT_PLAYER_DEFAULT_DEFEAT`, which is built into the game, so the logs decide.

Nine defeats have been read in which our last city fell while a Settler of ours stood
outside it: seven in the archive's first 1,109 logs, and `civvis-t12-20261221T002715Z` and
`civvis-t12-20261222T180112Z`. In all nine the Settler is lost with the defeat and nobody
takes it. In `civvis-20260911T015716Z-cont4` it stood nine tiles from the city and twelve
from the nearest enemy. No game went on without a city.

Before its first city a Settler still keeps a seat in. No logged game shows that case.

## Two bonuses that were half there (2026-12-24)

| | Shipped | The engine before |
|---|---|---|
| Scripture | religious pressure +25%, and +50% once the religion's founder has Printing (`SCRIPTURE_SPEAD_STRENGTH`, `TechEnabledSpreadMultiplier`) | +25% |
| Alfred Nobel | a Eureka, and 100 Great Person points by game speed toward every class (`GREATPERSON_GREAT_PERSON_FREE_POINTS`) | the Eureka |

## Mongolian posts, Eleanor's court and Lautaro's kills (2026-12-24)

`game/leader_reach.rs`. A simulated game seats Mongolia, Kongo, Persia and the
Mapuche with these rules; Kublai and Eleanor only play where a game names them.

**In the logged live games:**

- **Mongolia** (`civvis-t12-20261222T165539Z`, Kublai Khan). The turn his first
  route to Arabia started (t99), his visibility of Arabia went from 0 to 2: one
  level for the route, one for the post. It was 1 when the route ended. The
  first route to the Zulu (t151) took it from 1 to 3. Each of those two turns
  also brought exactly one Eureka and one Inspiration. A route to a city-state
  brought neither.
- **Eleanor** (`civvis-t12-20261222T121758Z`). Obuda left Hungary for her on
  t212 at 100 Loyalty, undamaged and in the middle of a war, with no Free City
  between. She scored `MOMENT_CITY_TRANSFERRED_DISLOYAL_FREE_CITY` for it all
  the same.
- **Lautaro**, as our rival in the same game. On t191 he killed our Infantry a
  tile from La Rochelle, in our Golden Age. The city went from 100 to 82: 40
  off for the kill, 22 back that turn.

- **Mvemba** (`single-20261224T214233Z`, a computer player). Six Theater Squares
  were finished. The three in a city with a religion each brought an Apostle of
  it on that turn (t92, t99 and t130), and the three in a city without one
  brought nothing.

**From the rows and the text alone:** Cyrus's 5 Loyalty for a garrison in an occupied
city.

**Our readings where the text is short:** A city-state still becomes a Free City first.
A kill by a city's or an Encampment's strike does not shake the city it fell in.

**From the library alone:** what Eleanor's Great Works take (she had none in that game),
and when a city goes to her. See "Who gets a city whose Loyalty is gone".

## What Mvemba and the Maori never have (2026-12-24)

`ExcludedDistricts` has one row and `ExcludedGreatPersonClasses` two, and CIVVIS
read neither table: Mvemba a Nzinga could build Holy Sites and found a religion,
and the Maori recruited Great Writers.

| Never | Seen in a recorded game of 131 turns |
|---|---|
| Mvemba: a Holy Site | none in ten cities; a city-state's first District quest was drawn from 4, not 5 |
| Mvemba: a Great Prophet | his 4 Prophet points a turn were paid as "+4 from excess Great Person points" at t40 and t60, with religions still free at t40 |
| The Maori: a Great Writer | 771 Writer points and nobody recruited; the excess points paid 7, 12, 20, 27 and 27 Faith at t40, 60, 80, 100 and 120, which is their Prophet and Writer points together each time |

So such a class behaves like one with nobody left: its points still come in and
each is a Faith.

A Kongo led by Nzinga Mbande is bound by neither, but a simulated Kongo is always
Mvemba's.

**His founder beliefs** are in the next section.

## Mvemba shares a belief if his cities were there first (2026-12-26)

The text gives Mvemba "all Beliefs of any Religion that has established itself in
a majority of his cities" (`TRAIT_GAINS_FOUNDER_BELIEF_MAJORITY_RELIGION`). These
notes said the engine pays him nothing, from one game in which it did not. It pays
him in others, and the difference is when his cities converted.

What a belief gives the founder alone hangs on one test
(`REQUIREMENT_PLAYER_IS_RELIGION_FOUNDER`). In the installed library Mvemba passes
it for the religion that more than half of his cities follow (0xd00300), and the
test listens to no event: it is asked once and the answer kept.

| Asked of | When | What hangs on it |
|---|---|---|
| a player | the day the religion takes the belief on | the yields of Founder beliefs, Holy Order, Missionary Zeal |
| a unit | that day, or the day the unit is made if later | Just War, Defender of the Faith |

What he is paid is counted over the religion most of his cities have **now**
(0xa2d8f8 and its five neighbours), and stops while they have none.

Pilgrimage shows it best, since its Faith is a line of its own ("from Beliefs").
These are all the logged games in which we were Mvemba and most of our cities
followed the religion that had it, now or later:

| Pilgrimage came | Games | Paid |
|---|---|---|
| while most of our cities followed that religion | 3 | from that turn on: 34, 24 and 32 Faith |
| before they did | 3 | never, with up to 15 of 15 cities following later |

The game these notes had read, with a rival Mvemba, is a fourth of the second kind:
his cities turned Buddhist at t119.

In one of the three (`civvis-20261103T115249Z`) Taoism's Pilgrimage paid until our
majority was gone (t107), and again from t122, when most of our cities had become
Protestant: 14 Faith, which is seven cities' worth.

For units, one game (`civvis-20261119T173500Z`) had Defender of the Faith adopted on
the turn our cities had converted: 21 of 21 blows struck by our soldiers from the
land of our faithful cities carry the +5, and none of the five by an Apostle.

So in CIVVIS a belief is shared on the day it is adopted
(`game/borrowed_beliefs.rs`), and each unit keeps its own answer. A soldier trained
after the conversion fights by Just War even if the belief is older and pays
Mvemba nothing. An upgraded unit is asked anew, since the game makes a new one.

**From the library alone:** that a unit made after the conversion has an older
belief, and that Holy Order and Missionary Zeal stay when the majority is gone.

**Not shared:** what the religion gives without that test. Religious Unity, Papal
Primacy, Itinerant Preachers, Scripture, Monastic Isolation and Religious
Colonization stay the founder's or the city's.

**Not modelled:** a board read from a live game does not know when a belief was
adopted, so it shares no yields with him.

## Five leaders only a live game meets (2026-12-26)

A simulated game seats each civilization's usual leader. A board read from a live
game names the others too, and five of them had a trait of which nothing was here.
The rules are in `game/leader_scholars.rs`, Roosevelt's in `city/leader_land.rs`.

| Leader | Rule | In the logs |
|---|---|---|
| Saladin (Sultan) | Flanking and Support count twice, for religious units too | 8 games: his Flanking reads +4 on 129 lines and +8 on 43, never +2 or +6. Under the other Saladin it reads +2 on 117 and +4 on 17 |
| Sejong | twice his Science a turn as Culture for his first technology of an era | 53 first technologies from the Classical Era on: 1.99 times his Science at the median, 1.90 to 2.04 for eight in ten. The Ancient Era has no row and paid nothing |
| Ramses II | 15% of a building's cost as Culture, 30% of a Wonder's | 785 turns with one building finished: 15.0% at the median; 11 with one Wonder: 30.0%. The cost is this game speed's. A building not in production the turn before, mostly a bought one, pays the same |
| Theodore Roosevelt (Bull Moose) | a plot of Appeal 4 or more pays 2 Science beside a Mountain or a Natural Wonder, and 2 Culture beside Woods or a Wonder, each once | 9 games, bare and improved plots with no Natural Wonder beside: 25 of 25 beside Mountains alone had the Science, 58 of 59 beside Woods or a Wonder alone the Culture, 35 of 35 beside both kinds had both, and none of 31 beside neither had 2 of either |
| Wu Zetian | Spies abroad a level better; a success brings the city's Science, Culture and Faith of that turn; a Spy and room for it with Defensive Tactics | the Spy and the room were there the turn she had the civic, in 4 games of 4; the rest is the rows' |

**Percentages on Flanking and Support add up.** The library keeps one number for each
on the unit (`cb4930` adds to it), so a promotion's 100%, a Great Person's 50% and the
Sultan's 100% make 3.5 times 2. Ours multiplied the Great Person's by the rest.

**Wu Zetian's cities sell Spies for Faith** (`WU_ZETIAN_PURCHASE_SPY`), at twice their
Production as any unit: 300 for one of 150. In 17 games of hers a city offered one 2,628
times, counted once a turn, always for Faith alone. In 53 games of Qin's and Yongle's a
city that could train one offered it 0 times of 9,886.

**Qin (Unifier)'s melee units turn Barbarians to his side** (`ABILITY_QIN_MELEE_UNITS`),
all of them beside the unit, which is gone afterwards. That is the rows and the text; no
logged game used it. 🟡 Our own player never asks for it, nor buys a Spy with Faith.

## A seat may be given any of the 77 leaders (2026-12-27)

`crates/civvis-rules/src/leaders.rs`. A player of Civilization VI picks a leader, and 19
of the 50 civilizations have more than one. CIVVIS had the rules of the others for the
sake of live games, but a game of its own seated each civilization under the one leader
of `data/civs.json`. Now `--civs "Ramses II,Rome,Gorgo"` and the server's `civs` take a
leader's name, or its type (`LEADER_RAMSES`), wherever they take a civilization's. A seat
with no leader named plays as it did.

- The pairs are the shipped `CivilizationLeaders`, the names those of the game's leader list.
- **The first city is the leader's** (`CapitalName`): Gorgo opens with Sparta and
  Ludwig II with Munich, 12 of 12 logged games each. Our lists have the older names of
  Seoul, Tokyo and Delhi, and keep them.
- The setup page lists all 77, and the Create Game screen shows what each can do. A
  civilization's page in the Civilopedia has a line for every other leader of it.
- 🟡 The other leaders' agendas are not here, so such a seat has none. Their lines tell
  of the shipped rules, also where a mod of ours changes them.

**The Rough Rider's Envoys count twice along a Trade Route** (`ROOSEVELT_COROLLARY`). The
text says a route of his to the city-state. The game takes one from the city-state to him
as well (`GameCore_XP2`, `9a7b48` and `b5eba0`). In his 15 logged games, 8 of 8 Envoys sent
along a route of ours counted twice. Of the 67 others, 10 did, each to a city-state whose
Trader had been seen within 12 turns. The two other Americans' 10 along a route counted once.

## Caesar, the Varangian Harald and Victoria (2026-12-24)

`game/leader_spoils.rs`. A simulated game plays Norway as the other Harald and
Rome as Trajan, so only England's part moves one.

**The Varangian Harald's upkeep is measured.** `civvis-t12-20261222T192525Z` was
played as him. The host's `unit_maintenance_discount` reads 2, and 3 with
Conscription. On all 143 turns logged, the bill it reports is each unit's
upkeep less that discount, never below zero. We charged
the full price: 35 Gold on t84 where he paid 2. So a card that saves upkeep, a
disbanded unit and an upgrade were all priced on Gold he does not pay. The AI
now asks `Game::unit_maintenance_discount`, which has cards and leader both.

**Caesar's Gold is measured (2026-12-27).** Eight logged games were played as him, all at
Online speed, where the 300, 500 and 700 are 150, 250 and 350:

| What he took | Paid |
| --- | --- |
| six conquered cities, with Steel (`civvis-t12-20261214T030002Z`, turns 182 to 216) | 350 each |
| a camp without Metal Casting, and one with it (`civvis-t12-20261215T181913Z`, turns 54 and 134) | 175 and 275, of which 25 are the camp's own |
| a Free City that joined by its Loyalty (`civvis-t12-20261214T030002Z`, turn 96) | nothing |
| Bologna, which Stamford Raffles annexed (`civvis-t12-20261215T181913Z`, turn 189) | nothing |

It is 700 with Steel and not 900, as the 200 of Metal Casting is for a player without Steel
(`REQUIRES_PLAYER_HAS_NO_STEEL`). His fights with Barbarians list "+5 Advantage vs.
Barbarians", and +10 with Discipline.

**The Varangian Harald's levies are measured (2026-12-27).** All 27 levies of three games cost
a quarter of what the army's units cost to build at the game's speed
(`civvis-t11-20261213T120847Z` has 12 of them; Online speed, 20 to 100 Gold).

**Victoria's soldier and Trade Route are measured (2026-12-27).** In four games five cities
were founded as the first on a continent not her home's. Each brought one Trade Route and one
melee unit on its own tile at once: a Musketman with Gunpowder, a Man-at-Arms before it. One
Man-at-Arms came to a player with no Iron at all, so the resource is not asked for. A
conquered city brings neither (Mikisiw-Wacîhk, `civvis-20261102T142440Z`, turn 181: its Trade
Route is its Market's). Gathering Storm deletes the base game's rows, which gave a unit in
every such city.

**From the rows and the text alone,** as no logged game shows it: which land unit is "the
strongest", where more than one class would do.

**What a levied unit's kill pays the Varangian (2026-12-27).** Half the Strength of the
unit killed, in Faith, Science and Culture each, at the speed of the game and cut to a whole
number. In 14 logged games of his two levied units killed one between two looks of the same
turn: a Musketman (55) paid 13 Faith and 13 Science on Online, a Hwacha (45) 11 Culture.
CIVVIS pays the same.

**Victoria's Royal Navy Dockyard brings one ship, the strongest she knows (2026-12-27).** In 3
logged games of hers the 9 she built each had a new ship standing on them the same turn. The
44 that other English leaders built had none. It is the ship with the highest Combat or Ranged Strength
among those whose technology is in, whatever it needs: a Submarine (75) before an Ironclad
(70) with no Oil in stock, and a Missile Cruiser (90) before a Destroyer
(85). CIVVIS picks the same one in all 9.

**Harald's raids were on both Haralds.** Raiding with melee ships, and Science
and Culture from pillaging, are rows of `TRAIT_LEADER_MELEE_COASTAL_RAIDS`,
which the Varangian does not have.

**A Stave Church pays the Varangian 1 Influence a turn (2026-12-27).** Under Theocracy
with five of them two Envoys came every 7 or 8 turns, where 5 Influence a turn toward 75
takes 15. Of 60 gaps between two such payments in his games, 13 fit only with the Influence
of his Stave Churches and none fit only without it; 4 fit both, and 43 have Envoys from
quests among them. CIVVIS paid him nothing for one.

## Governed and captured cities (2026-12-24)

Seven rows of three civilizations and one leader that the engine did not have.
The logged games are the 60 live ones of 2026-12-22.

| Row | What it does | Seen in a logged game |
|---|---|---|
| `TOQUI_DOMESTIC_LOYALTY` 4 | Mapuche cities within 9 tiles of one with their Governor gain 4 Loyalty a turn | yes |
| `TOQUI_FOREIGN_LOYALTY` 4 | other players' cities in that reach lose 4 | no |
| `TRAIT_CAPTURED_LOYALTY` 4 | cities the Ottomans did not found gain 4 a turn | no |
| `TRAIT_CAPTURED_NO_POPULATION_LOSS` 100 | a city the Ottomans conquer keeps its Citizens | no |
| `SULEIMAN_GOVERNOR_POINTS` 1 | a Governor title with Gunpowder | yes |
| `TRAIT_SATRAPIES_POLITICAL_PHILOSOPHY_TRADE_ROUTE` | Persia has one more Trade Route with Political Philosophy | yes |
| `TRAIT_SATRAPIES_IMPROVED_ROUTE_LEVEL` 1 | a road laid on Persia's land, whoever lays it, is one level better | yes, see "A Military Engineer lays roads for a charge" |

**Toqui**, `civvis-t11-20261222T130308Z`: Magnus was assigned to the capital on
t32 and established on t36. On t32, not t36, the capital went from 20 to 32 (8
for the Governor, 4 for Toqui), and the two other cities from -1.36 to 2.64 and
from 9.03 to 13.03. The Governor's second posting, on t69, came a turn after
the capital fell, with the pressures moving too, so it measures nothing. The
rows are `OncePerCity`, so two Governors in reach count once for each player.

**Suleiman**: his Governor points went from 7 to 8 on the turn of Gunpowder
(t125). Five other Gunpowder turns in games of Trieu, Jayavarman and Laurier
brought none.

**Persia**: the Trade Route capacity went from 1 to 2 on the turn of Political
Philosophy in both Persian games, Cyrus on t45 and Nader Shah on t37, with no
Market or Lighthouse.

**The Mapuche also teach their units** (2026-12-25): one trained in a city with an
established Governor earns 10% more experience, or 30% if another player founded
the city (`TOQUI_GOVERNOR_UNIT_EXPERIENCE` and its `_NOT_FOUNDED` twin). Carriers,
robots, monks and the Nihang are not on the rows' lists.

Not modelled: the AI's own forecast of what a captured city will weigh still takes
a quarter of its Citizens off for the Ottomans.

## The Grand Vizier (2026-12-25)

Suleiman's trait brings an eighth Governor, Ibrahim (`TRAIT_LEADER_SULEIMAN_GOVERNOR`),
whom we did not have. He is in `data/governors.json`, `unique_to` the Ottomans; the
Suleiman of the second persona goes without him. He settles in three turns, as
Victor does (`TransitionStrength` 150).

| Title | What the row says | Where |
|---|---|---|
| Pasha (his first) | +20% Production toward military units | his city |
| Head Falconer | +5 Combat Strength | the player's units fighting in his city's territory |
| Serasker | +10 Combat Strength attacking a City Center or an Encampment | the player's units within ten tiles of his city |
| Khass-Oda-Bashi | half an Alliance Point more a turn | posted in an ally's Capital |
| Capou Agha | the host's Grievances fall by one more a turn | posted in a foreign Capital |
| Grand Vizier | none of the host's cities press on the player's Loyalty | posted in a foreign Capital |

**Who may be sent where** is one rule now, `Game::may_post_governor`
(`src/game/governor_posts.rs`). `AssignCityState` is Amani's and Ibrahim's,
`AssignToMajor` Ibrahim's, for a Capital. The game's own chooser
(`GovernorAssignmentChooser.lua`) lists only players that have been met, and a city
that is not revealed is refused (`LOC_GOVERNOR_CANNOT_ASSIGN_TO_UNREVEALED_CITY`).
Two things were wrong before:

- Amani could be sent to a city-state the player had not met or seen, and the AIs'
  own list held those too. They now choose among the ones the rule allows.
- The list of actions held a player's own cities alone, so on the page she could
  not be sent to a city-state at all. It now holds every city the rule allows.

"All Governors appointed" counts the seven everybody may have, for Suleiman too: the
library passes over a governor with `AssignToMajor` (`614124`).

**War sends Amani home** (2026-12-28). In 1,588 recorded games a war reached the
city-state she was posted in 25 times, each time through its Suzerain (the player's own
Envoys were still there, and a declaration takes them). On the first look of the war she
had no city every time (`city` -1), established or still on her
way, with no turns out of office, and most often she was in another city by the next
look. CIVVIS left her there, and with Puppeteer she is four Envoys by herself: a player
could lead a city-state they were fighting. `Game::recall_governors_from_enemies` takes
her out at a declaration and at both ends of a turn, where a new Suzerain can bring the
war. No recorded game shows a war declared on her host itself, where she is taken to leave
as well, or whether the turns she has served are kept, as they are on any other
departure. The Emissary of the league rules leaves the same way, by analogy.

🟡 Not known, and no logged game shows it: what becomes of him when war breaks out
with his host, a major civilization (he stays, and may not be sent there anew); whether
Head Falconer works in the land of a foreign Capital (here it does not); whether his
8 Loyalty does anything abroad (here nothing). The AIs do not appoint him: which
titles they take is a matter for the tested genes.

## Macedon's conquests and Arabia's Prophet

Rows of the shipped database that no rule of ours read. Nothing here is
measured against a live game except where it says so.

**Macedon**, `TRAIT_CIVILIZATION_HELLENISTIC_FUSION`. Conquering a city that is
not a Free City brings a Eureka each for its Encampment and its Campus and an
Inspiration each for its Holy Site and its Theater Square. A replacement
district counts as the one it replaces, and one the conqueror cannot build yet
counts too, because the city keeps it. The rows have the
effect of a tribal village (`EFFECT_ADJUST_PLAYER_RANDOM_*_BOOST_GOODY_HUT`), so
each boost is a random one of the earliest era with any left. Not seen live:
Alexander conquered no city in the logged games of 2026-12-22. (The city with a
Campus he regained on t109 of `civvis-t11-20261222T204318Z` came back through Loyalty,
undamaged.)

**To World's End** (Alexander). `TRAIT_TOWORLDSEND_NO_WAR_WEARINESS` is -100%
of all war weariness: that same game shows none on any of its 22 turns at war,
where six other logged games show it on 42 to 91 of their turns. It is one part of a
sum (see "War Weariness").
`TRAIT_TOWORLDSEND_HEAL_ON_WONDER_CAPTURE` heals every military unit when he
conquers a city with a World Wonder. A Free City's Wonder counts, because that
row has no such exception.

**Arabia**, `TRAIT_CIVILIZATION_LAST_PROPHET`. When the last but one Great
Prophet is claimed and Arabia has none, the last comes to it. Religions founded
and Prophets not yet used both count as claimed. Each foreign city that follows
its religion pays 1 Science, to the player and not to a city, as a founder
belief does.

**Righteousness of the Faith** (Saladin the Vizier). Anybody buys the worship
building of his religion at a tenth of its Faith
(`TRAIT_RELIGIOUS_BUILDING_DISCOUNT`, 90). In his own cities it adds 10%
Science, Faith and Culture, in the one additive sum with the other percentages.
A pillaged one adds nothing. Saladin the Sultan has neither.

The Sultan's doubled flanking and support are in "Five leaders only a live game
meets". **Not modelled:** any use the planner could make of these rules beyond the
yields and prices it already reads.

## What five more civilizations are given

More shipped rows that no rule of ours read, from an audit another agent left on
#9137. None of these has been seen in a live game: they follow the rows and the
in-game text.

| Row | What it does |
|---|---|
| `TRAIT_(CIVIC, TECHNOLOGY)_BOOST_WONDER_ERA` 1 | China: a random Eureka and Inspiration of a Wonder's era when it is finished |
| `TRAIT_FREE_TECH_BOOST_WRITING` | Phoenicia: the Eureka of Writing, here with the capital, before which nothing is researched |
| `TRAIT_COASTAL_CITIES_FULL_LOYALTY` | Phoenicia: a coastal city it founded on its capital's continent stays at 100 Loyalty |
| `TRADE_ROUTE_GOVERNMENT_DISTRICT` and `_TIER_1` to `_3_BUILDING` 1 | Dido: a Trade Route for the Government Plaza and one for each building in it |
| `TRAIT_GREAT_SCIENTIST_UNIVERSITY_MODIFIER`, `TRAIT_GREAT_ENGINEER_FACTORY_MODIFIER` 1 | Sweden: a point from each University and each Factory |
| `TRAIT_GREATPERSON_FAVOR_MODIFIER` 50 | Sweden: 50 Favor for a Great Person "on Standard Speed", so 25 on Online, as other one-time payouts |
| `BYZANTIUM_GREATPROPHETPOINTS` 1 | Byzantium: a point from each city with a Holy Site |
| `TRAIT_LINCOLN_INDUSTRIAL_ZONE_LOYALTY` 3, `_FREE_MELEE_UNIT` | Lincoln: 3 Loyalty in a city with an Industrial Zone, and a melee unit with the district and with each building in it. The unit has 5 Combat Strength more and needs no resource to maintain (`ABILITY_LINCOLN_MELEE_UNITS`) |

A pillaged University, Factory, Holy Site or Plaza pays nothing. "Coastal" is any
water beside the City Center, as elsewhere in the engine.

Dido's move of the capital is in "Where the Palace goes when a Capital falls", and
her embarked Settlers' Movement and free landing are in `game/movement.rs`. Bolivar's Comandante Generals and Lincoln's Plantations are in
"What Kupe, Bolívar and Laurier were never given".

## The rest of eight leaders' abilities (2026-12-24)

`game/leader_remainders.rs`. Each of these was missing, or given to the wrong
leader, while the rest of the same trait was in.

| Row | What it does | Seen in |
|---|---|---|
| `TRAIT_LEADER_FAITH_KILLS` 50 | Tamar: Faith for half the Strength of what a unit of hers kills | 12 games: 215 kills by units paid, 20 by cities paid nothing |
| `LEVY_MILITARY_TWO_FREE_ENVOYS` 2 | Matthias: two Envoys with the city-state he levies | 8 of 9 levies; the ninth added none |
| `LEVY_UNITUPGRADEDISCOUNT` 75 | Matthias: a levied unit upgrades for a quarter | 15 levied units in 60 games |
| `TRAIT_ADJUST_INQUISITOR_CHARGES` 1 | Philip II: four charges, not three | 6 of 6: 4, and 5 from a city with a Mosque |
| `JANISSARY_LOSE_POPULATION_IN_FOUNDED_CITIES` -1 | Suleiman: a Janissary costs its city a citizen | 47 of 47 in cities of three or more |
| `TRAIT_EARLY_OCEAN_NAVIGATION` | Norway: Ocean with Shipbuilding for embarked units too, not only ships | 4 games |
| (Sailing and Shipbuilding) | Kupe starts with both | 9 of 9 first turns |
| `TRAJANS_COLUMN_TRAIT` | The free Monument is Trajan's, not Rome's | 5 games of Trajan with it, 5 of Caesar without |

**The upgrade share comes after everything else.** A Field Cannon Corps costs
Matthias 430 Gold, or 105 levied. An Army costs 645, 320 with Force
Modernization, and 80 levied with the card. So the quarter multiplies what the
card left. Resources are cut the same way and rounded *down*, where an ordinary
bill rounds up: 10 Niter becomes 2, 5 becomes 1, 1 becomes none.

**A city of two keeps both citizens.** All five Janissaries that such a city
trained or bought left it at two. The rows do not say so. An upgrade into a
Janissary costs nobody (6 of 6).

**Every civilization's Inquisitors had too few charges.** A Mosque gives them one
more and a golden Exodus of the Evangelists two, as it does Missionaries and
Apostles: the shipped rows name all three. Of 90 Inquisitors in 44 games, Philip's
left out, 86 had 3 with neither, 4 with a Mosque, 5 with the dedication and 6 with
both; the other four, all Peter's, are unexplained. Ours always had 3, because the
bonus asked for a unit that spreads. Hagia Sophia's charge comes from its row;
none of those games had it.

**From the rows and the text alone:** Gorgo's Culture for kills
(`UNIQUE_LEADER_CULTURE_KILLS`, the same effect as Tamar's); that Philip's
Inquisitors remove all of the other religions (75 and `TRAIT_INQUISITORS_FULL_EVICT`
25); healing after acting on a Pā (`TRAIT_MAORI_PA`); and that the 5% Culture for each
city-state is Pericles's and not Gorgo's.

## Only one Teddy Roosevelt has Rough Riders (2026-12-27)

`LEADER_UNITS` in `src/game.rs`. The Rough Rider hangs on a leader, and
`TeddyRoosevelt_RemoveData.xml` takes it from `LEADER_T_ROOSEVELT` for the second persona.
What the cities of each leader of America were offered, in the 33 logged games that got
that far:

| Leader | Rough Rider | Cuirassier |
|---|---:|---:|
| Teddy Roosevelt (Rough Rider) | 3,458 city-turns | 0 |
| Teddy Roosevelt | 0 | 1,174 |
| Abraham Lincoln | 0 | 2,919 |

CIVVIS gave them to both Roosevelts on a live board. In its own games, where Lincoln leads
America, it gave them to him, because no leader is named there.

## Sundiata Keita's Writings, and what he pays for Great People (2026-12-27)

`game/leader_great_works.rs`. Of the four rows of `TRAIT_LEADER_SUNDIATA_KEITA` only
the two Writing slots of his Markets were in. Mansa Musa has none of them.

| Row | What it does | Logged |
|---|---|---|
| `SUNDIATA_KEITA_GREAT_WORK_GOLD_WRITING` 4 | 4 Gold more for each Great Work of Writing | 686 of 686 city-turns, 46 of them in cities he took |
| `SUNDIATA_KEITA_GREAT_WORK_PRODUCTION_WRITING` 2 | 2 Production more for each | the same 686 |
| `SUNDIATA_KEITA_PURCHASE_GREAT_PEOPLE` 20 | a Great Person costs 20% less Gold, and as much Faith as ever | 85,259 of 85,259 prices |

The game holds the 20% as 51 parts of 256 and rounds what is left up: 650 Gold
becomes 521 and 455 becomes 365. In 160 games of other leaders 216,713 prices were the
full 200 and 15 a point.

## First Emperor is Qin's, and his Builders work on Wonders (2026-12-25)

`game/leader_remainders.rs`. `FIRST_EMPEROR_TRAIT` belongs to `LEADER_QIN` alone. We
gave its extra charge to all of China. In 25 logged games, five for each leader, the
Builders first seen by turn 60 had:

| Leader | Builders | Charges |
|---|---:|---|
| Qin (Mandate of Heaven) | 22 | 4 on 21, 5 on one |
| Qin (Unifier), Yongle, Wu Zetian, Kublai Khan of China | 89 | 3 on all |

The other row, `TRAIT_BUILDER_WONDER_PERCENT` 15, was missing. A Builder of Qin's on
the site of the Ancient or Classical Wonder its city is building now spends a charge
for 15% of the cost, at most once a turn for each Builder, and the last charge can
finish it. The Wonder's era is the one of its technology or civic, and the command's
`MaxEra` 2 is the Classical Era.

**From the rows and the text alone:** the 15%. No logged game has used the command,
and the live bridge does not send it yet, so a live seat never plans on it. A
simulated seat takes the job from a tile away, when the share is worth more than the
charge and than a turn of the city's own Production, as an Aztec one does for a
district.

## Four percentages belong to the empire, not to its cities (2026-12-25)

`game/empire_percent.rs`. International Space Agency, Collective Activism and Pericles's
Surrounded by Glory (5% for each city-state under us) and Antananarivo (2% Culture for
each Great Person, up to 30%) are `EFFECT_ADJUST_PLAYER_YIELD_MODIFIER_PER_TRIBUTARY` and
`..._PER_EARNED_GREAT_PERSON`: effects on the player. We added them to each city's sum of
percentages, so they did not multiply the cities' other bonuses, nor Raj's income.

The game shows (cities + Raj) x (1 + percent). From 110 logged games, on every turn with
one of the four:

| Percentage | Turns | Exact |
|---|---:|---:|
| Antananarivo | 387 | 386 |
| Pericles | 173 | 173 |
| International Space Agency | 30 | 30 |
| Collective Activism | 19 | 19 |

The one miss is the turn a Raj was slotted, before it pays. `civvis-20261223T054123Z`,
turn 142: 130.1 Culture from cities and 10 from Raj came to 182.137 at 30%.

`live_divergence` now compares the seat's own Science, Culture and Faith
(`board_empire_*`), taking each city's figure from the game. Before, it compared only
cities, so a rule of this kind could not show. In the 24 games of the 110 with the most
such turns, city Culture that agrees to 0.05 went from 93.5% to 98.7% of 28,905
city-turns, and Science from 95.3% to 96.2%. The game does not export how many Great
People we have earned. Since 2026-12-26 a mirrored board counts those the log says we
used and those still on the map, for Antananarivo's share.

**From the rows alone:** that two of the four add up and do not chain, and that they
count a founder belief's Science and Culture as they count Raj's.

## What the Statue, Stonehenge and Forts give (2026-12-24)

From a comparison of every building, Wonder, unit promotion and city-state row in
the database the game loads with what the engine does. Promotions and city-states
had no difference. These did:

| Rule | Shipped | CIVVIS had |
|---|---|---|
| Statue of Liberty | no Settler: `Expansion1_Expansion2.xml` deletes `STATUELIBERTY_GRANTSETTLERS`, and the Gathering Storm text names none | 2 Settlers |
| `STONEHENGE_ALTERNATE_GRANT_APOSTLE` | an Apostle for a player who can earn no Great Prophet | nothing |
| Chancery | Influence, and Science for a caught Spy | also 1 level of spy defense, which only the Consulate has |
| Fort, Great Wall | 4 Defense Strength and 2 turns of fortification at once | the strength only |
| Alhambra | the same as a Fort | the strength only |
| Mont St. Michel | 6 Defense Strength and 2 turns of fortification (`Buildings.DefenseModifier`, `GrantFortification`) | nothing |

**The Statue.** In six logged games our seat finished it, and in none did the
number of its Settlers change.

**Stonehenge.** Thirteen logged games finished it, and one rule fits them all. The
Prophet comes first, if one can still be earned. If none can after that, the one
just received included, an Apostle comes too, provided there is a religion for it:
the city's majority, or else the player's own. So a city that already followed a
rival's faith brought both (t93, t140 and t141 of three games), a founder got the
Apostle alone (t61, t102), a seat too late for any Prophet got an Apostle of its
city's Sikhism, and seven cities without a religion got none.

The fort rows were read from the database and the in-game text; what the logs say of
them is in the next section.

## Only a unit told to fortify digs in (2026-12-26)

CIVVIS fortified every land soldier that had done nothing, 3 Defense Strength the
first turn and 6 from the second. The game does it for an order alone: Fortify, Alert
and Fortify Until Healed. Skipping the turn is not one. Our own soldiers that kept
their tile from one turn to the next, in 1,500 logged games, by what they were doing
at the last reading of the turn:

| Activity, with all its Movement and no blow struck | Fortify turns before and after | Soldiers |
|---|---|---:|
| Turn skipped (`hold`) | 0, 0 | 5,504 |
| No order (`awake`) | 0, 0 | 28,879 |
| No order (`awake`) | 0, 2 | 11,477 |
| Told to fortify (`operation`) | 1, 2 | 112,409 |
| On alert or fortified before (`sentry`) | 2, 2 | 302,807 |

The third row is orders given after that last reading: Fortify counts 1 at once and
the next turn makes it 2, so no soldier could reach 2 by standing still. Another 614
without an order read 1 afterwards; what they did in between is not known.

Three more differences in the same count, all read in the library, whose every writer
of a unit's fortify turns was followed:

- A Fort, the Great Wall, a Pā, an Alcázar, the Alhambra and Mont St. Michel fortify a
  unit when it steps onto the tile, and when the improvement is built under it. CIVVIS
  gave it again at the start of every turn, so a unit that struck from a Fort had it
  back one turn later. An attack or a move ends it, and standing there does not bring
  it back.
- A religious unit that attacks loses it too.
- A unit that marches with its partner gives up its own.

The logs bear out the first point. In 350 games 525 soldiers that had just walked onto
such a tile read 2, and still did a turn later. Of 41 that had fought from one, 36 read 0
before the turn passed and 0 after it. The Wonders have to be finished: on our own Mont
St. Michel and Alhambra, 80 of 82 soldiers that had not fought read 2 once the Wonder
stood, and 15 of 16 read 0 while it was being built. (An earlier count here looked for the
improvements in the wrong field of the log and saw only the Wonders.) The other two
points rest on the library alone.

The computer players were written while an idle soldier dug in by itself. At the end of
its turn each now orders Fortify for the soldiers it gave nothing to do
(`Game::fortify_idle_soldiers`), as a player does. A planner's own copy of the board and
a mirrored live board are left alone. The August screen that found this order worth
nothing (`docs/eval/2026-08-18-fortifying-the-idle-half-is-worth-nothing-and-so-is-founding.md`)
compared it with a simulator that gave the same for free.

## Spy missions: one roll of three dice, and what follows it

Read on 2026-12-24 from the `spy_mission_result` events of 342 live games, all
at Online speed. Of 2,920 offensive missions by our own Spies, 2,917 were
matched to the odds the mission menu quoted when they began.

**The outcome.** The undetected threshold is `UnitOperations.BaseProbability`
less the Spy's effective level. One roll of three six-sided dice against it gives
all six results of `EspionageResultTypes`:

| Roll, against the threshold | Result |
|---|---|
| at or above | success, undetected |
| 1 to 2 below | success, must escape |
| 3 below | failure, undetected |
| 4 to 5 below | failure, must escape |
| 6 to 7 below | captured |
| lower | killed |

The menu quotes success and failure separately, and both quotes equal these
bands to 1/256 at every threshold from 9 to 18. The last two rows are fitted to
outcomes. However good the Spy, a 7 must still escape, a 6 or a 5 fails, a 4 is
captured and a 3 is killed.

| Threshold | Missions | Seen (in table order) | Expected |
|---|---|---|---|
| 13 | 155 | 52, 33, 21, 29, 10, 10 | 40, 37, 19, 33, 18, 7 |
| 12 | 289 | 104, 74, 28, 44, 31, 8 | 108, 72, 33, 48, 21, 5 |
| 11 | 768 | 375, 169, 81, 97, 38, 8 | 384, 185, 75, 89, 32, 4 |
| 10 | 585 | 352, 119, 52, 41, 18, 3 | 366, 125, 41, 43, 8, 3 |

The engine rolled success alone, then 25% or 70% for being detected, and never
captured or killed a Spy without an escape first.

**The escape.** A second roll must reach `ESPIONAGE_ESCAPE_BASE_CHANCE` (10), less one
for each level gained and four for Ace Driver, and four more when the police wait at the
way out the Spy took (`ae5ae0` in the shipped library). The two rolls just short of the
needed one are captured and the rest killed. A Counterspy changes nothing: the game passes
none.

**Where the police wait (2026-12-27).** They go through the rows of `Districts` and pick one
that the city has finished, each as often as 5 less its `TravelTime` (`ae7d54`): City Center
1, Commercial Hub 2, Harbor 3, Aerodrome 4. "Has" is `HasDistrict` with replacements
(`2e0b8c`, `6c3df8`), and that works both ways: a plain Commercial Hub also answers to the
Suguba's row, and a plain Harbor to the Royal Navy Dockyard's and the Cothon's. So a
Commercial Hub weighs 4 and a Harbor 9 (a Dockyard or a Cothon 6, for neither replaces the
other), but a Spy only meets the police in the one row it leaves by. On foot it meets them always where there is only a City Center, 1 time in 5 beside
a Commercial Hub and 1 in 18 where all four stand. CIVVIS counted each district once.

**The way out is the player's to choose (2026-12-27).** The turn cannot end before a
detected Spy has been told how to leave the city (`EspionageEscape.lua`): by plane from
the Aerodrome, by boat from the Harbor, in a vehicle from the Commercial Hub or on foot
from the City Center, whichever are finished, pillaged or not. The Spy is home after the
`TravelTime` of the way it took: 1, 2, 3 or 4 turns, which game speed does not shorten
(426 of 510 of our own Spies, which always go on foot, took exactly 4). The popup says that
on foot is always the safest.

A computer player's Spy takes any of the city's four districts at random, and one that is
still being built is as good to it (`b04898`, "Spy EscapeRoute"). The police never wait there.

Failed missions of rival Spies in our own cities, whose exits we know, in 3,967 games without
a mod that changes rules. In brackets, how well each idea explains them (log-likelihood, less
negative is better):

| Finished exits | Spies | Escaped | This rule | On foot, each district once | At random, each district once |
|---|---:|---:|---:|---:|---:|
| City Center alone | 320 | 78 | 72.5 | 72.5 | 72.5 |
| the same, with another being built | 48 | 27 | 22.2 | 11.0 | 22.2 |
| and a Commercial Hub | 627 | 356 | 353.8 | 344.2 | 296.2 |
| and a Harbor | 42 | 31 | 25.3 | 24.3 | 19.5 |
| all | 1,262 | 626 | 612.7 (-782.4) | 601.0 (-797.8) | 539.0 (-799.7) |

Our own Spies leave on foot. Of 138 seen in a city with a City Center alone 32 got away,
where the rule expects 31.5, and of 265 in a city with more exits 165, where it expects 171.0.

CIVVIS sent every Spy out on foot. Now a person is asked, in the corner beside the End
Turn button and on the Espionage screen (`Action::SpyEscape`, `game/espionage/way_out.rs`),
and learns at once whether the Spy got away. With one way out there is nothing to ask, and a
turn that ends without an answer sends the Spy out on foot.

A mission that succeeds gives the Spy its level at once (`ae75a8`, called by each
mission's end), so it has the level when it runs. Siphon Funds, Steal Tech Boost and
Great Work Heist give it after the escape (`ae7fa8`). CIVVIS let every Spy run at its old
level.

**A city-state takes no prisoners.** Where the roll says captured, in the mission or in
the escape, and the city is a city-state's, the game kills the Spy instead (`2d97d4`,
`ae7988`). Here the city-state held it for good. That is from the library alone.

**A Counterspy** takes `EnemyProbChange` 3 levels off an intruder and one more for each
level it has gained (`ae82ac`); we charged a fresh one 4. Fabricate Scandal has no such
columns, so a Counterspy does nothing there. Seduction's 2 levels are for the six
missions its rows name, not for Foment Unrest, Neutralize Governor or Breach Dam, though
its text names no exception. Surveillance adds one level at the post and beside it, as
its text says.

**What a catch does to it (2026-12-27).** A Counterspy that catches a Spy at its mission
gains a level, goes back to the City Center and waits there for a new order (`ae7244`):
26 of 26 in 1,000 logged games. Whoever is caught on the way out is the police's catch
(`ae7810`): the Counterspy gains nothing and stays at its post, both times it was seen.
CIVVIS gave it a level in both cases and left it on duty. The defender's Science for a
lost Spy is paid either way.

**What a Chancery pays for it (2026-12-27).** `CHANCERY_COUNTERYSPY_SCIENCE` is 50 Science
for each level of the lost Spy at Standard speed: the library scales the amount as it does
costs (`6c3aac`, `ade784`), halves and all. The logged games are Online. In 189 of their
turns our seat held a Chancery, caught a Spy and kept to one technology with none learned;
the progress beyond the turn's Science was 25 a level in 115, 25 for one level less in 26,
50 a level in 5. CIVVIS paid 50 at every speed.

If several could answer, the first in the owner's list of units does, whoever is best
(`ae4da8`); CIVVIS took the best. 🟡 A Spy joins the list when it arrives, in the place of
a unit lost before or at the end. Here the first to have arrived answers.

**Travel.** Distance does not matter: the destination's best way in does, by
`Districts.TravelTime` (Aerodrome 1, Harbor 2, Commercial Hub 3, City Center 4)
shortened by game speed, plus the time to settle in abroad. Over 1,246 trips the
usual time was 3 turns to a city with none of the three (213 of 295), 2 with a
Commercial Hub (167 of 209) or a Harbor (132 of 174), and 1 with an Aerodrome
(326 of 417). Only Online speed was seen.

Settling in abroad is the 3 `Turns` of `UNITOPERATION_SPY_TRAVEL_NEW_CITY`, under game
speed like the journey: 1 at Online, 2 at Quick, 3 at Standard, 9 at Marathon (`ae884c`,
2026-12-27). CIVVIS had 1 at every speed. Disguise and, in a Golden Age, Bodyguard of
Lies carry the same modifier (`EFFECT_ADJUST_UNIT_SPY_ESTABLISH_TIME`, 100 percent) and
take all of it off; the journey stays. CIVVIS took Disguise for a limit of one turn to
any city and gave the dedication nothing. In 660 logged games, trips to a city with no
district to come in by took the longer of the two usual times 8 times of 52 under the
dedication in a Golden Age, and 494 times of 1,130 without. 🟡 Those 8 are not explained.

**Siphon Funds** takes one more than the city's whole Gold a turn, for each turn the
mission took (`be2e34`): 506 of 511 hauls divide by those
turns, and of the rivals' hauls from our own cities, whose Gold we know, 1,227 fit with
the one and 56 without. The engine left it out until 2026-12-26, and before that took
eight turns at every speed. A mission whose reductions leave no turns still takes one,
and brought nothing all 15 times.

**When it pays, and who loses it (2026-12-27).** The haul is looked at in every turn of
the mission before the last and only grows (`be2af4`), so the city's best turn counts. A
mission of one turn has no such turn, which is why those 15 brought nothing. Where our
city's Gold changed during the mission, the best turn before the last explains 335 of 409
hauls and the last one 150.

The thief has it all at once, however little the victim owns: 247 of 947 hauls from our
cities were more than we had. The victim's treasury is left alone. The city owes the sum,
and its whole Gold a turn stays away until that is paid (`a52bb8`); the empire's rate on
the screen does not show it. The median of 310 thefts from our own cities, as a share of
the city's Gold a turn:

| Turn after the theft | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---:|---:|---:|---:|---:|---:|
| Missing from the treasury | 98% | 98% | 98% | 97% | 25% | 2% |

CIVVIS took the whole sum out of the treasury at once, and no more than was in it. A city
that changes hands owes nothing. 🟡 That last is read, not seen.

**The loot of a Spy that has to run (2026-12-27).** Gold, a technology and a Great Work
belong to their thief only once the Spy is out (`ae7fa8`), and so do the level it gains and
all else that a success brings. Caught on the way, it brings nothing, and the city loses
nothing. What the other missions break is broken before the Spy runs (`f75e64` and its
like). CIVVIS paid for all of them before the escape. Our own hauls in 330 logged games,
as the share of the haul our treasury gained:

| The mission ended | Hauls | By the same turn | A turn later |
|---|---:|---:|---:|
| Not detected | 372 | 100% | 0 |
| Detected, escaped | 63 | 0 | 101% |
| Detected, caught | 16 | 0 | 0 |

Rivals' hauls from our cities agree: nothing went missing after the 24 whose Spy was
caught.

**Grievances.** 25, only when the Spy is captured or killed, and only in peace.
With no grievances standing, the target gained them after 147 of 198 Spies lost
in peace, against 19 of 99 in war. Escaped Spies cost none (17 of 490,
below the 5% seen after undetected missions). The engine charged every detection, in war as well.

## What a Spy's mission leaves behind (2026-12-26)

`game/espionage/aftermath.rs`. Each mission is a class of its own in the installed
library; the addresses are its functions there. A fresh Spy is of level 1, in the game's
own panels too, and the level it gains by the mission does not count yet. CIVVIS counted
the levels gained, so every row that names a level was one short.

| Mission | The game | CIVVIS had |
|---|---|---|
| Foment Unrest (`f768c8`) | 15 Loyalty and 5 a level: 20 for a fresh Spy | 15 |
| Neutralize Governor (`f7864c`) | 6 turns and the level, at the game's speed: 7 on Standard, 3 on Online | 6 at every level |
| Fabricate Scandal (`f74e74`, `f75070`) | 2 Envoys and the level: 3 for a fresh Spy. The leader loses until level with the second; those who lead together lose one each; the last ones go by lot. If the others hold no more than that among them, all go | 2, from one player |
| Recruit Partisans (`f78ca4`, `f79a60`) | pillages the Neighborhood and its buildings, and rebels rise round it: two anti-cavalry units; three and a ranged one if the city was taken from somebody or has under 50 Loyalty; four and two if both (`Unit_RebellionTags`) | two beside the City Center, by the world's era; the Neighborhood worked on |
| Breach Dam (`fc26b8`, `fa83e4`) | pillages the Dam, and every district and improvement on the floodplain of each river it stands on. No flood: nothing destroyed, nobody hurt, no silt. Liang's Reinforced Materials hold, Egypt's Iteru does not | the worst flood on the first of its rivers |

The logs hold 259 of our own Neighborhoods that were whole before partisans rose there.
Every one was pillaged after, with the partisans within four tiles of it a turn later:
Pike and Shot, AT Crews or Modern AT, by what the city itself could train.

**In a city that has turned free (2026-12-26).** A Spy there would keep its whole menu, but
none is ever there: see "Spies leave a city that changes hands". The library refuses the other missions at a city-state only (`f7586c`, `f76aa0`) and
Fabricate Scandal everywhere else (`f73ac0`). CIVVIS offered it the scandal and nothing
more. Unrest there also adds 75, and 25 for each of the Spy's levels, to what the city's
tally holds for the Spy's owner (`f768c8`, `2ce5b0`), so it can decide whom the city
joins. No Spy can be sent to a Free City (`f7abac`), and none of the 30,173 places our
Spies stood in 200 logged games is one.

🟡 Among several ranged units the game's computer picks by a judgement of its own;
here the one with the most Combat Strength, then Ranged or Bombard. 🟡 What the scandal
and the Dam do is from the library alone.

**A scandal needs somebody else's Envoys (2026-12-31).** In a Rise and Fall game on Windows,
turns 366 to 421, rivals ordered 21 scandals. Civ VI refused all 11 at a city-state where the
Spy's own civilization alone had Envoys and took all 10 where another had some. CIVVIS offered
it at every city-state, so two Spies of one rival waited in Samarkand for 24 turns.

## Spies leave a city that changes hands (2026-12-27)

"Your agent has fled the city since a new empire is in power there." CIVVIS left every Spy
where it was, with its mission, against whoever held the city next: a player who conquered
the city went on siphoning their own Gold.

- **The city passes to somebody else**, by war, Loyalty or a deal (`320840`), **or is razed**
  (`8b5538`): every Spy in it, the old owner's guards and the new owner's own agents too,
  drops its mission and stands in its own capital (`ae89c0`). It may leave again the same
  turn. In 1,360 logged games this befell 170 Spies of ours with a later row to look at:
  158 stood in our capital in the next one. Of the other 12, three stood in a city that was
  not our first, four were still there for the rest of that turn, and five were off the map, on
  their way somewhere else.
- **An Alliance is signed** (`92546c`): each ally's Spies leave the other's cities. In
  656 logged games 181 Spies of ours stood in such a city when we signed: in the next row
  178 stood in a city of ours, two were gone and one was still there.
- **A Spy on its way there** turns back at its owner's next turn when the city has another
  owner by then, or is gone (`96ecc0`). 🟡 Read, not seen. An Alliance does not stop it. The
  function does ask about one, but of the city's owner with the city's owner, which is never
  so. In 34 of the 656 games 37 Spies of ours arrived in the city of a new ally, all of them within
  the 3 turns a trip takes. CIVVIS sent those home as well.

## Spies the unit list leaves out (2026-12-25)

The host takes a Spy off the map while it travels to another city, about three turns, and
while a rival holds it. Either keeps its slot. The live board counted the Spies in the unit
list alone, so it read those slots as free: in 40 logged games it would have trained a Spy
on 6,401 city readings where the game offered none, and on 793 where it offered one.

A captured Spy, in 162 logged games, no Spy travelling or in training:

| Slots not filled by the unit list | Captured before | The game offers a Spy |
|---|---|---|
| 1 | none | 491 of 633 |
| 1 | 1 | 105 of 376 |
| 2 | none | 264 of 280 |
| 2 | 2 | 36 of 215 |
| 3 | none | 50 of 50 |
| 3 | 3 or more | 8 of 138 |

The offers with a Spy captured are mostly Spies that came back; the log does not say when.

What it cost: with one slot free and three read as free, several cities were told to train
a Spy on the same turn. The game took one, and 13 cities in those 40 games built nothing.

The mod now sends both counts, as the game's own Espionage Overview makes them
(`GetNthOffMapSpy`, `GetNthCapturedSpy`). A Spy on its way counts as held. A captured one is
taken off the limit, so that a seat which wants two working Spies still trains the second.

Those games replayed, 32 of them, with both counts rebuilt from their own events:

| City readings of "may train a Spy" | Both | Ours alone | The game alone |
|---|---|---|---|
| as logged | 759 | 6,401 | 8 |
| travelling counted | 759 | 3,735 | 8 |
| travelling and captured counted | 502 | 1,276 | 265 |

The last row's 265 are Spies the rebuilt count keeps in prison for good, as the log does
not say when one comes home. The game's own list does.

## The card a government leaves behind (2026-12-24)

`Governments.PolicyToUnlock` names a wildcard card for each government of the
first three tiers. It keeps the government's own bonus and drops its percentage.
CIVVIS had the Classical Republic's only, and one section here called the other
eight the government screen's own rows. In 241 logged seats the host offered:

| Card | Seats | What it keeps |
|---|---:|---|
| Classical Republic | 27 | +1 Amenity and Housing with a specialty district |
| Monarchy | 9 | +1 Housing per level of Walls, +2 Favor per Renaissance Walls |
| Autocracy | 8 | +1 of every yield for the Palace and each Plaza or Quarter building |
| Democracy | 3 | +4 Food and Production on routes to allies and our city-states |
| Merchant Republic | 2 | +10% Gold in cities with a Governor |
| Oligarchy | 1 | +4 Combat Strength for its four classes |
| Theocracy, Fascism, Communism | 0 | +0.5 Faith a citizen and +5 Religious Strength; +5 attacking and 20% more weariness; +0.6 Production a citizen |

**Which one.** The Plaza building of a tier (`UnlocksGovernmentPolicy`) earns the
card of the last government of that tier, one card a tier. A seat that went
Monarchy, Merchant Republic, then finished its second-tier building was offered
the Merchant Republic's; one that finished the first-tier building under the
Classical Republic and then tried Autocracy was offered the Classical
Republic's only.

`src/game/government_legacies.rs` has the rule and `legacy_effects` in
`data/policies.json` the numbers, which a test holds to the governments' own.

**Finest Hour** paid 50% Production toward Modern and Atomic air units.
`Expansion2_RemoveData.xml` deletes those four rows, and the game's loaded
database has only the +5 Combat Strength.

## Cliffs: which ones there are, and what opens them (2026-12-24)

A cliff stands on one edge between a Hills plot and the sea
(`MountainsCliffs.lua:276`), and no unit embarks or lands across it.

**The live board had none.** `src/mirror/board.rs` cleared the generated map's
cliffs and said the game offers no way to read the real ones. It does: the
shipped `PlotToolTip` prints its "Cliff" line from `Plot:IsWOfCliff`,
`IsNWOfCliff` and `IsNEOfCliff`. They are now exported as `cf`, in the bits of
the river mask `rv`, and written by `apply_cliffs`.

Ordered steps between land and water, first frame of the turn, in 56 logged
seats of 2026-12-22, and whether the host walked straight across:

| Land side | Water side | Crossed | Did not |
|---|---|---:|---:|
| flat, open | open | 2,231 | 218 |
| flat, own City Center | open | 527 | 63 |
| flat, open | Harbor | 80 | 8 |
| Hills, open | open | 683 | 762 |
| Hills, own City Center | open | 169 | 19 |
| Hills, open | Harbor | 24 | 51 |

**A City Center opens the cliffs it stands on; a Harbor opens none.** Hills with
a city cross as flat ground does (90%), and Hills beside a Harbor as rarely as
any other Hills (32% v 47%). The engine had it the other way round: a Harbor
opened its edge, and a ship built in a Hills city could not cross its cliff.
Commando units and the Golden Gate Bridge still cross, as before.
`embarkation_facility_at`, the shore's Movement cost, is unchanged.

**A planned road stops at a cliff too (2026-12-26).** Every route search of ours
asked about cliffs on a unit's next step and on no later one, so a Settler or an
army was sent to a shore it could not climb, was turned down there, asked again
and was led to the same shore: in logged games of our own, Settlers moved between
two plots of water for 4 to 9 turns beside the site they were sent to. The
searches in `pathfinding.rs` and `route_avoidance.rs` ask on every step now
(`cliff_ends_road`), and so do the choice of a new city's site, the count of
ground left to settle and the choice of a landing shore.


## The road of fewest turns (2026-12-26)

Civilization VI plans a unit's road by the turns it takes: a unit told to go far goes round
hills and woods, and along roads. CIVVIS looked for the fewest tiles, whatever they cost to
enter, and its common march did not look for a road at all: it took the neighbour nearest the
goal in a straight line, and asked for a road only when none was nearer.

What that cost, on 1,386 random journeys of 4 to 15 tiles over 8 empty maps, against the
quickest road the rules allow:

| Unit | Turns over the quickest | Not there in 60 turns |
|---|---|---|
| Settler | 12% to 16% | 39 of 455, 21 of 467 |
| Scout | 19% to 22% | 35 of 463, 22 of 472 |
| Horseman | 20% to 28% | 18 of 454, 24 of 469 |
| each, by the road of fewest turns | 0% to 3.5% | none |

`Game::quickest_road` prices a step as `move` charges for it, and what a turn has left when the
next step costs more is lost. Of two roads as quick it takes the one that leaves more Movement,
then the one of fewer tiles. A unit whose next step costs more than it has left waits for the
next turn (`BasicAi::waits_for_tomorrow`), as a unit under a "move to" order does. `route_distance` counts the tiles of that road, so it can be more than the fewest.

What still counts tiles: the nearest of many places (`route_step_to_any`, `first_route_step`),
roads that keep dry or avoid danger, and `route_lengths`.

## City yields read on the same turn (2026-12-24)

`live_divergence` had compared a city's yields one turn on, with growth and moved
Citizens in every error. Its `board_*` rows compare the game's figure with ours
on the same board, no turn played. Over 40 Online games, 29,786 city-turns, the
share that matched to 0.05:

| Yield | before | after |
|---|---:|---:|
| Food | 99.5% | 99.5% |
| Culture | 99.1% | 99.1% |
| Gold | 99.1% | 99.1% |
| Faith | 98.2% | 99.1% |
| Science | 97.7% | 98.0% |
| Production | 95.3% | 97.6% |

What changed in between:

- **A Governor governs a city once established**, not on arrival.
  `REQUIREMENT_CITY_HAS_GOVERNOR` asks for it unless its row says
  `Established` 0, and only Praetorium's does. Theocracy's Faith per Citizen was
  paid on 0 of 51 arrivals and on 52 of 52 turns of establishment, Communism's
  Production on 0 of 28 and 27 of 27. The Audience Chamber and the Casa de
  Contratación read the same requirement. The 8 Loyalty does come on arrival
  (415 of 415).
- **Civil Prestige wants two titles.** Its Housing came with 19 of 19 Governors of
  two titles or more and with 0 of 12 of one title. Its Amenity followed the same
  line, 25 paid and 12 not.
- **James Watt's 2 Production stay in the Factory's own city.** A city takes the
  better of its own Factory with them and the best other one in reach without
  them. We had added them after that choice.
- **Johannesburg** counts improved, unpillaged resource types. The one under the
  City Center is not improved: left out on 158 of 158 city-turns.
- **Hildegard of Bingen's Holy Site** pays its Faith adjacency in Science too, with
  Scripture's doubling: equal on 78 of 78 turns.
- **The live board's first turn** dropped cards. It trimmed the deck to the
  government's slots before any city stood, so the slot of a Potala Palace, an
  Alhambra, a Big Ben or a Forbidden City counted as none.

What is left is mostly in the reading:

- A log that resumes a game (`-cont`) does not hold the people retired before it,
  such as Isaac Newton with 2 Science on each University.
- Kilwa Kisiwani's 15% toward the item in production is inside the game's
  Production figure, and in ours since 2026-12-27 (next section).
- A district project is paid on all the Production banked that turn, what the last
  item left over included, and shows it a turn later. Solikamsk banked 20 of Holy Site
  Prayers with 14 Production and was paid 2.9, then 2.0 a turn. We pay so too
  (`Game::project_work_this_turn`).
- **Not copied: Kilwa Kisiwani's bonus wears away in the game.** The library keeps
  the 15% in 256ths and cuts downward both when it gives the bonus (38) and when
  it takes it back (39), so each time the owner loses and regains the suzerainty
  one 256th stays missing. In nine of 330 logged games the city's text shows it: 15
  at first, later 14, 13 or 11 while the bonus is held, and -1 to -5 while it is
  not. We give 15% and nothing.
- **Not copied: a ship on no plot.** In 350 logged games three new ships (two
  Missile Cruisers, one Aircraft Carrier) are listed at (-9999, -9999) until the
  log ends. They can do nothing, and the game still charges their upkeep. We leave
  them off the board, so Hammurabi's unit upkeep reads 6 to 12 Gold low from turn
  227.

## A percentage for every unit, building or district (2026-12-27)

A card such as Agoge speeds the units it names: the city's Production is worked out
first, and the percentage raises what goes into the order. A row that names *any* unit,
building or district is different. The library keeps it on the city and adds it to the
city's own percentages while such an order is being made (`2f8b28`), and the city's ledger
has a line for it: "+15% towards buildings and wonders".

| Row | For | |
|---|---|---|
| Kilwa Kisiwani, Militaristic city-states | units | 15% in its city, 15% more in all with two |
| Kilwa Kisiwani, Industrial city-states | buildings, wonders and districts | the same |
| City Patron Goddess | districts, in a city without a specialty district | 25% |
| Dido | districts, in the city with the Government Plaza | 50% |
| Mali | units | -30% |
| Mali | buildings, not wonders (`IsWonder` false) | -30%, but in a second field that the ledger does not read, so it stays a speed |

CIVVIS had only Mali's units so. The others multiplied what Amenities, Loyalty and the
government had made of the Production: a city at -10% with Kilwa's 15% made 103.5% of its
base where the game makes 105%, and one at +20% made 138% where the game makes 135%. Of
116 logged city-turns with Kilwa's line and another percentage, 104 can tell the two apart
and all 104 fit the sum. No logged game of ours has the Goddess or Dido's Plaza; they use
the same effect (`EFFECT_ADJUST_ALL_DISTRICT_PRODUCTION_MODIFIER`) and the same field.

A live board also counted Kilwa twice. It takes the city's Production from the game, where
the 15% is in it already, and the order's speed added it again.

## What a repair costs (2026-12-26)

The city menu lists what is pillaged at its whole price with three quarters of the work
done (`PILLAGE_BUILDING_REPAIR_PERCENT` is 25). First sight of each repair in 500 logged
games:

| | A quarter left, rounded up | Partly done by then | The whole price |
|---|---:|---:|---:|
| a building, in a city whose center no nuclear strike had hit | 5,281 | 63 | 6 |
| a building, in a city whose center one had hit | 59 | 56 | 348 |
| a district, either way | 3,689 | 150 | 3 |

**A nuclear strike takes the three quarters away.** The shipped library pillages each
building of a struck tile as anybody would and then cancels the city's work on it
(`2b9b54`, called from `37bccc`), and three quarters of a repair is such work. Of the
buildings that broke on the turn the center was hit, 187 asked the whole price and 6 a
quarter; we did not see where those six stood in the blast. A building that was already
pillaged loses its share as well: 19 readings. Five of the six in the first row stood in
a district that was hit on its own, in Bangalore and Pasargadae; the sixth, a Shrine in
Tyre, we cannot explain. A ruined Wonder at its full price is the same rule. The strike
also empties the whole production list of a city whose center it hits (`2a90c4`). In a
city that changes hands every pillaged building is three quarters done again (361 of
362).

**A district's price is the one it was placed at**, not what a new one would cost: in all
2,736 repairs of districts that we had seen under construction, 37 of them in cities we
had taken.

**And so is the city's next one of the kind (2026-12-28).** A city may have several
Neighborhoods (Mbanzas), Dams and Canals. While one stands, the menu asks for the next what
that one was placed at, however far the technologies have come: in 640 logged games 87,500
offers did, nearly all of them while another city paid more. The other 1,048, in 28
cities, asked 1 to 5 more than the last price we had read before the first was placed.
When the sea has taken a city's only Neighborhood, today's price counts again. A city that is taken keeps the price its former owner had: of 2,022 such
offers 2,021 were not the price of a city without one, and from one turn to the next it
never moved. CIVVIS asked today's price for each, up to 270 Production where the
city pays 141.

CIVVIS asked a quarter of the price on the first turn for every repair and cut it down:
7 for a Monument on Online, and not 8.

## A one-off project is run in one city at a time (2026-12-26)

`Projects.MaxPlayerInstances` is 1 for the four launches, the Manhattan Project and
Operation Ivy. The game counts what another city has at the head of its queue. On 512
logged city-turns one of our cities was at work on a launch while another had a working
Spaceport, and its menu never offered that launch. CIVVIS looked at the finished ones
alone, so two cities could build one satellite, and the second paid all of it for
nothing. An order for a project that is done is now dropped before it takes Production.

## The build comes before the growth (2026-12-26)

The library's turn of a city works through the build queue first and grows after it
(`33445c`: `2bd114`, then `2e7b6c`). So a Granary feeds and houses its city on the turn
it is finished. What the city banked that turn, against its Food surplus times its growth
rate as the panel had them the turn before and the turn after, where the two differ:

| Finished | before | after | neither |
|---|---:|---:|---:|
| Granary | 0 | 785 | 56 |
| Water Mill | 0 | 82 | 17 |
| Library | 88 | 15 | 7 |
| Workshop | 50 | 10 | 7 |

A Library changes the panel because it makes room for a specialist, and the citizens
look for other work only after the city has grown. CIVVIS banked the Food first and let
only a Settler go before it. It now takes the new Housing, Amenities and the Food the
building itself brings, and leaves who works where for the next turn.

## A building renamed by its new owner stands whole (2026-12-27)

Saladin's Thăng Long, taken from Vietnam, had a pillaged Campus and a pillaged Library,
and its Madrasa paid 5 Science for the 16 turns the log goes on. Two things that CIVVIS
had otherwise:

- **A change of name loses the mark.** When a city changes hands the library
  (`320840`) first gives every building the new owner's name for it, and only then
  copies the "pillaged" marks, by name. A University that becomes a Madrasa has none to
  copy. In 990 logged games, of the buildings some civilization has an own version of, 75
  stood in a pillaged district under the name they had before: all 75 pillaged. Three had
  a new name, two Marae that were Amphitheaters now and a Stave Church that was a Temple:
  all three whole. Those of the City Center are pillaged by the conquest itself, after
  that, whatever their name. CIVVIS carried the mark over.
- **A building stops by its own mark alone.** The library asks for the district's as well in
  two places: whether something may be built there (`2aa78c`), and how many Citizens fit
  (`2c0568`). Yields, Amenities, Housing, Power and the rest read the building's. The
  logged games paid all four whole buildings that stood in a city's only district of the
  kind while it was pillaged. CIVVIS paid them nothing. Everything else that pillages a
  district pillages its buildings with it, there and here, so nothing but a change of name
  shows the difference.

## A Shopping Mall stands in one Neighborhood (2026-12-27)

A city can have several Neighborhoods (Mbanzas) and Dams. An order without a plot puts the
building in the first of them in the city's list that is complete (`2ae454`, `2e086c`),
and there it stays: 18 of 18 Shopping Malls and Food Markets in 1,320 logged games whose
city had two or more ready. Another one of the city's Neighborhoods can be pillaged without
it, and was, in 7 of 40 cases. CIVVIS pillaged the building with whichever Neighborhood was
hit, by a raid, a storm, a bomb or Recruit Partisans, and offered its repair in each.

🟡 The game's list is in the order the districts were placed, ours in the order they were
finished. The game also lets a person choose the plot; CIVVIS does not ask.

## Nothing new on a pillaged building (2026-12-26)

The city menu of 240 logged games, wherever something was pillaged:

| Rule | In the logs | Before |
|---|---|---|
| A building waits until the building it needs is repaired (a University on a Library, a Factory on a Workshop) | left out on 7,115 readings, listed on 1 | listed |
| So does a Wonder (Oxford on a University, the Colosseum on an Arena) | left out on 2,161, listed on 1 | listed |
| and a unit (a Military Engineer on an Armory, an Archaeologist on a museum) | left out on 726 of 726 | Military Engineers were listed |
| A pillaged Military Academy trains no Corps or Army | left out on 744; the other 57 are Fleets of a whole Seaport (400 games) | trained |
| A pillaged Seaport trains no Fleet | none on 359 of 359, against 3,757 of 3,760 when whole (300 games) | trained |
| A Wonder needs a district beside it that is not pillaged | with every such district near the city pillaged, left out on 3,689 and listed on 60 (300 games); 🟡 the 60 may have had another player's | a pillaged one would do |
| Projects ask for the district alone, not for the buildings | a pillaged power plant or Factory leaves its conversions on the menu (1,599 readings) | the same |

The two listed all the same are one city's on the last turn of its game.

A pillaged Aerodrome trains no aircraft either. The library asks its three questions
of the unit's own district, pillaged, contaminated and held by an enemy, in one place
(`2acecc`), and until 2026-12-26 our menu listed the Biplane and its successors all
the same. 🟡 No logged city of ours had a pillaged Aerodrome on its menu.

**An order under way stops too.** When a pillage took the district or the building an
order needs, the host dropped the order that turn in 349 of 350 cases in 400 games:
297 buildings and Wonders, 40 projects and 13 units. The work paid stays with it: of
120 orders that came back after the repair 113 had the same Production in them (a
Factory 106 of 165, a Bank 100 of 145). Six had none: the sea had taken their Campus
in the meantime, and work set aside on a building goes with its district. The last had
been worked on since. Ours finished a University on a pillaged Library, and held a
project at the head of the queue while the city's Production went nowhere. Now the
order leaves, its work waits, and the city keeps the turn for its next build.

🟡 Two of four Wonders stopped when the one district beside them that we could see
fell. Ours stops them all, since the menu leaves such a Wonder out.

**Recommission Reactor is work of the City Center (2026-12-28).** Its row names no
district. In 256 logged games with a nuclear plant it was listed on 293 of 293 menus with
the Industrial Zone pillaged, the plant with it or not, and on 0 of 133 with the City
Center in ruins; with both whole on 6,894 of 6,903. CIVVIS had it wait for the zone.

## An enemy on a district (2026-12-27)

"The district is occupied by an enemy" (`LOC_BUILDING_CONSTRUCT_IS_OCCUPIED`).
`game/city/enemy_ground.rs`. An enemy who can fight and stands on a district keeps its
city from work there, whether or not they have pillaged it. Barbarians count. A
city-state's districts are left out (`aed6ec`). CIVVIS had this for new buildings and for
repairs, for any enemy unit at all, and not for the rest.

| With an enemy fighter on the ground | Logged games (640, rivals' units and Barbarians) | CIVVIS had |
|---|---|---|
| A building of the district, last turn on the menu | left out on 2,883 of 2,883 readings; without an enemy listed on 505,051 of 509,275 | left out |
| The same for Gold or Faith | not for sale on 289 of 289 | not for sale |
| The same with an enemy Builder or Battering Ram there alone | listed on 913 of 927 | left out |
| Repair of a pillaged district | left out on 1,770 of 1,773 | left out |
| Repair of a pillaged building in a whole district | left out on 1,086 of 1,088 | left out |
| A district laid out and not finished | left out on 1,085 of 1,085 | listed |
| A Wonder already begun, by its own ground | left out on 23 of 23 | listed |
| A unit that needs the district | left out on 22 of 22 | listed |
| A project of the district | listed on 5,504 of 5,510 | listed |
| The ground of a district not yet laid out | offered on 147,163 of 147,595 | offered |

**The order under way** leaves the queue when the city's turn begins, 243 of 243 for
buildings and 261 of 261 for districts, and what was paid into it waits: 469 of 470 that
came back. CIVVIS finished it under the enemy's feet. A building gets nothing more that
turn (Yangsan's Library stood at 29 before and after). A district gets that turn's work
first and leaves then (Baghdad's Commercial Hub went from 16 to 25), as the library has it:
`2ac428` takes the order off and goes on to add the work.

**A repair needs the technology or civic** of what was broken: "Cannot repair, requires
Technology" (`95e894`). It matters in a city that was taken. A district whose technology
its owner lacked was offered on 0 of 26 readings, a building whose own was lacking on 0 of
46 (680 games). CIVVIS offered both. A ruined City Center holds up no other repair: with it
ruined, what decides is fallout on the district's own plot.

🟡 Read in the library, not seen in the logs: a Wonder also waits while an enemy stands on
the city's own district that it needs beside it (`2ab4c0`), and so does a ship in a city
whose Harbor is its only port (`2acecc`).

## Aircraft that lose their base (2026-12-27)

`game/air_bases.rs`. An aircraft on patrol is listed over the plot it guards, so only those
that stood on a base of ours are counted.

| | Logged games | CIVVIS had |
|---|---|---|
| Where aircraft go when their base is pillaged or their city leaves | the first base with room on 64 of 70, the nearest on 19 of 70 (1,955 games) | the nearest |
| Aircraft on an Aerodrome where an enemy fighter stands as their owner's turn begins | lost, 31 of 31, all with a free base in reach (21 of 1,980 games); without an enemy 217 of 16,699 were gone | they stayed |

**The first base** is the first in the empire's own list of districts (`aed14c`): the
capital's City Center, then the next city's. After them come Aircraft Carriers, then
Airstrips. All must be within twice the aircraft's full Movement. CIVVIS does not keep when
a district was laid out, so it asks every City Center in the order of the cities and then
every Aerodrome. In the game a city founded after an Aerodrome comes behind it.

**Under an enemy** they are the first thing to go in their owner's turn, before Movement
comes back. Whoever can fight counts: tanks, robots, helicopters, a Warrior Monk. The enemy
need not pillage. 🟡 The library (`aeece4`) and its two notices, "has been forced to
re-base" and "was unable to re-base itself and has been destroyed", read as if those with a
free base should get away. None did, and the logs are followed.

A nuclear strike is another matter: 11 of the 13 aircraft that were lost with a pillaged
base were in a blast that ruined a City Center. A blast kills them here too.

🟡 Read in the library, not seen in the logs:

- A base with an enemy fighter on it takes no aircraft, and a ruined City Center none
  either (`bd5ab8`, `aed6ec`). CIVVIS gave the ruined center its one slot. No logged
  aircraft was ever based on one.
- A Fort, Airstrip, Roman Fort or Pā outside all borders goes to the enemy who stands on it
  as its owner's turn begins (`aea010`). In CIVVIS it stayed with whoever built it.

## What a finished build leaves over (2026-12-24)

`City_BuildQueue.csv`, a log the game writes itself, has one row a turn for each
city: the Production added, what the build has now, what it needs and what it
leaves over. In two Online games with six computer seats
(`single-20261224T214233Z`, `single-20261224T225040Z`), 3,408 builds were
finished by cities whose own Production our export also gives.

The leftover is the work paid in before this turn, plus the city's plain
Production, less the cost. So two things help to finish a build and are never
passed on:

- **The leftover of the build before.** El Mirador brought 18.8 into a Shrine of
  35 on turn 102 and added 135.7: it kept 100.7, not 119.5. Of 1,119 builds
  finished in one turn with a leftover brought in, 899 kept exactly the excess
  without it, and 8 the whole excess.
- **Production only that kind of build gets** (a card, a Governor, a leader), in
  full. We had divided the excess by the bonus instead.

| | Builds as logged | Left over in all |
|---|---|---|
| The game | 3,408 | 85,660 |
| This rule | 2,962 | 85,559 |
| Before | 1,545 | 123,427 |

A build counts as logged when it is within 0.6 (our export rounds a city's
Production down) or, for this rule, between what the city's Production on that
turn and on the turn before would leave. The extra 37,800 was 5.7% of all the
Production those cities made.

A leftover belongs to the city and not to the build in hand: choosing another
build takes it along. Once a turn has gone into a longer build it is work like
any other.

Two more things are left over for the next build, and are lost the same way when
it does not need them:

- **The turns of a city without a build.** We threw them away. Mbamba had nothing
  in hand on turn 93 and put 136 into a Museum on turn 94, two turns of 68.
  City-states bank for as long as they have nothing to build.
- **Half of the work in a Wonder that another city finished.** We kept all of it,
  and only when our own work would have been done. Uruk had 299.5 in Chichen
  Itza: 273.4 went into the next build, half of that and two turns of 61.8.

Of 41 pauses in our cities (without a city-state that shares its name with one of
them), 31 come within 6% of this. Of the other ten, one had set its Wonder aside
and not lost it, and most had an item's own bonus on the last turn.

The Civilopedia also promises "some Gold" for a lost Wonder. None is paid. In 330
logged games a Wonder left our city's menu 54 times with the city's order gone
and the Wonder not ours. The treasury then moved by its own income, within 5
Gold, 34 times, fell further 12 times (purchases) and rose further 8 times, by 27
at most. The two largest, about 780 and 580 Production in, brought 0.3 and 5.8.

## What a project turns into yields (2026-12-25)

A district project pays its city a share of Production every turn it runs. The
engine took the share of what the city makes. The game takes it of the work that
goes in: "equal to {3_ConversionPercent}% of any Production contributed to this
project" (`LOC_PROJECT_YIELD_CONVERSIONS`). In the library (`GameCore_XP2.dll`,
arm64 `2ac6dc`) that is the city's Production and what its last build left over,
and no more than the project costs. A bonus to building projects adds none.

In the newest 160 logged games of 120 turns or more, 86 ran such projects, for
1,932 turns with the project's own line in the city's ledger. Where the project
was still running the turn after, its progress says how much work went in:

| | Turns | The line is the share of the work | The line is the share of the city's Production |
|---|---|---|---|
| First turn of a project | 619 | 581 | 130 |
| Later turns | 686 | 660 | 568 |

Rome's Commercial Hub Investment paid 7.5 Gold on its first turn and 4.5 on the
second, on 15.3 Production both times. First turns paid 7,426 in all, where the
share of Production alone comes to 5,517.

Most of these games had RHAI in them, a mod that rewrites some rules for every
player (`docs/CHEAT_SCALE.md`). The 24 without it say the same: of the first turns
that fit one reading alone, 51 fit the work and 3 the city's Production.

**The share is kept in 256ths** (2026-12-27), and what is over is dropped: 15% is 38 of them
(14.84%) and 30% is 76 (29.69%). Porto, on 94 Production, was paid 27.906 Gold and not 28.2.
In 330 logged games, 183 turns with a project tell the two apart and fit one of them: 176 the
share in 256ths, 7 the whole percentage.

**No more than the cost.** Of 53 projects begun and finished in one turn, 38 paid
the share of exactly their cost, 11 of less and 4 of up to 2 Production more. In
22 of the 38 the city made more than that on its own.

**Four projects belong to a leader** (`UnlocksFromEffect`), and we had none of them:

| Project | Whose | Cost | Pays |
|---|---|---|---|
| Lijia (Food), Lijia (Faith), Lijia (Gold) | Yongle, in every city from the first turn | 1,000, growing to 15 times that | 50%, 50% and 100% of the work each turn |
| Court Festival | the Magnificence Catherine de Medici, with a Theater Square | 65, growing to 15 times that | once done, 50 Culture for each spare Luxury, and as much Tourism toward every other major civilization |

In the newest 420 logged games of 60 turns or more, only these two leaders were
offered them. Taiyuan, on 37.8 Production, was paid "+18.8 from Lijia (Food)". A
spare Luxury is a copy past the first: a copy bought counts and a copy sold does
not (`a16430`). Both rewards follow the speed of the game, so Online pays 25.

🟡 Nobody finished a Court Festival in a logged game, so its reward rests on the
library and the shipped rows. A Luxury the World Congress has banned counts here;
the library asks about one only when every copy of it was bought.

The computer players leave all four alone: nobody has priced them yet.

## What is in sight (2026-12-24)

Sight was set from the shipped `SightModifier` and `SightThroughModifier` values
and never compared with the game. The live export marks every known plot as in
sight or not, so 60 live Deity games of December 20 to 24 give 4.59 million
readings to compare with what the engine derives from the same board:

| | Before | After |
|---|---:|---:|
| in sight in Civ VI, not in the engine | 1.62% | 0.04% |
| in sight in the engine, not in Civ VI | 0.39% | 0.10% |

Terrain, distance, cover and Alliances were right. Three rules were not.

**A Suzerain sees exactly what its city-state sees.** The engine showed it the
three tiles around the centre. By distance from the city-state's land and from
its nearest unit:

| Plot | Readings | Civ VI | Engine before |
|---|---:|---:|---:|
| its land | 14,991 | 100% | 92% |
| the ring beyond | 21,002 | 100% | 90% |
| two past its land, a unit of its next to it | 3,535 | 100% | 56% |
| two past its land, a unit two tiles away | 7,118 | 88% | 45% |
| two past its land, no unit within three | 10,694 | 0.2% | 8% |

**Except one it first met at war.** Over 314 spells in complete games there is no
exception either way: a city-state that was at war with us at first contact never
shared its sight, not after the peace and not 200 turns later (0 of 32 spells as
its Suzerain), and every other one always did, whatever wars came between (282 of
282). `Player::met_at_war` keeps the mark. On a live board the export does not
date the meeting, so the centre being out of sight sets it; the agreement in that
one case is therefore taken from the host, not predicted.

**A City Center is a viewpoint, not cover.** It lifted flat ground to a Hill's
height for a viewer on it, which is right, and it also hid what is behind it,
which is not: past a City Center on flat ground Civ VI showed 99.8 to 100% of the
plots, the engine none. On Hills it hides what the Hill hides. Nor does it add to
Hills: from a Hills city no plot behind a Mountain or a wooded Hill was seen (0
of 34), and a unit on flat ground does not see a Hills city over a Hill (0 of
105). An Encampment is treated alike, which is not measured.

The largest piece of what is left is water seen in Civ VI with no unit of ours
near. It is not explained.

**The Sentry sees over every feature** (`bee710`, 2026-12-26), a wonder's too, and is
stopped by the ground alone. CIVVIS let it through Woods and Rainforest.

## An empty treasury (2026-12-26)

The library adds the turn's Gold to the treasury and looks at what is missing then
(`a52688`, `a53200`). With 5 Gold in hand and -10 a turn 5 are missing, which costs an
Amenity and no unit. CIVVIS took the whole -10 as soon as the treasury was empty, and so
two Amenities and a unit.

**One unit a turn**, however much is missing. The library counts one for every 10, but
picks the same one each time, since a unit it has disbanded leaves the list later. With
20 to 50 missing, 192 of 302 logged turns took one unit that costs upkeep, 61 took two.

**Which one** (`a54224`): not the dearest. It goes through the player's units, those that
cost any Gold after the discounts, and keeps the last one with fewer promotions, or fewer
units attached, than all before it. That is the first of those with no promotion, as a
rule. Of 253 logged losses it names 188, the dearest unit 24.

🟡 The game goes by the units' slots, which a new unit takes over from a dead one; here
they stand in the order they were made.

## Prices, upkeep and city Strength read on the same turn (2026-12-24)

`live_divergence` also compares 23 other figures the game reports about our seat
(`src/mirror/board_numbers.rs`). The live board plans on the game's own prices and
Housing, which hides a wrong rule of ours, so the comparison takes those answers
away first. Over the same 40 Online games, the share that matched to 0.05:

| Figure | rows | before | after |
|---|---:|---:|---:|
| Upkeep of districts and buildings | 4,655 | 87.0% | 99.6% |
| Upkeep of units | 4,655 | 91.2% | 99.6% |
| Faith price | 381 | 87.1% | 100% |
| Gold price | 6,485 | 99.9% | 100% |
| Production cost of a unit | 35,813 | 96.8% | 100% |

Amenities needed, the Food for a Citizen, Governor titles, policy slots, domestic
Tourists, upgrade prices, Wonder costs, Power and Spy capacity already matched.

What changed in between:

- **A pillaged building still costs its upkeep**, on 318 of 318 turns, and so do the
  buildings of a pillaged district. The pillaged district itself is free (207 of 207).
- **A Corps pays a whole Gold for the half**: 5 for a Corps of 3 Gold units, 8 for one
  of 5. `Game::formation_upkeep` is the one place that says so. The AI held four
  copies of the sum without the rounding.
- **Mercenary Companies** changes the price of support units too, and rounds the half
  up: a Battering Ram for 16 of 32, a Siege Tower for 25 of 50, a Medic for 93 of 185.
- **Theocracy's 15%** applies to buildings bought with Faith: a Mosque for 160 of 190,
  a Water Mill for 65 of 80.
- **An upgraded Corps or Army counts with its 10 or 17** in the strongest unit that sets
  every city's Strength. Joining units does not count, and neither does training a Fleet.
- **Elite Forces is a discount of -2 for every unit that costs Gold** (2026-12-26). The
  library goes type by type (`a5504c`): it leaves out a type of less than 1 Gold, prices
  a Corps or an Army, takes the discount off each unit and stops at zero. So a Spy and a
  Battering Ram pay 2 more, a Scout and a Warrior stay free, and Conscription beside it
  leaves 1. We charged every military unit, free ones too, and no other. In 900 logged
  games that gives the bill on 178 of 210 turns with a discount below zero, where the
  last turn without one was priced to the Gold; our rule gave 46. The 32 others are in
  four games, and in three of them the gap is still there when the card is gone, so it
  is not the card's. `Game::upkeep_after` is the one place that says so.
- **Aircraft do not count toward a city's Strength.** On 367 city-turns in 4 games an
  aircraft was stronger than every other unit. Counting it matched none of them and
  leaving it out matches 163. Nearly all the others read 4 to 10 more than ours, as an
  upgraded Corps would give. A Bomber parked in a city is no garrison (13 city-turns).
- **The district discount is kept per kind of district.** The game compares every kind
  with the average at a technology, a civic and a new city, and one kind alone when a
  district of it is placed or finished. So a district that finishes can make the next one
  of its kind cheap at once, while the others wait. See "When a district's price is
  compared again".

What is left is in the reading, or known:

- The live board does not know how many Builders, Settlers, Spies or religious units
  came before, on which turn a district was placed, which Corps was upgraded or when
  the district count was taken.
- Great Person points and the score reach the log a turn late. Military strength
  includes a share of the treasury that we only estimate.
- **Not modelled: half a Production.** The game shows a Granary at 32 on Online and
  prices its Gold from 32.5. We charge the 32.5.
- **Amenities match on 55.6% of city-turns, and on 97.6% before luxuries, war weariness and
  bankruptcy.** The live board did not know the last two, nor the luxuries we have by
  deals: 2,092 of the 8,991 kinds held on a turn are not on our land. It does since
  ("The luxuries a live board holds, and Buenos Aires"). The live game's own totals correct
  both before the AI plans. Which of several equally needy cities a luxury serves was
  open here too; "Luxuries go down one queue" settles it.

## Three rules from a reader's list (2026-12-25)

Issue #9962 lists fifteen differences between these rules and the game. Three of
them, each checked here on 330 of our own logged games before anything changed:

| Rule | In the logs | Before |
|---|---|---|
| A conquered city keeps three quarters of its Citizens, rounded **down**, one at the least | from 5 Citizens 70 kept 3 and 2 kept 4; from 6, 73 kept 4 and 2 kept 5; from 7, 62 kept 5 and none 6; from 10, 50 kept 7 and none 8 | rounded up |
| A land unit at sea heals **15** a turn in friendly waters, on a Harbor's tile too | 1,254 turns at 15, 105 of them on a district; 94 at 20, in 11 games. Eight of those log al-Zahrawi, who adds 5, and heal 15 only before him and 20 only after; the other three are logs of a game already under way | 20, a ship's rate |
| **Founding a city counts the districts again** for the discount, those just finished with them | 418 menu prices after a founding, before any technology or civic, where the new and the old count disagree: 370 follow the new one | only a technology or a civic did |

The first state after a founding often still shows the old prices (82 of 138), so
those are left out of the last row. The other rules on the list: aircraft and robots
in a city's Strength are done (#9952), and the rest is being checked.

## Units nobody trained (2026-12-26)

The price of a Settler, a Builder, a Naturalist, a Rock Band and the religious units
rises with each one before it. The game counts every such unit that a city makes or
is given. CIVVIS counted those trained and bought. The next menu price after a unit
had appeared, in the 200 newest suitable games without a rule-changing mod:

| A unit appears | Builder | Settler |
|---|---|---|
| trained | up 4,428, the same 8 | up 1,838, the same 6 |
| free, in a city its owner held | up 282, the same 0 | up 61, the same 0 |
| free, in a city just founded (Ancestral Hall) | up 47, the same 0 | none seen |
| taken with a conquered city | up 0, the same 11 | up 0, the same 2 |
| taken outside a city | up 0, the same 127 | up 0, the same 34 |

Bought ones go up too, once those captured on the turn of another purchase are told
apart: 9 of 9 Settlers that appeared in a city, and none of 18 that did not.

**A village's unit appears in the nearest city.** The shipped rewards are
`MODIFIER_SINGLE_CITY_GRANT_UNIT_IN_NEAREST_CITY`, and the Scout's names the class: the
strongest unit of it that the player can train. While a unit of ours stood on a known
village, the free Builder was in a city 25 times of 25 and the free Scout 24 of 24.
CIVVIS put them beside the village, and always a Scout.

## When a district's price is compared again (2026-12-26)

A specialty district is 40% cheaper (the Government Plaza and Diplomatic Quarter 25%)
while a player has fewer of that kind than the average kind they have unlocked. The
installed game's own library keeps one price per kind for each player, and works it out
again only at these moments:

| Moment | What is compared again |
|---|---|
| a technology or a civic completes | every kind |
| a city is founded or taken | every kind, before a taken city's districts join |
| a district is placed, or finishes | that kind alone, with all that stand by then |

Losing a city changes no price until the next of these. Districts under construction
count for their own kind and not for the average, and pillaged ones count.

CIVVIS kept one total for all kinds, taken at a technology, a civic or a founding. On the
first menu of each turn in the 150 newest suitable games without a rule-changing mod,
517,778 prices are the full one or the discounted one of that turn. The old rule picked the
wrong one of the two 1,097 times and this one does 127 times, 79 of them prices the log
repeats from the turn before. Another 2,334 prices are neither: 2,267 of them are the
price of one step of the tree earlier.

**A district bought with Gold or Faith costs the same price times 4 or 2.** CIVVIS took no
discount off the first district of a kind when it was bought. In 420 games the shop
offered such a district 393 times, by the discounted price each time.

**Vietnam's Thành is discounted too, and stays out of the average.** Its shipped row has
the discount of the specialty districts, though it is not one: a city can build it at any
size. CIVVIS never discounted it. In Vietnam's four games without a rule-changing mod,
5,760 menu prices of a Thành are the full price or the discounted one, and the rule above
with the Thành's own count against the average of the others picks the right one each
time. With the Thành in the average as well, 624 of 21,567 prices of all kinds are wrong;
without it none is.

## Sovereignty wakes the city-states' own Trade Route rows (2026-12-26)

Every city-state ships a row that gives each Trade Route sent to it 1 of its type's yield,
or 2 Gold for a Trade city-state (`MINOR_CIV_*_SEND_TRADE_ROUTE_BONUS`). In play the rows
pay nothing. The installed library shows why: it adds them only where the World Congress
has a percentage on the type, and then with that percentage. So the first option of
Sovereignty, +100%, pays 2 of the yield or 4 Gold on each route, and its end takes them
away. CIVVIS took the rows for dead and the option for one without effect.

Our running routes, on the turn the option began or ended, in 900 logged games:

| Route to | Changed by |
|---|---|
| a Scientific city-state | Science by 2 on 171 of 172, by 1 on 1 |
| a Trade city-state | Gold by 4 on 33 of 34, by 5 on 1 |
| a Cultural city-state | Culture by 2 on 23 of 30 |
| a Religious city-state | Faith by 2 on 12 of 12 |
| an Industrial or Militaristic one | Production by 2 on 9 of 9 |
| a city-state of another type | nothing on 533 of 600 |

The seven others of the third row moved by 1.5 to 8 Culture, most with Gold, as routes to
a city-state do for other reasons.

**The Global Energy Treaty's second option speeds the work and keeps the price.** Its text
promises half the cost, and its row (`WC_RES_BUILDING_PRODUCTION_BUFF`) adds 100% to the
Production toward the power plant. CIVVIS halved the cost, and the Gold price with it. In
the 250 newest games a favored plant was on the menu 119 times at its full Production
(150, 180 or 240) and 12 times in the shop at its full Gold. Three turns of building one
were logged, and each moved it by twice the city's Production.

## Rest on a district, growth under occupation, a dominated partner's Gold, and clearings (2026-12-26)

Four more leads from the reader's second list, each checked before anything changed.

**Only a City Center heals 20.** Land units of ours that stood still for a turn with less
than 70 HP, in 300 logged games, by what is on their tile in our land:

| On the tile | Turns healed | By 15 | By 20 |
|---|---|---|---|
| City Center | 3,743 | 0 | 3,340 |
| another district | 1,921 | 1,599 | 117 |
| no district | 2,456 | 1,687 | 52 |

What is left had a Medic, a Holy Site or a General's help, or was pillaging. CIVVIS healed 20
on every district, in a rival's land too, where the game gives 5.

**An occupied city grows.** The panel says "Occupied: no growth", and
`CITY_GROWTH_OCCUPATION_MULTIPLIER` is 0, but the turn does not ask. In 250 games the Food
box of a city whose founder we were still at war with filled by its whole surplus on 873
turns, by nothing on 2 and by another amount on 19. CIVVIS stopped the growth until peace.

**A Trade Route to a civilization we culturally dominate pays 4 more Gold**
(`TRADE_ROUTE_GOLD_CULTURAL_DOMINANCE`). Read in the installed library (`b5d78c`), which adds
it to a route's Gold when the sender dominates the owner of the destination. CIVVIS had no
such rule. No logged route shows it alone.

**A clearing or a harvest grows with the farther advanced tree.** It pays its base and up to
nine times more, by the higher of two whole percentages: technologies known and civics known,
as for a district's price. It is cut to a whole number before and after the game speed.
CIVVIS took the share of both trees together. Both rules fit the 48 clearings that one was
measured on. Of our clearings since, in 700 games, 27 fit the higher tree alone, 51 fit both
and none the two together; the others had a bonus on the item in work, which hides the base,
or were no clearing of ours. At 20 technologies and 30 civics on Standard, a Forest pays 108
and not 85.

## Whose luxuries, and in what order (2026-12-26)

"Luxuries go down one queue" left 271 settled turns unexplained, and the World
Congress and Montezuma unmeasured. The installed game's own function was read
(`Player::Resources`, `m_aLuxuryAllocations`), then each point tested on the logs.

**The order of the list is by the city's place in it.** The low half of a city's id in
the log is that place. A city lost leaves its place empty, and the next one, founded or
taken, has the place left last (160 of 162 times a place was empty) or else the next
number (2,544 of 2,544). On 875 settled turns when that is not the order they joined in,
it gives the whole split on 874; the order they joined in gives it on 787. CIVVIS went by
when a city was founded, by anybody. A city now keeps its place (`City::roster_place`).

**A luxury whose copies the World Congress counts is one helping, not several.** With
Luxury Policy's option A every copy gives its Amenities. The game adds them up and goes
down the queue once, starting again at its head when it runs out, and only then sorts
it. CIVVIS dealt each copy by itself and sorted between them:

| Settled turns with the resolution in force | Turns | The game's way | Ours |
|---|---:|---:|---:|
| Option A, and we hold two copies or more | 175 | 167 | 26 |
| Option A, one copy or none | 887 | 863 | 863 |
| Option B, and we hold the luxury | 340 | 317 | 317 |

**Montezuma's own luxuries, not every one he has.** "Luxury resources in his territory
provide an Amenity to 2 extra cities." In 46 logged games of his, on settled turns with
eight cities or more, no such resolution, and nothing from Buenos Aires:

| Where the luxury comes from | Boards | The two extra cities |
|---|---:|---|
| his own land | 246 | 246 of 246 |
| a Great Merchant | 11 | 11 of 11 |
| a city-state he leads | 47 | none on 44; on 3, in one game, yes (not explained) |
| Zanzibar's Cinnamon and Cloves | 14 | none |
| a deal, or not known | 84 | none on 72; 12 fit neither |

They are added once for a kind, however many copies the Congress counts, and to six for
a luxury that serves six. A kind he trades away the last copy of has none.

**His attacks count the same luxuries.** The preview prints "Per Luxury Attack Bonus".
Where he had others too it was the number of his own on 4,405 of 4,485 readings, and the
number of them all on 31. CIVVIS counted them all. The Great Merchants' are his own here
as well (1,170 of 1,174).

🟡 With more than 32 cities the game's sort may move level cities about; ours never does.

**What a city has improved** is one count in the library (`331bbc`), asked for the Grand
Bazaar, Johannesburg, Taruga and Ethiopia: plots within the 3 tiles the city can work,
under an improvement of any sort that is not pillaged, of a kind the owner can see. We
counted every tile the city owned, and only the improvement that works the resource. The
game prints Ethiopia's Faith and Johannesburg's Production as "+N from Resources". How
many readings each way of counting gives exactly (200 games):

| Plots | Improvement | Faith, of 29,547 | Production, of 4,666 |
|---|---|---:|---:|
| within 3 tiles | any | 29,041 | 4,644 |
| within 3 tiles | the one that works it | 28,190 | 4,466 |
| all the city owns | the one that works it (ours) | 27,244 | 4,405 |

🟡 Most of the misses are a constant 1 more in a few cities, unexplained.

**What a route finds at a city** is the other count (`331a64`), the same for either end:
resources within those 3 tiles that the city's owner can see, improved or not. Ethiopia's
Faith, Market Economy, Amsterdam, Antioch, Venice, the Torre de Belém and John Rockefeller
use it. We counted all the city owned, wanted an improvement for Rockefeller, and paid for
resources the far city's owner could not see. Where the two ways differ by an odd number,
Ethiopia's half a Faith tells them apart: 2,974 readings fit the 3 tiles and 29 all the
land. When Market Economy came in or went out, in 62 readings where the counts differ:

| Luxury and Strategic resources there | Readings it gives exactly |
|---|---:|
| in sight within 3 tiles | 55 |
| all the city owns (ours) | 30 |
| improved within 3 tiles (the card's text) | 23 |

**The Navigation School** counts coast and lake within those 3 tiles too (`2f8a04`), and
pays "+1 Science for every two", so an odd tile over adds nothing. We paid half a point
for each tile the city owned. In the 3,792 readings where some of its coast lay farther
out, the 3 tiles gave the printed "from Terrain" in 3,770 and all of it in 493.

**The Grand Bazaar's Amenities come after the luxuries are dealt** (2026-12-26). They
make its city no less needy. We counted them first, so the city was sent fewer. In 35
Ottoman games, on settled turns with five cities or more where the two orders differ:

| The Bazaar's Amenities | Boards it gives exactly, of 190 |
|---|---:|
| after the dealing | 187 |
| before it (ours) | 0 |

**The Grand Bazaar** gives no Amenity for a luxury under the City Center (we did). Its
Strategic half is "1 extra Strategic resource for every different type of
Strategic resource this city has improved", and every source in the city has that much
more. We gave 1 a turn for each kind, whatever stood there. The rise in the logged income
two turns after a bazaar was finished, no source having changed:

| Sources of the kind in the city | Kinds improved | Rise | Seen |
|---|---:|---:|---:|
| 1 | 1 | 1 | 27 |
| 1 | 2 | 2 | 5 |
| 1 | 3 | 3 | 3 |
| 2 | 1 | 2 | 1 |
| 2 | 2 | 4 | 2 |
| 1 | none (a Wonder on Coal) | 0 | 1 |
| 1 | 1 | 0 | 1 |

The last one had risen the turn before.

**The Court Festival** does not count a luxury the World Congress has banned as a spare
one (library, `a16430`).

`deal_luxuries`, `Game::helping`, `Game::luxuries_of_their_own` and `Game::kinds_improved_in`
in `src/game/amenities.rs`; `Game::bazaar_source_bonus` in
`src/game/strategic_resources.rs`; `Game::move_to_the_list_of` in
`src/game/city/founding.rs`.

## The first ten turns of a leader's war (2026-12-24)

`game/leader_wars.rs`. Four leaders gain something for ten turns after a war of
theirs begins, at any game speed (`TurnsActive` 10):

| Leader | After | For ten turns |
|---|---|---|
| Cyrus | he declares a Surprise War | 2 Movement for every unit |
| Chandragupta | he declares a War of Territorial Expansion | 2 Movement for every unit, 5 Strength |
| Robert the Bruce | he declares a War of Liberation | 2 Movement for every unit, twice the Production |
| John Curtin | somebody declares war on him, or he frees a city | twice the Production |

**What 86 logged games of the four show:**

- **Movement**, from the turn after the declaration through the tenth: all five
  of Cyrus's Surprise Wars and both of Chandragupta's Territorial ones. It is for
  Builders, Traders, Spies, Settlers, ships and embarked units too. In the turn
  of the declaration a unit that has moved keeps the old figure.
- **Nothing** after Chandragupta's two Surprise Wars, Cyrus's one Territorial War
  and his two attacks on city-states.
- **Production** in all of Curtin's cities, over a dozen times, from the turn of
  the attack through the tenth after it. The host lists it as +100% beside the
  other percentages, on the same base: 21, less 10% for Amenities, plus 21 is
  the 39.9 it shows. Three attackers in one turn bring it once
  (`civvis-20261031T151509Z-cont1`, t163). City-states that join the attacker later do not make it
  longer, and a war he starts himself brings nothing, unless an ally answers for
  the one he attacks (once, in `civvis-20261102T065458Z` on t177).

**What such a war is counted as.** `TRAIT_FALLBABYLON_WARMONGER_MAX` holds Cyrus to
100 percent, so that his Surprise War "only counts as a Formal War for the purpose
of warmongering and war weariness". Five logged ones added 100 Grievances (one of
them 200, under the Public Relations resolution, which doubles them), where
Chandragupta's three added 150. The 100 percent is asked for the declaration alone
(`+0x11d8` in the shipped library, one reader for Grievances): his cities cost a
Surprise War's 75 and 225, like anybody's.
`TRAIT_TERRITORIAL_WAR_PREREQ_OVERRIDE` lets Chandragupta declare a War of
Territorial Expansion with Military Training, where everybody else needs
Mobilization.

**Who borders whom (2026-12-26).** The War of Territorial Expansion's text asks for "2 of
your cities within 10 tiles of 2 opponents' cities". The library (`920ecc`) counts the
attacker's cities that have any city of the other's within 10 tiles and wants two of
them; one city of theirs near both is enough. CIVVIS follows it now, and asked for two of
theirs before. No log carries the list of wars on offer.

**From the rows alone:** Chandragupta's 5 Strength and his earlier civic, what
Cyrus's blows cost, everything of Robert's (no game logged a War of
Liberation), and Curtin's freed city. What a Surprise War of Cyrus costs his enemy
in War Weariness is not known; we leave it at 150 percent.

**Not explained:** Curtin's cities had the +100% from t196 to t205 of
`civvis-t12-20261214T043318Z` with no attack on him and no freed city in the log.

A second event while the ten turns run makes them end later and adds nothing on
top. Both rows of a leader can hold only once in the game's table, and no log has
a second attack on Curtin inside the ten turns by another major civilization, so the later end
is our reading.

## What Natural Wonders give the units that visit them (2026-12-24)

`game/wonder_visits.rs`. Seven Natural Wonders have a `GameModifiers` row for
units, anybody's. Six are in:

| Wonder | A unit | Gets |
|---|---|---|
| Dead Sea | land, resting beside it | full health |
| Fountain of Youth | land combat, on it | 10 more healing a turn, for good |
| Lysefjord | ship, beside it | the experience for its next promotion, once |
| Giant's Causeway | land combat, Warrior Monks too, beside it | 5 Strength, for good |
| Matterhorn | land combat, beside it | 3 Strength on Hills, and Hills cost no extra Movement, for good |
| Mount Everest | religious, beside it | Hills cost no extra Movement, for good |

"For good" is `Permanent` on the row. Support units and civilians learn nothing:
the abilities' `TypeTags` name the combat classes, and Everest's the religious
one.

**What 170 logged games show of our own units:**

- **Fountain of Youth:** those that had been on it gained 20, 25 or 30 on the 11
  turns they rested, were not hit and did not end at full health. The rates
  without it are 10, 15 and 20.
- **Lysefjord:** one Quadrireme came beside it at level 2 with 30 experience and
  had 45, what level 3 needs. The next turn beside it added nothing. Neither did
  it for a Scout, Cavalry or civilians.
- **Dead Sea:** one Apostle rested beside it and went from 60 to 100. A Giant
  Death Robot beside it at 17 did not heal in three turns; we read that as a unit
  without fuel, which cannot heal at all.

The Strength and the Hills are from the rows alone: the log does not say what a
unit has learned.

**The Bermuda Triangle** (2026-12-26) moves whoever enters it to the other side of
the world and gives a ship 1 Movement for good, once. None of our units entered it in
the 14 games that had one, so this is read in the library (`ce2850`, `dafc4`):

| | |
|---|---|
| Who | any unit on the water that steps on it, an escort with what it leads |
| Where the search starts | half the map's width and half its height away |
| How far it goes | ring by ring until 37 plots are found, or half the longer side of the map |
| Which plots count | ocean, not coast or lake, without a feature, that the unit may enter and has room on |
| Which one | one of those plots, each as likely |
| None found | the unit stays |
| Movement left | kept: nothing in the function changes it |
| 1 Movement more | melee, ranged and raiding ships and carriers (`TypeTags`), not an embarked unit |

`Feature_UnitMovements` lets a unit end a move there and not pass through, so no route
leads over it, and only a step from beside it goes in. We crossed it like any ocean and
nothing happened. A move ordered from farther away is refused, where the game would
walk there. 🟡 Whether a trade route goes around it is not known.

A live board knows only the units that stand beside a wonder now, not those that did
before.

## What the sea spares, and what a Flood Barrier costs (2026-12-24)

Read from 60 ladder games of 2026-12-22 and four Single Player games of
2026-12-24 with three CIVVIS computer seats each.

| | Civ VI | the engine before |
|---|---|---|
| City Center on lowland, past its flood level | dry, 35 of 35 (29 without a barrier) | flooded, and a Citizen lost |
| price per lowland tile, Online | 40 × the sea level, 1 to 8 | 40 × (1 + phase / 2) |
| tiles charged for | all, the sunk ones and the City Center included | those not sunk |
| upkeep per tile | the sea level: 8 Gold at level 8 and above | 1 + phase / 2 |

The price is read from 101 offers at levels 1 and 7 to 20; levels 2 to 6 are the
line between them, not measured. The upkeep is the step in the seat's building
upkeep on the turn each of six barriers was finished: exact on four, 2 and 3 Gold
more on the other two.

The one City Center seen flooded was founded on ground already under water.

## What does not pillage a Flood Barrier, and who hurries one (2026-12-25)

| rule | shipped | the engine before |
|---|---|---|
| a captured city's Flood Barrier | whole: `Buildings_XP2.Pillage="false"`, "Will not be pillaged if the city is captured" | pillaged with the rest of the City Center |
| a Military Engineer in the City Center | adds 20% for a charge: `Building_BuildChargeProductions` | Aqueducts, Canals and Dams alone |
| a nuclear strike | pillages it all the same: the only one struck in 330 logged games | spared it, and the Dar-e Mehr, the other row with that column |

No log shows a city captured with a Flood Barrier, or an Engineer at work on one:
those two follow the shipped rows and texts. 🟡 A live board does not send the
Engineer's order yet (`UNITCOMMAND_BUILDING_PRODUCTION`).

## What a raid pays (2026-12-26)

An improvement (`adbec8`), a district (`adbd68`) and a building (`adc028`) pay their
row's amount, more the further the raider itself has come: `amount x (100 + 9 x
progress) / 100`, where progress is the whole percent of the technologies or of the
civics it has, whichever is higher (`GAME_COST_ESCALATION`, as for clearings). That is
cut to a whole number, then taken to the game's speed and cut, then raised by the cards
and cut. A Mine at 10% pays 95 on Standard. Healing is not scaled.

CIVVIS multiplied by the number of the world's era, so the last in the race was paid as
the first. All 36 of our own raids whose pay the logs hold, 29 of Gold and 7 of Faith,
are this amount exactly.

## What a pillage costs a unit (2026-12-24)

The Civilopedia's combat page (`Civilopedia_Concepts_Text.xml`) asks for "3
Movement Points, or all your movement (if you have Movement Points of less than
3)". `GlobalParameters.xml` has the two prices: `PILLAGE_MOVEMENT_COST` 3, and
`PILLAGE_ADVANCED_MOVEMENT_COST` 1 for a unit with Depredation.

| unit | Civ VI | the engine before |
|---|---|---|
| Warrior, 2 of 2 left | pillages, and stops | the same |
| Warrior, 1 of 2 left | refused | pillaged |
| Horseman, 2 of 4 left | refused | pillaged |
| Horseman with Depredation, 1 of 4 left | pillages, and stops | the same |

Four of our orders in real games were refused with "Not enough movement points
left": an Oromo Cavalry with 2 of 5, a Cuirassier with 2 of 6, a Tank with 1 of 4
and a Giant Death Robot with 0.5 of 8.

The engine asked the full price only of a seat playing on a real Civ VI board, and
let any Movement left pay for it in its own games. Now every player pays it,
Barbarians included. A Barbarian camp under the unit is still cleared with
whatever Movement is left, which is not a pillage.

In simulated games at Prince against the Firaxis stand-in, 40% of ground pillages
had been made with too little Movement (435 seats). With the price, 420 seats
pillaged 0.54 times each, against 0.57, and won 18.6%, against 18.2%. The runs were
stopped early, so that is no measure of strength.

## Extra Settlers and Builders come with the cities (2026-12-24)

`MajorStartingUnits` marks a computer player's extra Settlers and Builders
`OnDistrictCreated`. The engine put them all on the map before turn 1. The game
hands out one of each when the player founds a city, until it has had as many as
its level gives. Foundings up to turn 30 by seats that opened with five
Warriors, in the hotseat games logged on 2026-12-24:

| City founded | What came with it | Foundings that fit |
|---|---|---|
| first | a Settler and a Builder | 85 of 88 |
| second | a Settler and a Builder | 77 of 86 |
| third and later | nothing | 202 of 250 |

The rest differ by a unit or two, which a city can also train, buy or use up on
that turn. The Settler stands in the new city and the Builder nearly always on a
tile beside it, and neither moves on the turn it comes. So a Deity player still
gets three Settlers, but the third only once its second city stands. The extra
Warriors are on the map before turn 1, as before. At King (five seats) the first
city brought a Builder four times, and two second cities brought nothing.
Emperor and Immortal follow from the same rows and are not measured.

`src/game/start_units.rs`: `Game::deal_start_units` notes what is owed at setup,
`Game::start_units_with_a_city` hands it out.

## Who stays in a city that changes hands (2026-12-25)

The engine deleted every unit in a city that changed hands, but for Builders and
Settlers, which it gave to the new owner. In 1,500 live games that holds for a
conquest only. The units found in a City Center when it revolted, a turn later:

| Unit in a city that revolts | outside it | still inside | gone |
|---|---:|---:|---:|
| soldier | 168 | 2 | 34 |
| ship | 9 | 0 | 1 |
| support | 7 | 4 | 5 |
| aircraft | 19 | 0 | 8 |
| Builder, Settler | 2 | 59 | 12 |
| Great Person, religious, other civilian | 2 | 40 | 12 |

They stay their owner's. Most of the "gone" are rivals' units, which can also have
walked out of sight: of our own 128 soldiers one was gone. A soldier goes to the
nearest tile it fits on, in the order the starting Warriors take, on whoever's
ground: 115 of 127 passed no tile that looked free beside the city, and 25 passed
over water. It keeps its hit points. The 19 aircraft are all ours: the game flew
each one to another base at the start of the turn, and most struck from there in
that same turn.

Nobody's soldier or ship stood in a foreign City Center in 200 games, against
148,554 readings of units in their own. So the liberator's leaves too when a city
is given back; the one that could be followed, an Ironclad, was outside the port
in the same turn.

A conquest kills the soldiers, ships, aircraft, support and religious units
inside (1,512 of 1,532) and takes the Builders. The units marked
`CanRetreatWhenCaptured` go to another city of their owner's: 58 of our 63 Great
People and two Rock Bands had moved. The engine has no Great People on the map, so
there it is the Rock Band, the Archaeologist and the Naturalist.

A soldier levied from the city-state that loses the city dies with it if its
Suzerain is at war with the conqueror. If not, it walks out as above (2026-12-28,
not measured): it stayed inside, and the conqueror's own soldier moved in on top.
In an Encampment that falls it stays, and the attacker does not move in; it was
killed there, by somebody at peace with its owner.

`Game::turn_out_the_garrison`, `Game::turned_out_destination`. The units that rose with a
Free City are gone when it joins anybody ("A Free City raises its own army"). Not
measured: those it trained and has inside, which are removed as before, and a soldier
linked to a civilian, where the link ends here.

## Warriors start beside the Settler (2026-12-25)

`MajorStartingUnits` marks every Ancient Warrior `NotStartTile`. The engine put
the first one on the Settler's tile, and a computer player's extra ones on top
of it: five Warriors on one tile at Deity.

In the first frame of 967 live games the Warrior stood one tile from the Settler
every time. The game tries the tiles in a fixed order, and takes the first that
a unit of that kind can stand on:

| Warrior stood to the | games | the tiles tried before it |
|---|---:|---|
| west | 830 | |
| north-west | 116 | water or a mountain, 116 of 116 |
| south-west | 20 | water or mountains, 20 of 20 |

The last game is the west again, across the seam of the map. The Maori's ten
starts at sea follow the same order on water. Two Deity computer players logged
before they moved show the rest: west, north-west, south-west, north-east and
south-east, and with water to the north-east the fifth stood to the east.

The Aztecs opened with an Eagle Warrior in 20 of 20 of those games and Gaul with
a Gaesatae in 15 of 15. The engine gave both an ordinary Warrior.

`Game::place_start_soldier`. If fewer than five tiles are free, the engine looks
two and three tiles away; no log shows what the game does then.

## Where a new unit starts, and what a city can buy (2026-12-25)

Counted in 200 logged games of the last week, from the host's own menus and the
board a turn later. The simulator put every new unit in the City Center, built
ships in coastal cities alone, sold civilians and ships without looking for room,
and let a city whose center was in ruins train anybody.

**Where it stands first.** A ship lies in the Harbor, a land soldier stands in the
Encampment (or the district a civilization has in its place), and everybody else
in the City Center:

| New unit | The district | It appears in | Turns |
|---|---|---|---|
| Ship | free | the Harbor | 145 of 145 |
| Ship | busy, pillaged, unfinished or none | the City Center | 466 of 466 |
| Land soldier | free | the Encampment | 136 of 137 |
| Land soldier | busy, and the Center free | the City Center | 13 of 13 |
| Land soldier | busy, and the Center too | the Encampment | 18 of 18 |
| Land soldier | none | the City Center | 4,374 |
| Support unit | any | the City Center | 28 of 28 |

A trained unit appears on its tile even when another of its kind stands there, and
its owner has to move one of them. The simulator never holds two on a tile, so
there it starts on a free tile beside the first place.

**An inland city with a working Harbor builds ships** (1,677 of 1,717 readings).
With the Harbor unfinished or pillaged it builds none (0 of 337). One reading in
800 of an inland city with no Harbor lists a ship all the same; that is not
explained yet.

**A purchase needs room.** The host refuses with "Too many units of the same class
in this location" when every place the city could start the unit in holds one it
cannot share a tile with:

| Buying | The City Center holds | Sold | Not sold |
|---|---|---|---|
| a land soldier | a land soldier, and there is no Encampment | 247 | 12,372 |
| a land soldier | a land soldier, and the Encampment is free | 262 | 6 |
| a land soldier | a land soldier, and so does the Encampment | 0 | 88 |
| Lahore's Nihang, for Faith (2026-12-28) | a land soldier, and there is no Encampment | 2 | 4,908 |
| Lahore's Nihang, for Faith | no land soldier, and there is no Encampment | 32,069 | 4 |
| a ship | a ship, and there is no Harbor | 0 | 344 |
| a ship | a ship, and the Harbor is free | 70 | 2 |
| a support unit | a support unit | 0 | 423 |
| a Builder or Settler | a civilian or Great Person | 4 | 4,919 |
| a Naturalist or Rock Band | a civilian or Great Person | 2 | 2,822 |

CIVVIS sold a Nihang on top of any soldier. The two rows are from 323 games with Lahore.

A Trader of somebody else's that rests in the City Center on its way takes no room
either. In 40 games the host listed 898 soldiers, 198 civilians and 66 religious units
in cities with one, all refused by the simulator. Other foreign units are too rare to
say (5 games of 240), and still take the room.

Traders and religious units are in nobody's way, and a Trader can be bought into
any city. A Trader shares its tile with every civilian, another Trader included:
the logs hold 5,468 pairs of Traders on one tile and 2,906 of a Trader and a
Builder. The simulator kept them apart.

**What the city is working on does not matter.** One refused Scout, on a turn when
a Warrior was due, had been read as a rule that a soldier in the queue takes the
room. With a soldier in the making and the City Center free the host sells one on
4,977 readings of 5,056.

**A city whose center is in ruins** ("A ruined City Center" above; 5,619
readings) trains and sells through its districts alone:

| | With the working district | Without |
|---|---|---|
| Land soldiers and Military Engineers | 693 of 693 | 0 of 4,926 |
| Ships | 760 of 787 | 0 of 4,832 |
| Aircraft | 55 of 55 | 0 of 5,564 |

It trains Builders exactly while its ground is contaminated (4,133 readings, and
none of the 1,486 after), and no Settler, Trader, Spy, support unit or religious
unit at all. Contamination of the center does not stop the districts.

The checks are `Game::training_places` and `Game::purchase_slot_open`
(`src/game/completion/training.rs`), which every menu asks; the tests beside them
hold the tables.

## What a city can buy, compared with the game's own list (2026-12-25)

`live_divergence` now compares purchases as well (`buy:gold:…`, `buy:faith:…` in
`menus`): what the game lists for a city against what our rules would sell there,
plots included. The game lists only what its owner can pay for, so the engine shops
with a full purse and the price is left to `board_gold_price` and
`board_faith_price`. Settlers and Builders are priced from the game's own cost: a
board does not know how many were trained. The same 40 games before and after:

| Readings | Both sell | The game alone | The engine alone |
|---|---|---|---|
| Units for Gold | 61,066 → 62,263 | 1,649 → 452 | 367 → 379 |
| Units for Faith | 19,439 → 19,542 | 146 → 43 | 129 |
| Buildings for Gold | 11,372 | 0 | 96 |
| Buildings for Faith | 516 → 575 | 60 → 1 | 0 |
| Districts | 124 | 1 | 0 |
| Plots | 306,188 | 48 | 417 |

Most of the 452 are Traders whose Trade Routes come from Great Merchants, which one
turn of the log does not show, and Builders in ruined cities on contaminated ground,
which these logs do not show either. Most of the 417 plots and the 96 buildings last one
reading: something was bought in the middle of the turn.

**Valletta sells Walls.** Its Suzerain buys every building of the City Center and
the Encampment for Faith, those without a `PurchaseYield` included: on 2,062
readings in 13 of 240 games Walls, Medieval Walls or Renaissance Walls were on the
list, and 69 were bought. The simulator refused them since August, when two games
had refused 99 orders. They cost half of what other buildings do: 40 Faith for Walls
of 40 Production. Theocracy's 15% adds to that half and does not follow it (25 Faith
for the same Walls, 75 for Medieval Walls of 110). A Flood Barrier costs 80 Faith at
Online speed on all 94 readings, however many tiles it guards. One game lost the
whole bonus from turn 102 on, and the Walls went with it (265 readings).

**A rebuilt board is not a new city.** The live board places our cities anew when it
is built. Victoria's first city on each foreign continent brings a melee unit, and it
came every time: in one of the 40 games a soldier who did not exist stood in
Manchester on 44 turns, and the seat could count on him. `Game::place_city` now places a city without what
founding one brings.

## Where a district and a Wonder may stand (2026-12-25)

The live board builds what the game's Production panel offers, so a rule of ours
that lists too much never shows there. `live_divergence` now takes the game's
answers off the board, lets the engine list the same city's work, and prints
where the two lists part (`menus`; `mirror::board_menu`). On the first 40 games
they agreed on 779,346 entries and on 784,740 district plots; 37,987 plots were
ours alone and 22 the game's alone. Each difference below was then counted in up
to 300 logged games.

**The ground.** A district goes on Floodplains, on Volcanic Soil and on what a
Builder could clear with the technology for it. Both columns of the shipped
`Features_XP2` (`ValidDistrictPlacement`, `ValidWonderPlacement`) name only those
two features:

| The plot holds | A district is offered |
|---|---|
| Geothermal Fissure | 0 of 533 |
| Woods or Rainforest that burn or have burnt | 0 of about 105 |
| an Antiquity Site the seat can see | 0 of 1,059 |
| an Antiquity Site it cannot see yet | like bare ground |
| Maize or Cattle, for the Maori, who harvest nothing | 0 of 86, 0 of 41 |

None of about 2,700 Wonders went up on a fissure, on burnt ground or on an oasis,
and a Wonder reads its ground the same way. Its own tile is excused once the work
is begun: what is found or burns there later does not take the site back. The
engine had let both on all of these. The settlement planner reads the features
too; it does not know what its player can see, so it still counts Antiquity Sites
as free ground.

**What has to be cleared first, and when.** A second count, on the same day, looked
up every plot in a city's three rings in the game's list for each district but the
Dam: 1,542,357 readings, every tenth turn of 330 games. Plots with one reason against
them and no other:

| On the plot | offered | refused | CIVVIS before |
|---|---:|---:|---|
| nothing against it | 649,342 | 527 | |
| a Bonus resource before its harvest technology (`Resource_Harvests.PrereqTech`) | 0 | 699 | waited for its improvement's: Stone for Mining, not Masonry |
| a Bonus resource, for the Maori | 0 | 1,144 | barred since the count above |
| the feature a Deforestation Treaty protects (outcome A) | 0 | 1,251 | barred Builders only |
| Geothermal Fissure, or Woods or Rainforest on fire or burnt over | 0 | 4,310 | barred since the count above |
| an Antiquity Site or a Shipwreck in sight | 0 | 10,148 | barred since the count above |

A Wonder waits for the same things. The game does not name a Wonder's plots, only
whether a city may build it, so these are cities where every plot CIVVIS allowed had
the same thing against it:

| On every plot | offered | not offered |
|---|---:|---:|
| nothing against at least one | 141,702 | 11,738 |
| a Bonus resource too early | 0 | 14 |
| Woods, Rainforest or Marsh before the technology that clears it | 0 | 208 |
| the same, under a Wonder that asks for it (Chichen Itza, Etemenanki) | 350 | 18 |
| Woods or Rainforest under the treaty | 2 | 110 |
| Rainforest or Marsh under the treaty, a Wonder that asks for it | 17 | 0 |

CIVVIS asked neither the technology nor the treaty of a Wonder. One that asks for a
feature stands on it and clears nothing. Not known: whether the treaty stops
Vietnam's districts and the Mbanza, which have to stand on Woods or Rainforest. No
logged game had both; CIVVIS lets them, as the game does for Wonders. The audit
(`tools/civ6_fidelity.py`) now compares which features take buildings; the Reef's and
the Volcano's rows were the only ones left to mark.

**The Canal** needs exactly two separate ways out, each open water or a City
Center, with land between them on both sides. That is the game's own text
("straight through the hex or bend by 60 degrees", no "three-way Canal junctures",
"a full land tile on each side"). A ring with one stretch of openings was offered 0
times in thousands of plots, and `...W.c` 136 times of 143. The engine asked for
any two openings.

Two Canals never touch: the library refuses a plot beside one, whoever owns it and
from the day it is placed (`ad0f68`). CIVVIS allowed it until 2026-12-26.

**The Panama Canal** needs a straight line through its tile that a Canal carries
on at one end at least:

| The two ways out | Offered |
|---|---|
| straight, and a Canal stands or could stand beside | 112 of 122 |
| at a bend | 10 of 120 |
| straight, with no such tile | 21 of 1,228 |

Each end is open water, a city, a Canal, or a plot of the same empire that could
take a Canal with the wonder's own tile counted as one of its two waters. That is
how the 43 placed ones with known surroundings stood in 330 games, and it is the
text's condition too. The wonder comes with a Canal on each end that has none of the
three. CIVVIS used to cut Canals on up to two neighbours that could take one *without*
the wonder, wherever they lay. These Canals leave the Woods or
Rainforest they cross (12 of 12), which an ordinary Canal clears (0 of 44 kept).

The game lays them out, unfinished, on the turn the wonder is begun, on the land of
whichever city of the empire holds the tile. No city can work on them: they stand when
the wonder does, and go when a rival finishes it first.

**What a building clears.** The improvement goes, Woods, Rainforest and Marsh go
(except under Vietnam's districts, the Mbanza and a Wonder that asks for them), and so
does a Bonus resource, on the turn the site is laid out:

| Laid out over a Bonus resource | the resource is gone | still there |
|---|---:|---:|
| a district other than a Canal | 2,400 | 0 |
| a Canal not beside a Panama Canal | 52 | 0 |
| a Canal of the Panama Canal | 10 | 6 |
| a Wonder | 557 | 1 |

CIVVIS left it under the building, where a Batey beside it and the suzerain of
Buenos Aires still counted it. What decides the 6 is not known; CIVVIS clears
those too. Luxury and strategic resources stay for their owner.

**The Golden Gate Bridge** needs land on two opposite sides, with water between
them both ways round.

**What a city may start.** Read from the same menus:

| | The game lists it | The engine had |
|---|---|---|
| Trader, with a free Trade Route | 25,208 of 25,239 | listed |
| Trader, with none (Traders on a route or waiting count) | 52 of 130,378 | listed |
| Trader, with the last route left to one another city trains | 22 of 5,567 | listed |
| Trader for sale, with the last route left to one another city trains | 8 of 46,625 | sold |
| Trader for sale in the city that trains the last one itself | 770 of 776 | sold |
| Battering Ram after Civil Engineering | 0 of 63,144 | listed |
| Siege Tower after Civil Engineering | 0 of 59,469 | listed |
| Repair of a building in a pillaged district | 5 of about 41,700 | listed |
| Repair of a building whose lower building is pillaged | 4 of 2,148 | listed |
| Manhattan Project without an Industrial Zone | 16,648 of 16,656 | not listed |
| Manhattan Project with the City Center in ruins | 0 of 2,275 | listed |
| a new City Center building with the Center in ruins | 0 of 4,262 | listed |
| Repair Outer Defenses beside the ruined Center's own repair (1,323 games) | 0 of 217 | listed |
| a City Center building, the Flood Barrier included, where the city was founded on flooded ground (567 games) | 0 of 621, in 21 cities | listed |
| the first building of any other finished, whole district on flooded ground (794 games) | 0 of 342, in 35 games; on dry ground 123,946 of 124,779 | listed |
| a Food Market or Shopping Mall with several finished Neighborhoods, the first placed on flooded ground (3,967 games) | 1 of 183, with a sound second one or not; with only a later one on such ground 217 of 217 | listed when any was whole |
| a district begun on ground that is flooded now (662 games) | 0 of 1,132; on dry ground 173,627 of 175,128. A city at work on it when the flood comes goes on, 87 of 91, and 57 were finished; set aside, it waits for a Flood Barrier | listed |
| a second Neighborhood, Dam or Canal while the city has one begun (441 games; `BuildQueue:HasBeenPlaced` in the game's own panel) | no city had two, in 10,369 readings with one | listed |
| a Flood Barrier begun before the sea took the last of the lowland (662 games) | 281 of 281; one not begun 0 of 2,442 | not listed |
| converting a power plant to the kind the Global Energy Treaty bans (567 games) | 0 of 814; to another kind 1,443 of 1,443, and under the treaty's second option 888 of 889 | listed |
| an aircraft with the Aerodrome's slots all taken (442 games, Aluminum and Oil in stock) | 0 of 389 with 2 planes and no building, 0 of 99 with 3 and a Hangar, 0 of 31 with 4 and an Airport as well; with one slot free 1,838 of 1,839. The slot of the City Center changes nothing | listed, and the plane went to the City Center |

A live board keeps a Trader on the map while its route runs, so there the game's
own menu answers for the Trader. Our AI kept its own count: the pinned reference
games are the same with the limit in the engine. The rows for the two great bomb
projects (`Projects.PrereqDistrict` is empty) lose their district, and a project
without a district is worked on in the City Center. The other 68 obsolescence rows
of the game's `Units` table already matched ours.

**After the change**, on the same 40 games:

| | Before | After |
|---|---|---|
| Entries both sides list | 779,346 | 780,321 |
| The engine alone | 147,865 | 90,803 |
| The game alone | 8,550 | 7,575 |
| District plots, the engine alone | 37,987 | 11,916 |
| District plots, the game alone | 22 | 22 |

76798 of the entries that are still ours alone are Wonders; a board cannot know which
ones a rival has built out of its sight. The 548 Traders that the game alone lists
fall in games whose seat had used a Great Merchant for a Trade Route or, as Mali,
entered a Golden Age: the engine has both rules, but one logged turn does not say
that it happened.

**The Nuclear and the Thermonuclear Device need no district either (2026-12-27).** The
game's table names none. 23 logged games list the first and 5 the second, on those turns in
every city whose list we saw. 1,547 of the 2,758 listings of the first and 240 of the 499 of
the second were in a city without a working Industrial Zone. CIVVIS asked for the zone.

The rules are in `src/game/city/passages.rs`, `district_sites.rs`, `production.rs`
and `production/menu.rs`; the tests in `src/game/city/menu_rules_tests.rs` and
`site_clearing_tests.rs`.

## One Archaeologist for each Archaeological Museum (2026-12-25)

`Unit_BuildingPrereqs` lets an Archaeological Museum support one Archaeologist
(`NumSupported` 1, on this row alone). The engine asked only for the building, so a
city could train one after another. What the game listed for a city with the museum
and Natural History, over the logged games that built one:

| The city | Archaeologist listed |
|---|---|
| museum empty and working, no Archaeologist alive | 23,186 of 23,592 |
| the Archaeologist it trained still lives | 0 of 1,252 |
| three Artifacts in the museum | 0 of 2,982 |
| the museum pillaged | 0 of 1,152 |

The other 406 of the first row were all read in cities at 0 health, whose Center is
in ruins and trains nobody.

An Archaeologist may dig on an enemy's land too: the game's test (`bcb318`) asks for one that
carries nothing and stands on the site, and the dig itself (`bcb508`) skips the broken promise
between civilizations at war. CIVVIS refused it.

Another city's Archaeologist is no hindrance (699 listed). What one digs up goes to
the museum of the city that trained it: 99 of 99 Artifacts, and three more came with
a captured museum. The engine still houses works anywhere in the empire. The rule is
`Game::museum_wants_an_archaeologist`, for training and buying alike.

## Pillage leaves Great Works alone (2026-12-25)

A pillaged building stops paying its own yields. CIVVIS closed its Great Work slots too,
so the works in it paid no Culture, Faith or Tourism until it was repaired, and a full
museum lost its theme. The game does neither.

| What was read | What it says |
|---|---|
| The host's own ledger of each city's yields, on the 260 city-turns in the logged games when a building holding works was pillaged or repaired and the works did not change | the line "from GreatWorks", Culture and Faith, was the same on 254; it rose on the other six, two of them for works in the Palace. A museum with all three slots full was in 99 of them, and the line was the same on 98 |
| The library's sum of a city's Great Work Tourism (`2a23dc`, `2a2448`) and its search for a free slot (`2a1bc0`, `2a1c64`) | neither asks whether the building is pillaged |

So a work in a pillaged building goes on paying, a full hall stays themed, and a new work
can go in. The building's own Culture goes, as before. An Archaeological Museum still
trains nobody while it is pillaged (above). For Sundiata's Market the live board goes on
reading a pillaged one as closed, which only makes its orders more careful.

**A tied score.** The expansion's three lines of the score have places in the order
that breaks a tie: `TieBreakerPriority` is 1030 for buildings, 1020 for foreign
cities of the player's religion and 1010 for Era Score, against 100 for civics down
to 30 for wonders. The engine counted buildings with districts and the cities with
beliefs, and put Era Score last. 🟡 That the highest number comes first is a reading
of the column's name; no logged game ended in a tie.

## What Secret access shows (2026-12-25)

`Visibilities_XP2` gives Secret access `EspionageViewCapital` and Top Secret
`EspionageViewAll`. The city banner (`HasEspionageView` in
`CityBannerManager.lua`) then shows what the rival city is making, and a click opens
its panel, in sight or not. Below that level the banner says "Increase Access Level
to view this city's details". Here a rival's city showed nothing at any level.

The observation now carries such a city's yields, buildings, districts, Housing,
Amenities, Loyalty, Power and current order (`Game::sees_inside_city`), and the page
opens the same panel without its buttons. Which tiles the owner has told Citizens to
work stays private. City-states and Free Cities are left out: only a civilization's
banner has the line. The AIs read the game itself, so nothing changes for them.

## A wonder takes its tile the day it is begun (2026-12-25)

A wonder of ours was under way on 13,771 turns of 330 logged games, 3,674 of them with
the city busy on something else. CIVVIS left the ground open until the wonder stood: its
Farm still fed the city, a district could take the tile, and the next city could begin
the same wonder.

| | The game | CIVVIS before |
|---|---|---|
| The improvement on the tile | gone on the day the wonder is begun, 1,805 of 1,805 | gone with the finished wonder |
| Woods, Rainforest, Marsh, a Bonus resource | the same day ("What a building clears", above) | with the finished wonder |
| A citizen works the tile meanwhile | 0 of 6,384 turns (half of the games) | could |
| The tile while the city builds something else | still the wonder's | open to anything |
| Another city of ours may build it too | 5 of 13,771 | could begin it |
| A rival finishes it first | the tile comes back bare | it had never been taken |
| Appeal for the tiles around it | from the finished wonder on | the same |

So a wonder begun holds its tile (`Tile::wonder_foundation`) until it stands, somebody
else finishes it, the city changes hands, a rival's border claim takes the tile, or the
sea does. A district's foundation already worked that way. Half of the work of a lost
wonder is still left over for the next build ("What a finished build leaves over").

The code is in `src/game/city/wonder_ground.rs`, with its tests beside it.

## Barbarian camps and soldiers, as logged (2026-12-24)

Civ VI writes what its Barbarians do to `Barbarians.csv` (camps wanted, standing
and added, land plots, and plots nobody sees, every turn), `Barbarians_Units.csv`
(each unit a camp raises), `RandCalls.csv` (each roll) and `AI_Behavior_Trees.csv`
(each raid). Four hotseat games, three at Deity on Online and one at King on
Standard, gave these rules (the places of camps come from two of them, whose maps
we also have):

| Rule | What the logs show | The engine before |
|---|---|---|
| camps wanted: 3 a full civilization, times the share of the land none of them sees, rounded down | 466 of 466 turns | 3 a civilization, always |
| a world short of a camp gets one, every turn | the same 466 | a roll of one in two, then six random plots, most of them useless |
| a new camp stands far from every camp so far, cleared ones too ([the whole rule](#where-a-barbarian-camp-stands-2026-12-25)) | the median of 32 stood on one of the three farthest plots | anywhere legal |
| only a full civilization's cities keep a camp away | 31 of 984 rose three tiles from a city-state's city; see "Whose sight counts" above | city-states too |
| a spare soldier every 7 turns (melee), 5 (naval) or 12 (cavalry) on Online, the first a turn early | 15, 10 and 25 at Standard | 15, 10 and 25 at every speed |
| one spare soldier in four is ranged, and five alive is the most | rolls of 100 under 25 | melee only, up to one party |
| a raid gathers for 5 turns on Online and 10 at Standard, then goes with whom it has | 11 of 14 raids and 2 of 7 left short when the time was up; the rest were whole sooner | 10 at every speed |
| a raid raises a unit a turn on Online, one every second turn at Standard | 21 raids, each logged with "spawn rate 2" | by level: one a turn from Immortal, else every second |

`LOGGED` in `src/game/barbarians/camp_tests.rs` holds sixteen of those turns, each
at the limit or one camp short of it.

What a full civilization sees of them, live (our own logged games, 17 Deity and 6
King) and in 24 simulated games each (144 seats, the same maps, all with the
[extra Settlers coming with the cities](#extra-settlers-and-builders-come-with-the-cities-2026-12-24)):

| | Deity live | before | now | King live | before | now |
|---|---:|---:|---:|---:|---:|---:|
| Different soldiers seen by turn 60 | 10.1 | 8.8 | 12.7 | 11.3 | 10.8 | 14.5 |
| Different Scouts seen by turn 60 | 2.9 | 3.2 | 3.8 | 3.3 | 3.5 | 4.7 |
| Soldiers within 3 tiles of a city, a turn, turns 21 to 60 | 0.83 | 0.39 | 0.55 | 0.79 | 0.66 | 0.88 |
| Camps known per 100 explored land tiles, turn 20 | 0.38 | 0.32 | 0.36 | 0.68 | 0.58 | 0.70 |
| turn 40 | 0.30 | 0.24 | 0.31 | 0.25 | 0.43 | 0.48 |
| Camps gone 20 turns after first sight | 75% | 64% | 56% | 71% | 38% | 37% |

The live figures are rough: one standard error is 1.6 soldiers and 0.21 soldiers
near a city at Deity, 3.1 and 0.28 at King.

The whole map at Deity, two hotseat games against the same 24 simulated ones:

| | Turn 10 | 20 | 30 | 40 | 60 |
|---|---:|---:|---:|---:|---:|
| Camps standing, live | 12, 9 | 11, 11 | 8, 9 | 5, 8 | 4, 7 |
| before | 6.0 | 6.0 | 5.5 | 4.5 | 3.0 |
| now | 11.0 | 10.0 | 8.0 | 6.8 | 4.5 |
| Land no full civilization sees, live | 71%, 75% | 60%, 63% | 41%, 43% | 28%, 26% | 18%, 26% |
| now | 68% | 53% | 34% | 22% | 9% |

City-states clear 2.1 camps a game by turn 100, before 0.5. They probably do live
too: five camps three or four tiles from a city-state were gone before any of the
five logged seats had seen them (the sixth seat keeps no log).

Four things are not settled.

- Simulated King seats leave camps standing too long, as the section on raids says:
  half of those they clear have stood for 54 turns, at Deity 26, and live Deity 22. So they
  meet more soldiers than live and know about twice as many camps at turn 40.
- By turn 60 the simulated world has had 13.9 camps, the live ones 18 to 20. Part of
  it is the two live games: their sixth civilization sat idle in one city. Five
  explorers of six would leave 61% of the simulated land unseen at turn 20 and 24%
  at turn 60, about what the live games show.
- Every logged Online game was at Deity and the Standard one at King, so the pace
  of a raid could follow the level. The speed fits better: both logged the same
  rate of 2, where `BarbarianAttackForces.SpawnRate` is 1 from Immortal.
- `BARBARIAN_CAMP_ODDS_OF_NEW_CAMP_SPAWNING` is 2 in the shipped data and shows
  nowhere in the logs.

A camp's Scout now walks its whole movement each turn, not one tile: live Scouts
cover two or three tiles on 39% of the turns they are watched.

## Units taken in battle (2026-12-24)

`src/game/unit_capture.rs`. Three rows of `ADJUST_UNIT_COMBAT_UNIT_CAPTURE` turn a
beaten unit into one of the winner's instead of killing it. We had one, and gave it
to one side:

| Row | Who has the odds | What becomes of the beaten unit |
|---|---|---|
| `CAPTURE_COMBAT_UNITS_AS_WORKERS` | an Eagle Warrior that strikes, and whoever strikes an Eagle Warrior | a Builder |
| `CAPTURE_PRIZE_SHIPS` | a Sea Dog that strikes a ship, and a ship that strikes a Sea Dog | the same ship |
| `TRAIT_CAVALRY_CAPTURE_CAVALRY` | Genghis Khan's light and heavy cavalry and Keshigs that strike cavalry, ranged cavalry included | the same unit |

**The odds** are in the host's previews ("7% chance of capturing enemy"): 50%, and
2.5 for each point by which the attacker's own Combat Strength, or Ranged Strength
if it shoots, is above the defender's. A Corps's 10 and an Army's 17 count, and an
embarked unit has its embarked strength; promotions, wounds, terrain and difficulty
do not. 41 of the 42 previews in eleven logged games agree, from 0 to 100; a Corps
of Cavalry on an Eagle Warrior had 92 where the rule says 100.

**What the rows do not say:**

- The first two have no requirement, and the host shows the odds to an Archer, a
  Crossbowman or a Horseman that strikes an Eagle Warrior. In
  `civvis-t12-20261222T152134Z` a Horseman of ours did on t71, and a Builder of ours
  with no movement stood on the tile in the next frame. No preview shows odds to
  the side that is struck.
- None of 241 blows of Eagle Warriors on barbarians had odds; one on a Free City's
  Courser had.
- A captured cavalry stands where it was beaten, with 25 hit points, no movement and
  no promotion (`civvis-t9-20261203T004851Z` t161, `civvis-t9-20261203T085120Z`
  t127), so the winner stays where it struck from.

**In the library** (2026-12-26, `36b514` and `adc810`):

- Attacker and loser are of one domain, so a ship makes no Builder of an Eagle
  Warrior, a unit on land takes no Sea Dog and an aircraft nobody. Before, a ship did.
- The attacker counts its best strength, Bombard Strength too: a Catapult has 67 in
  100 against an Eagle Warrior, by its 35 and not its 25.
- 2.5 a point, cut to whole numbers twice: 8 points are 69, -3 are 42 and -17 are 7,
  the odds the previews above print. The roll is 0 to 99 and may equal them.
- Only a loser who is a Barbarian cannot be taken. Barbarians take whom they beat.
- A unit that escorts another takes nobody in a fight: whoever it takes would have to
  join the two, which takes standing on their tile.
- A prisoner that cannot stand where it was beaten is lost: if another enemy unit is
  still there, a Settler or Builder too, or if a Builder made at sea cannot embark.
  Before, one stood beside the tile or took what was on it.

No logged capture had a second enemy on the tile.

## The Ptolemaic Cleopatra's Floodplains (2026-12-24)

From the rows of `TRAIT_LEADER_CLEOPATRA_ALT` alone: a resource she can see on
Floodplains of any kind pays 1 Food and 1 Culture more
(`src/game/city/leader_land.rs`), and Floodplains she owns give the tiles beside
them 1 Appeal where all others take 1 (`src/game/leader_appeal.rs`). Egypt's other
leaders have neither, and a game that names no leader plays the other Cleopatra.

## Closed: city-states learn what half of the majors know, and never revolt

A city-state here studied on its own few Science and never left the Ancient era:
Warriors behind Ancient Walls at turn 150. A live one keeps the pace of the
majors, whatever the difficulty and whichever mod the rivals play.

The log has no technologies of a city-state, but it has its score: 5 a city, 1 a
citizen, 2 a district, 2 a technology, 3 a civic. For one met by turn 14 every
later step can be read. Deity, Immortal and lower, six players, Online:

| Turn | Live: technologies / civics | The rivals we had met | Before | After |
|---|---:|---:|---:|---:|
| 60 | 17.8 / 13.6 | 20.3 / 14.0 | 9 | 24 |
| 100 | 32.8 / 24.1 | 35.2 / 24.9 | 12 | 39 |
| 150 | 50.4 / 35.4 | 51.6 / 36.4 | 16 | 59 |

**The rule.** On 1,538 city-state turns of 28 games the log named every
technology and civic of all five rivals. The count of those known to at least
three of the six majors is the city-state's own, 1.8 to 2.6 technologies apart on
average from turn 60 to 180; with two majors the gap is twice that, and with four
it grows from 1.3 to 9.5. It is the Barbarians' rule (`BARBARIAN_TECH_PERCENT`
50). At most one technology and one civic come on a turn: two on one turn are 1%
of 69,000 steps, and what it is owed arrives on consecutive turns.

**How it comes about (2026-12-28).** A visitor read the compiled rule (#12155), and the
Windows library agrees (`31bc80` for a technology, `26d2d0` for a civic). It is no gift of a
technology. When a major discovers something that half of the living majors then know, every
city-state gets all but 1 point of its cost, in the same moment, whether or not it knows what
that needs, and studies the last point itself. Two in one turn leave it one point short of
both. Nobody is helped when a major falls and the rest become a larger share, and no
discovery of a city-state counts. The Free Cities are helped alike. Their seat stands from
the first turn in the game and from the first revolt here, where it is given all that was due
(`Game::others_are_helped_to`, `Game::free_cities_catch_up`). Which study comes first is the
computer player's own choice: the nearest to done (`BasicAi::minor_research`).

This engine used to hand over the cheapest one each turn, finished.

**No strategic resources.** `CivilizationLevels` gives a city-state
`IgnoresUnitStrategicResourceRequirements` (`Civilizations.xml:189`; the Free
Cities have it false, `Expansion1_Civilizations.xml:17`). It paid Iron and Niter
here and so raised Warriors after it knew Iron Working. It now trains, upgrades
and fuels its units without them (`Game::units_need_no_resource`).

City-states our seat has met, Deity against RHAI v5: 65 live games, 60 simulated
maps each way (city strength as on the banner).

| Turn | City strength: live | Before | After | Walls: live | Before | After |
|---|---:|---:|---:|---:|---:|---:|
| 60 | 45 | 28 | 49 | 100 | 100 | 100 |
| 100 | 66 | 37 | 62 | 200 | 100 | 171 |
| 120 | 80 | 40 | 69 | 300 | 100 | 198 |
| 150 | 99 | 48 | 89 | 400 | 116 | 400 |

Their armies fit too. A city-state we lead, whose units the log lists in full,
has 5.8 soldiers at turn 60, 3.0 at turn 100 and 2.3 at turn 120, mostly
Men-at-Arms; here 4.8, 3.7 and 3.0, where it was 5.5 Warriors, Archers and
Spearmen at turn 120.

**Six units are enough (2026-12-28).** At war with no major, a city-state that has six units
gives every other the value of something it cannot build (`5130f0` in the Windows library).
All its units count, Builders too, and Free Cities are always at war. So does this one
(`BasicAi::minor_has_units_enough`). Below six, a city asks for the whole root of its
population as defenders (`3c0210`): three for a city of nine, four for one of sixteen. Here it
trains that many in peace, and never fewer than three, which fits what the led city-states
above have. The game may want more still, as it weighs soldiers against other work.

**Knowledge, measured again (2026-12-28).** With the rule as compiled, in twelve games of six
Deity players at Online speed on the default map, city-states know 0.6 technologies fewer than
half of the majors do at turns 60, 100 and 150, and the same civics or one fewer. Live ones
know 1.6 fewer. The rule that handed over a finished technology each turn left them 0.9 ahead.
Simulated majors still learn faster than live ones to turn 60, and their city-states with them.
Simulated rivals conquered 8 in 60 games; live RHAI v5 rivals at Deity had taken
a third of those we had met by turn 150.

**A city-state never revolts.** One outweighed by its neighbours went to the Free
Cities here: 129 of the 131 that changed hands in 20 simulated Deity games, most
of them from turn 90 to 130. Live, over 165,536 city-state turns of 141 games of
every level and rival mod, 171 lost their city: 137 to a rival, 10 to us, 1 seen
in the Free Cities' hands, 23 unknown. `IDENTITY_PER_TURN_FROM_CITY_STATES` 20
cancels the most the neighbours can press (-20), but not hunger or unrest on top
of it, and the rows do not say what does. So its Loyalty is held at 100
(`Game::loyalty_change_for_city_with_ctx`).

## One alliance of each kind (2026-12-24)

A player has one Alliance of a kind at a time, whoever it is with: the game
refuses a second with "You already have an Alliance of this type with another
civilization" (`LOC_DIPLOACTION_INVALID_REASON_YOU_HAVE_THIS_ALLIANCE`). The
engine asked that when an alliance was offered and not when it was signed, so two
offers of one kind that crossed were both signed. It asks both times now
(`Game::alliance_still_open`).

Two players have one Alliance between them, too: `GetAllianceType` answers with a
single kind. Offers of two kinds that crossed were both signed, and the second
replaced the first. The second is refused now.

## A team's alliances, and the friend who keeps it from war (2026-12-25)

Teammates "share a permanent diplomatic alliance" (Civilopedia, Teams). It is one
without a kind, and they may sign one that has a kind on top of it:
`DiplomaticStateActions` lists all five under `DIPLO_STATE_ALLIED` with
`TeamOnly="true"`, from Civil Service like any other. The engine took such an
offer but never listed it among the legal actions, so a person could not make it.
The computer players could, and hold nearly three at a time in a 4v4. The panel
also hid the ones they had.

A team goes to war as one, so one pact across the two sides stops all of it:
"Some member of your team is a friend or ally of a member of this player's team"
(`LOC_DIPLOMACY_ACTION_FAILURE_REASON_FRIENDLY_TEAM_MEMBERS`). The engine asked
only the two who were named, then tore up the friendships of the rest. In 24
league 4v4 games between computer players that happened 24 times, in 14 of the
games. `Game::pact_bars_war` asks every pair, for a surprise war, a justified one
and a Joint War, and a seat is shown its teammates' pacts so that it knows. The
same 24 games after it: never, and 46 fronts opened a game where there had been
62.

Not ported: teammates may also renew an alliance before it ends
(`DIPLOACTION_RENEW_ALLIANCE`, `RequiresAllianceSoonToEnd`). How soon is in the
game's code and not in its data, so here they sign again once it has run out.

## A Mound on a city-state's land (2026-12-26)

A Suzerain's Builders may improve its city-state's land. `MOUND_AMENITY_MAX_ONE`,
`MOUND_AMENITY_MAX_TWO` and `SKI_RESORT_AMENITY` are the three rows of an
improvement that pay a `COLLECTION_OWNER_CITY`, the city of the improvement's
owner. On a city-state's plot the builder has no city, and the host pays the
builder's Capital. The engine paid the city-state.

Seven Capitals had such a Mound in the last 1,200 logged games. Between them they
show 49 different stands of Mounds at home and abroad, and all 49 agree with this:

- The Capital counts its own Mounds and those on city-states' land together, up to
  one, or two with Natural History.
- One goes on counting when the city-state gets another Suzerain, or none.
- One that is pillaged does not count.

Buda had no Mound and got its Amenity on the turn after one was made at (21, 27) in
Granada (`civvis-20261223T050729Z`, turn 131). Angkor Thom lost its Amenity when the
Mound in Jakarta was pillaged and had it again within the turn that another was made
in Valletta (`civvis-20261223T060358Z`, turns 146 and 164).

`Player::improved_abroad` lists the plots. No logged game has a Ski Resort on a
city-state's land, so that rests on the row alone. The other improvements'
Amenities are the improvement's own (`COLLECTION_OWNER`) and stay with the city
that has the plot.

## A Wonder razed or drowned (2026-12-26)

A World Wonder goes when its city is razed or the sea covers its plot. The engine
forgot one that drowned, so another city could build it again, and left the ruins
of a razed one standing on its plot, where nothing else could go.

The logs of 1,200 games hold 150 Wonders of ours that went, 75 razed and 75 drowned.
All 150 left bare ground. None was in any city's list of builds again, on 5,168
turns. `Game::lost_wonders` remembers them now, and the plot is free.

**What else a razing takes.** The city's improvements go with it, 89 of 89 on the
plots of the last 14 cities of ours that were razed with a Wonder. The engine left
them. Resources (60), features (66) and roads (106) stay, and so they do here.

**The Temple of Artemis leaves its Amenities.** Thirteen of the 150 were Temples of
Artemis. A Camp, Pasture or Plantation that had the Temple's Amenity kept it in 17
cities, and one made nearby afterwards had none in 5: 692 of 692 readings. The host
asks whether the Temple is near when one of the two is built, and not when the Temple
goes. It asks again on a repair: Évora's Camp paid for 25 turns after the Temple had
drowned, was pillaged, and paid nothing once repaired, for 57 turns
(`civvis-t12-20261215T174136Z`, turns 164, 189 and 195). No other Wonder's effect hangs on somebody else's improvement in
this way: the rows of the Colosseum and the Statue of Liberty are their own.
`Player::artemis_outlived` lists the plots.

**An improvement is whoever has the land's.** The host names the new owner as its
owner when the land passes: all 477 plots that came to us in 250 games, and no
reading of anybody's went back. So a Mound in a city-state that somebody conquers
stops paying its builder. `tile.improvement_owner` kept the builder.

## Whose Amenity the Temple of Artemis and Pamukkale give (2026-12-25)

**Temple of Artemis.** The rows (`TEMPLE_ARTEMIS_CAMP_AMENITY` and its Pasture
and Plantation twins) sit on the improvement and pay a `SINGLE_CITY`: the one that
owns the Camp. All they ask is a working Temple within 4 tiles of the
improvement, whoever built it. The engine paid the Temple's own city for every
Camp of the empire in reach. In 300 logged games:

| City-turns | Amenities from improvements equal the city's own Camps, Pastures and Plantations in reach |
|---|---|
| the Temple's own city | 8,162 of 8,168 |
| another city of the same player, one or more in reach | 8,037 of 8,117 |
| a city of ours, a rival's Temple in reach | 1,300 of 1,304 |
| our own Temple still being built | none paid, 603 of 603 |

An improvement or a Temple that is pillaged pays nothing ("Closed: what a
pillaged district is still worth"). A player's view of the board counts a
rival's Temple only once it has seen it. Until 2026-12-27 a live board also lost it for as
long as a city of ours worked on an ordinary Temple: `BUILDING_TEMPLE` was read as the
beginning of `BUILDING_TEMPLE_ARTEMIS`, and a wonder of our own making is not standing yet.
A University did the same to the University of Sankore.

**Pamukkale.** `PAMUKKALE_AMENITY` asks whether the city has the feature, so its two
tiles pay 1 between them and not 1 each. The second Amenity
(`PAMUKKALE_AMENITY_ENTERTAINMENT_COMPLEX`) reads as if the wonder had to be
beside an Entertainment Complex, and the text says so. But the subject of the row
is the city, and the library looks around the subject's plot, the City Center.
Seven cities had the wonder in 330 logged games:

| Entertainment Complex | Cities | Amenities |
|---|---|---|
| none beside the wonder or the City Center | all seven | 1 on all 1,581 readings, with one tile or both |
| another city's, beside the wonder and 3 tiles from the City Center | Anashan | 1 on all 183 readings |
| its own, beside the City Center and 2 tiles from the wonder | Con Cuông | 2 on 154 of 156 readings, from the turn it was finished |
| the same one, pillaged | Con Cuông | 1 on 151 of 168 readings |

So the City Center rests on one city, and that the wonder's own tile does not
count on another. The readings that differ came just after the district was
pillaged or repaired: the host was some turns late to notice, and the engine is not.

**India on a live board.** A board rebuilt from a live game keeps the pressure of a
city's majority religion alone, so India's Amenity for each religion followed
counted one. It now reads the rows of the city's banner.

## A Winged Hussar pushes a pair back as one (2026-12-25)

"Pushes defending enemy units back from their hex in any battle where they score
more damage" (Winged Hussar, `HUSSAR_FORCE_RETREAT`). The engine moved the
defender alone, so a support unit linked to it stood a tile away and still
linked. The two now go together to a tile that takes both (`Game::force_retreat`). A
Hussar that is hurt more than it hurts pushes nobody ("Six more rules of a fight").

**Where it goes, and what follows (2026-12-26).** This is the library's word (`374c4c`), and
the logs agree (2026-12-27). In 1,900 logged games a Hussar hurt a unit more than it was hurt
31 times without killing it. It stood on the unit's tile afterwards 27 times, and in the other
four it was out of sight or gone. Of the 25 units still in sight after those 27, 20 had gone
straight away from it. Two went to the clockwise neighbour, past a Mountain and past a
soldier, one of them with the other neighbour free. Three went to that other one, two of them
with soldiers on both tiles before it. One unit with soldiers on all three stayed. After six
more that hurt the Hussar at least as much it had not moved in five, and is out of sight in one. How hard a cornered unit is hit is the
library's word alone:

| | The library | CIVVIS had |
|---|---|---|
| The tile | straight away from the attacker, else its neighbour clockwise, else the other | the first of the three in map order |
| The Hussar | moves onto the tile left behind | stayed |
| No tile takes a linked pair | they stay and are cornered | the defender went alone and the link ended |
| Cornered | the blow is rolled again with the attacker 10 stronger, and what that does beyond the first is added: about 15 at even Strength | 10 more damage |
| Cornered and killed | the Hussar stays | the unit stood on with no health left |

## Who the next Great Person is (2026-12-25)

The engine used to offer every Great Person class in a fixed order — by era and
then alphabetically by identifier — and kept offering people from eras the world
had already left behind. In Civilization VI, the next individual in a class is
drawn at random from the unrecruited people of the earliest era that still has
someone left and that the world has not passed; whoever was already on offer
stays until recruited, and nobody new enters once the world reaches the Future
era. All 551 Great People drawn in six logged games fit this rule, and so do
3,239 new offers recorded in live ladder games (107 of those were of the era
just passed, all observed on the turn the world era changed).

`Game::refresh_great_person_offers` now draws uniformly from `Game::next_in_class`
using a dedicated deterministic stream (`Game::disaster_rng`), so recruiting a
Great Person does not perturb the game's other dice. Recording the drawn
person's price in `great_person_offer_costs` identifies who is on offer without
adding a new saved field, and saves from before 2026-12-25 without recorded
offers fall back to the first eligible person in `next_in_class`. On a live
board, `apply_great_person_points` calls `Game::name_great_person_offer` so the
engine holds and values the individual the live host names rather than its own
draw (`src/game/great_people.rs`, `src/mirror/great_people.rs`).

## What Kupe, Bolívar and Laurier were never given (2026-12-25)

Every trait of every leader in the shipped database was read against the engine.
These three are the ones a simulated game plays (each leads its civilization by
default) whose missing part shows from the first turns.

| Shipped rows | What the simulator does now | In the logged games |
|---|---|---|
| `SCIENCE_PRESETTLEMENT`, `CULTURE_PRESETTLEMENT` | Kupe has 2 Science and 2 Culture a turn while he holds no city | all 8 games of Kupe with a first turn on record |
| `POPULATION_PRESETTLEMENT`, `BUILDER_PRESETTLEMENT` | the city that is his only one starts with 2 Citizens and a Builder | the same 8 |
| `TRAIT_LEADER_COMANDANTE_GENERAL_GUARANTEE_*` | one Comandante General joins Bolívar on the first turn of every world era from the Classical on, in random order, none twice | 14 of 14 games |
| `{TUNDRA,SNOW}[_HILLS]_PLOT_COST` -50 | Tundra and Snow cost Canada half, rounded down | 25 and 12, 30 and 15, 35 and 17, 45 and 22, 55 and 27 in three games |
| `{TUNDRA,SNOW}[_HILLS]_RESOURCE_EXTRACTION` 100 | a strategic source under them pays Canada its own 2 or 3 a second time | a lone cold source: 4 Iron or Niter in 570 readings, 6 Coal or Oil |

`TRAIT_LIBERATION_WAR_PREREQ_OVERRIDE` is Robert the Bruce's: he can declare a War
of Liberation with Defensive Tactics, where others need Diplomatic Service.

`PLANTATION_NEGATIVE_LOYALTY` -2 is on the Plantation, for Lincoln: each one costs
its city 2 Loyalty a turn. In eight logged games our Loyalty for a city of his was
exactly 2 too high in 1,116 of 1,587 readings with one Plantation and 4 too high in
321 of 357 with two. A pillaged one costs nothing (47 readings, all exact without
it).

**What a Comandante does.** He is a unit, as a Great General is ("Generals and
Admirals stand on the map"). In 250 logged games 1,491 of 1,492 of them first
stood in the most populous city with an Encampment, or in the Capital while there
was none. While he stands on the map every land unit of Bolívar's within 2 tiles
has 5 Strength more, of whatever era, and no Movement. Of 4,969 logged blows
struck there by the last board before them, 4,501 name it.

He retires once, on a tile the `ActionRequires` columns of
`GreatPersonIndividuals` allow:

| Comandante | Where | His deed |
|---|---|---|
| Sucre | a tile without a soldier | the strongest land unit there is, on that tile, with a promotion and no resource to maintain |
| MacGregor | with a land unit that can earn a promotion | that promotion, and half the unit's Gold price. 12 of 15 logged payments are exactly that: 40 for a Warrior, 80 for a Horseman, 180 for a Crossbowman on Online |
| Piar | with a land unit | 7 Strength for it |
| Nariño | anywhere | a Trade Route, and a Trader in the nearest city |
| Santander | anywhere | a Governor title |
| Páez, Mariño | within 2 tiles of cavalry, or of melee or anti-cavalry | 4 Strength for all of those within 2 tiles |
| Montilla | within 2 tiles of a land unit | 4 Strength against cities and Encampments for all within 2 tiles |
| Ribas | within 2 tiles of an enemy soldier | 30 damage to every enemy unit within 2 tiles |
| Urdaneta | within 2 tiles of a land unit | every land unit within 2 tiles can move and attack again. Builders, Settlers and Traders had their Movement back too in the logged games |

Whoever retires heals the Llaneros within 2 tiles. The Strength stays with the
unit (`Unit::wonder_lore`).

Until 2026-12-26 the simulator kept no unit for him: he did his deed at once from
nowhere, it reached 1 tile where every row says 2, Urdaneta did nothing, and
nobody had the 5 Strength. Of 31 logged soldiers who stood two tiles from Mariño
or Páez when he retired, 29 fought with his 4 Strength afterwards. "Nearby" in the
two columns that ask for a class is 2 tiles as well, by the game's own words when
it refuses ("Must be within 2 hexes of a valid unit").

🟡 That a unit Urdaneta sets going again may also rest that turn is read from its
Movement alone.

**Not modelled:** whether a policy
card's extra unit is doubled for Canada, as no logged game had the card and only
cold sources. On a live board the host hands all of this out itself.

## Whose units a storm leaves alone (2026-12-25)

- `TRAIT_BLIZZARD_PREVENTION_SIGNIFICANT` and `_CRIPPLING`, Russia's, and
  `TRAIT_HURRICANE_PREVENTION_CAT_4` and `_CAT_5`, Hojo Tokimune's: no unit of
  theirs is hurt or killed in a blizzard, or in a hurricane, wherever it stands.
- `TRAIT_BLIZZARD_DOUBLE_DAMAGE_*` and `TRAIT_HURRICANE_DOUBLE_DAMAGE_*`, 100: a
  unit whose civilization is at war with them loses twice as much to that storm
  while it stands in their territory.

The game's text for both abilities says the same and speaks of units alone:
improvements, districts and buildings are struck as anybody's. The effect of a
storm on a unit is not in the logs, which do not name storms, so this rests on the
shipped rows and that text. The simulator had neither rule.

## What Poundmaker, Qin, Jadwiga and Gilgamesh were never given (2026-12-25)

Four more civilizations a simulated game plays whose trait had a part missing.

| Shipped row | What the simulator does now | In the logged games |
|---|---|---|
| Poundmaker, `TRAIT_ALLIANCE_SHARED_VIS` | he and any ally of his see what the other sees and get each other's explored map, whatever the Alliance and its level (`Game::alliance_shares_sight`) | see below |
| Qin, `TRAIT_CANAL_UNLOCK_MASONRY` | a Canal needs Masonry, not Steam Power (`Game::digs_early`) | all 22 games of `LEADER_QIN` had it in a city's list before Steam Power, 13 on the very turn of Masonry; no game of `LEADER_QIN_ALT` and none of 60 others did |
| Jadwiga, `TRAIT_CULTURE_BOMB_CONVERTS_CITY` | a city that loses land to a Polish Culture Bomb takes the faith most of Poland's cities follow (`outright_conversion.rs`) | twelve cities of players, city-states and a Free City gained double the Pressure of a conversion to Poland's own faith; those that followed it already gained nothing |
| Gilgamesh, `TRAIT_ADJUST_ALLIED_WAR_DISCOUNT` 150, `_JOINTWAR_EXPERIENCE` 5, `_JOINTWAR_PLUNDER` 100 | no Grievances for joining an ally's war; what a unit learns fighting the common foe, one unit of the other learns too within five tiles; what one pillages from him, the other gets as well (`enkidu.rs`, and "Six more rules of a fight") | not seen: one game of 82 had him fight beside an ally, and their armies never met |

**What allies share.** Four first-level Alliances with Poundmaker, three of Research and
one Military, one of them a rival Poundmaker's with us, showed all of the ally's land on
every turn they lasted: 40 of 132 known tiles in sight became 135 of 135, 13 of 80 became
114 of 114, none of 179 became 180 of 180. When one ended, 177 of 177 became 13 of 178. An
Alliance of Research without him showed none of 114. The ally's explored map comes along,
and stays. On the turn they agreed, 13 of 16 Alliances with him brought between 73 and
1,032 tiles that were not in sight, and the other three came after an earlier one in the
same game; of 249 Alliances without him one brought 99 and the rest under 60. The same
happens in a Military Alliance as it reaches its second level, 120 to 815 tiles in all
six logged, which the simulator had already.

A Religious Emergency shares no sight: `EmergencyAlliances.ShareVis` is 0 for it and 1 for
the other hostile ones. The simulator kept its members' maps apart but let each see through
the units of the others. No logged seat of ours was in a hostile one; an Aid Request, 0 in
the same column, showed nothing in eleven cases.

**What a conversion adds.** The game does not clear the other faiths out of a city it
converts at one stroke. The new faith gains, on top of what it had,

    others + (odd Citizens: all ÷ Citizens) + 1

where `others` is the Pressure of every other row, the one of no faith included, and
`all` counts the new faith's own as well: half the Citizens, or the first whole one past
half. Of 213 cities turned to another faith in one turn, 188 fit within the Pressure the
turn itself brought, and those where that is known fit to the cent: others of 3,469.64 in
a city of 16 gave 3,470.64; 8,070 in one of 17 gave 8,545.70; 1,912.83 in one of 15 that
had 1,133 of the new faith gave 2,116.88. Twelve of the other 25 grew or shrank on that
turn; the rest are not explained.

A Polish Culture Bomb adds it twice. All twelve cities that gained exactly double took
Poland's own majority faith, and none was Poland's: 2 × 1,755 for ours of ten with 1,754
of others, 2 × 1,520 for a Free City of two with 1,519, 2 × 3,554 for ours of eleven.

The Rock Band's Religious Rock uses the same function. It used to put the faith level with
the rest and, where that seated too few, at the rest times the Citizens, which could make
the faith of a city of 17 sixteen times as strong as the game does. It also set the
Pressure instead of adding to it, so a band could weaken its own faith.

## Which units a Strength bonus reaches (2026-12-25)

A card, a government or a trait that gives units Combat Strength grants them an
ability, and `TypeTags` lists the classes that have it. The simulator gave most of
them to every unit. The previews name each bonus, so on the turns when every ordinary
unit of a player had one, the others could be asked too (`strength_reach.rs`):

| Bonus | Leaves out | In the logged fights |
|---|---|---|
| Fascism, its card, Finest Hour, the Raven King's levies | Giant Death Robots, Warrior Monks, Aircraft Carriers | robots 0 of 63, aircraft 369 of 372 (Fascism) |
| Digital Democracy's -3 | the same | robots 0 of 78, Monks 0 of 14, aircraft 32 of 32 |
| Global Coalition, Cyber Warfare | the same and aircraft | no robot of 39 and 10 |
| Taxis | aircraft, Aircraft Carriers | aircraft 0 of 24; robots 7 of 7, Monks 6 of 6 |
| Lady Six Sky | Warrior Monks, Aircraft Carriers | aircraft 38 of 38 |
| Gorgo, Tomyris | robots, Monks, the War Cart | robots 0 of 6, Monks 0 of 3 (Gorgo) |
| Montezuma, Philip II, Barbarossa, Roosevelt the Rough Rider, Hojo Tokimune | those and cavalry that shoots | robots 0 of 7 (Philip); aircraft 24 of 24 (Montezuma) |
| Great Generals, Comandantes, Ba Trieu | robots | robots 0 of 4 (Generals) |

Lautaro's ability leaves robots out as well, but his trait also pays the player's units
and 4 of 4 robots had it, so they keep it. War Carts and shooting cavalry are read off the
tags alone.

**Ranged attackers had no Taxis, Finest Hour or Global Coalition.** Those were in the
melee sum only. 322 Archers and 174 Crossbowmen of Byzantium's were previewed with Taxis.

**Frederick Barbarossa had no +7 against city-states** (`TRAIT_COMBAT_BONUS_CITY_STATES`),
and Germany plays him unless a board shows Ludwig. Six logged blows of his named it, all by
units that shoot. It is a row of `leader_combat.rs` now.

**Where Global Coalition counts** is as "Whose tile a combat row asks about" has it from
the library: all 175 logged fights that named it were on the player's own land (138) or that
of a city-state it was Suzerain of (37), and six attackers who stood at home and struck out
of it had nothing.

**An air strike is a fight like any other.** The strike of an aircraft on a unit had its
base strengths, promotions and governments, and nothing else. In 2,468 logged ones, 968 of
the aircraft and 1,176 of their targets had a bonus there was no term for:

| Side | Bonuses that were missing |
|---|---|
| The aircraft | Diplomatic Visibility 550, an Emergency 248, religion cards and Philip II 178, Garrison Commander 83, other leaders 60, a Military Alliance 10 |
| The target | terrain 714, religion cards and Philip II 293, Visibility 178, Lautaro 78, Global Coalition 56, Cyber Warfare 39, Garrison Commander 28 |

It is now the ranged exchange with three differences:

- a unit with Anti-Air Strength defends with that, with all its player's bonuses, and has
  nothing from terrain, Fortify or a robot's armor (0 of 253);
- promotions against `COMBAT_RANGED` (Tortoise, Barding, Reinforced Hull) do not count:
  a strike from the air is `COMBAT_AIR`;
- the aircraft's own promotions.

**A shield against archers is none against siege guns.** Tortoise, Barding, Reinforced
Hull and the Ngao Mbeba's shield all ask for `COMBAT_RANGED`, and a shot by a unit with
Bombard Strength is `COMBAT_BOMBARD`. The previews named one of the three promotions in 357
of 26,789 shots by ranged attackers and in none of 1,724 by siege units. Where a unit had
shown one to a ranged attacker on the same turn, siege units met it in 0 of 12.

`civvis_orders --audit-previews` scores these strikes apart (`air`), and planners that ask
`ranged_strike_strengths` about an aircraft get the same figures.

**What the preview audit says now** (`civvis_orders --audit-previews`, 40 logged games full
of aircraft; "before" has all of this section but the fuel and embarked rules):

| Our figure is the game's | Before | Now |
|---|---:|---:|
| our units against cities, 2,557 | 1,775 | 2,163 |
| our units against units, 4,388 | 3,908 | 3,935 |
| our aircraft against units, 1,582 | 880 | 1,121 |
| the units those aircraft struck, 1,582 | 1,063 | 1,090 |

Of the 461 aircraft still off, most are the target of an Emergency, which a replayed board is
not told. The embarked units still off belong mostly to city-states, whose era it cannot see:
it takes them for Ancient.

**A unit without fuel shot and flew at full Strength.** The penalty of "What an unpaid
fuel bill costs" stood in the melee sum alone. In the 40 logged games below, the shots and
strikes that named it were off by exactly that figure for 428 Jet Bombers, 235 Bombers, 61
Giant Death Robots, 6 Missile Cruisers and 5 Artillery, and right for none. It now counts
in Ranged, Bombard and Anti-Air Strength too (`unpaid_fuel_strength`).

**A unit at sea keeps every bonus (2026-12-27).** It has its player's era Strength in place
of its kind's own, and all the rest as on land: cards, promotions, its own ability, Support, terrain, leader
and difficulty. This section said until today that it has nothing else, from 2,253 previews
that name only its wounds and its player's fuel. The preview is wrong and the fight is not.
`0xad5998` works out what a fighter brings and also writes the preview's lines. For an
embarked unit it prints "Adjusted base strength when embarked" and stops, but only when it
was given lines to write (`0xad5c94`). A real fight (`0x370b14`) gives it none, and it goes on
to add everything.

The damage shows it. The Strength of our embarked units behind 576 hits by Barbarians, less
the era's, a Corps' and the wounds', in games without a mod that changes rules (least
squares):

| The unit has | Shot at | Struck by a ship |
|---|---:|---:|
| nothing of these | 0.8 ± 0.3 | -1.0 ± 0.4 |
| Tortoise (+10 against shots) | 9.9 ± 0.9 | 3 fights |
| Discipline (+5 against Barbarians) | 3.5 ± 0.9 | 3 fights |
| a Reef under it (+3) | 2.2 ± 0.9 | 3.6 ± 1.6 |
| each unit of ours beside it (Support, +2 in melee) | 0.9 ± 0.4 | 1.9 ± 0.7 |

On Deity the computer players' embarked units took what a Strength 4.8 ± 0.3 above the
preview's would, over 380 of our attacks: their difficulty bonus is 4.

**A unit at sea does not strike back (2026-12-27).** In melee the game skips the defender's
blow if it is embarked (`0x370bc8`). In 330 logged games 639 of 640 such attacks on our units
cost the attacker nothing, and the last was on a Giant Death Robot, which fights in water as
on land. CIVVIS let the unit strike back. `Game::strikes_back` says who does.

**Not changed:** the controllers still count on a blow back when they weigh such an attack,
and on a live board the planner still takes the host's preview for what an embarked enemy
brings.

**Not measured:** fights between aircraft, which still have none of these but the two
cards.

## A wounded aircraft pays for its wounds twice (2026-12-25)

A unit loses a tenth of a point of Strength for each hit point it lacks. An aircraft on a
strike loses that **twice**: once for the wounds it took off with, and once more for the
wounds it has over the target, after anti-air guns have fired at it. When nobody fired,
those are the same wounds.

The preview names the first as "Damaged unit" and the second as "due to damage from
anti-air", and prints that line only if there is anti-air fire. Without any, its total is
lower than all it names. Over the 888 logged games:

| Strikes by our aircraft | The total is what this says |
|---|---|
| wounded, no anti-air fire | 684 of 693: at 85 hit points -1 is named and 3 are gone, at 20 it is -8 and 16 |
| anti-air fire on the way | 156 of 170 (the other 14 also miss a promotion or the -17 against land units) |
| unwounded, no anti-air fire | nothing to lose |

Land and sea units pay once: of 2,373 wounded attackers in 40 games none lost more than
its preview names.

**The blow is struck with it.** Damage done, against what the game's own totals say it
should be with one penalty and with both (natural logarithm, unit targets that lived):

| Hit points | Strikes | One penalty | Both |
|---|---|---|---|
| 100 | 516 | +0.013 +- 0.013 | the same |
| 80 to 99 | 56 | -0.017 +- 0.040 | +0.035 +- 0.040 |
| 60 to 79 | 26 | -0.059 +- 0.053 | +0.059 +- 0.051 |
| under 60 | 35 | -0.171 +- 0.067 | +0.051 +- 0.060 |

By regression 0.95 +- 0.33 of the second penalty reaches the damage. A Bomber at half
health therefore strikes at -10, not -5: a third of its damage gone instead of a sixth.

Against another aircraft or the guns it pays once, as the library has it (next section).

In the engine: `air_strike_strength` (`src/game/air_combat.rs`), read by the strike and
by every forecast through `ranged_strike_strengths`, `ranged_city_strengths` and
`shot_strength`.

## An air strike always lands (2026-12-26)

The engine shot an aircraft down before it could strike, and the fighter that met it
took nothing back. What follows is read in the installed game's library (`GameCore_XP2.dll`) and, where the logs
show it, checked against 26,591 air strikes in 700 games. **No logged game shows a fighter
intercept**, so that part rests on the library and the Civilopedia.

**Everybody fires, and the damage is dealt at the end.** An aircraft that is shot down
has struck all the same.

**Who meets it: one fighter and one gun at the most.** The fighter is on patrol over the
target tile or a tile beside it; the gun has an Anti-Air Strength, stands on one of those
tiles and is not embarked. Neither is the unit under attack. The stronger one is chosen by
its strength against this aircraft, wounds and promotions counted and support not. Of
equals the target tile's comes first, then northeast, east, southeast, southwest, west and
northwest.

**Fighter and aircraft trade blows**, both with Combat Strength, a bomber too. The gun
fires and takes nothing back.

**A target with a gun of its own fires back** at the aircraft on top of the other gun,
with the strengths of the strike itself.

**Support** is 5 for each other fighter on patrol, or gun, of the same owner on the six
tiles around, times the health it has left. It counts against aircraft and not against a
missile. A struck ship shows its 5 in 51 of 84 previews with another gun near and in 12 of
529 without. Victor's 25 likewise is for a target tile in his city, wherever the gun is.

**What the aircraft strikes with** has its wounds twice, the second time with what was
just done to it, past its last hit point if need be (section above).

**Only a fighter can strike a patrol.** An aircraft whose Bombard Strength is the higher
is offered no target where nothing but a patrol is.

**Experience**: the unit struck learns as from a shot, the fighter as in a melee, the gun
nothing.

**Pillaging and nuclear devices** need half the aircraft's health to be left after the
fire on the way, a Superfortress any at all. A bomber below that loses its device. A
bomber or a submarine that is below it already may not launch. A submarine's missile meets a gun alone, and it is not hurt itself. A silo's is fired at with
the gun's strength against the ranged strength of the silo's city; without Walls that is
none, the blow is 65, and the missile never arrives if a gun of the enemy's is near.

In the engine: `src/game/air_combat.rs`.

**Which unit of a tile is struck** (the same reading): the one with the highest Combat
Strength of its kind, Corps and Army counted, or its era's strength if it is embarked.
Wounds, ground and promotions have no say, and the first of equals is taken. The engine
took the one that would defend best (`Game::who_is_struck`).

## Six more rules of a fight (2026-12-26)

A visitor who knows the game's code listed where the simulator parts from it. These were
confirmed here, each in its own way.

| Rule | How it was confirmed | The engine had |
|---|---|---|
| An Encampment behind its walls takes the share of a blow its walls have lost, as a city does | one function of the library serves both | 1 above 80% of the walls, half to 20%, then all |
| A Winged Hussar pushes a unit back "in any battle where they score more damage" | the shipped text | in any battle the defender lived through |
| Ambiorix's +2 is for each unit beside his that can fight, whosever it is | library; 513 of 712 melee fights show exactly one more than he had of his own, 58 the same number | his own alone |
| A Carolean has 3 for each point of Movement left and its share of a part: +2 is printed for 0.75 left, +5 for 1.75 | library; the previews | whole points |
| A promotion heals 50 a unit with a Combat, Ranged or Bombard Strength, so no Apostle and no Rock Band | library, the one place that reads `EXPERIENCE_PROMOTE_HEALED` | every unit |
| In Gilgamesh's war **one** unit learns along: the nearest within five tiles of the tile attacked, of those that can fight and have no promotion to take | library | every unit within five tiles |

**Gilgamesh's company is wider than the text.** The library looks for a leader with his
trait who is at war with the foe, and takes him and those of his allies who are at war with
it. It never asks whether the one who fought or pillaged is among them, so a stranger's
fight with the same foe teaches Gilgamesh's unit, and a stranger's pillaging pays him and
his allies as much again. Shots at a city and a city's shots are shared as well, storming a
city is not (`Game::company_against`).

**Marauding and Urban Warfare count against a city.** Their rows ask that the player
attacks (or, for Urban Warfare, fights in melee) and that the tile fought over has a
district (`REQUIREMENT_PLOT_HAS_ANY_DISTRICT`). A City Center and an Encampment are
districts. The previews name Marauding on 61 attacks on cities; in the 26 of them compared
with the engine it was the whole +7 that was missing. Urban Warfare is in no log and is
read the same way.

## Great Person bonuses add up, and a project pays a flat award (2026-12-25)

**The empire's percentages are one kind of row** (`ADJUST_GREAT_PERSON_POINTS_PERCENT`):
Classical Republic's 15, Kongo's 50 for three classes, and the 100 of the World Congress's
Patronage resolution. The game adds them. CIVVIS added the first two and multiplied by the
third. In 260 logged games, the class the resolution named:

| Held with it | Readings | 1 + the sum | The product |
|---|---|---|---|
| Classical Republic | 249, in 22 games | 249, at 2.1484 | 0, at 2.2969 |
| Kongo's 50 | 11 | 11, at 2.5 | 0, at 3 |

(The game keeps 256ths: 1.15 is 1.1484.)

**Nothing raises what a finished district project pays.** The award is
`floor(base * (1 + 7 * progress))`, and CIVVIS then applied Pingala's Grants, the
government and the resolution to it. The game's rate for a turn includes the award, so a
one-turn jump shows it. Jumps with one project of the class running:

| In force | Jumps | The bare award | The award raised |
|---|---|---|---|
| nothing | 416 | 390 | 6 at twice (two projects) |
| Classical Republic | 17 | 16 | 0 |
| Patronage, more points | 7 | 7 | 0 |
| Pingala's Grants in that city | 18 | 15 | 2 at twice |

**They are the turn's points in every way** (2026-12-27). Once a class has nobody left, its
points turn into Faith, and the award with them: it is in the Faith the game shows for the
turn on which the project ends, and in the bank on the next. After 226 logged finishes of a
class we could no longer earn, the bank grew on the next turn by the whole rate 160 times,
by more 22 times, by less 43 times (as when Faith is spent), and by the rate without the
award never. CIVVIS banked the points and paid no Faith. They count toward the World's Fair too, as all points
do (library `993280` adds the turn's points in one sum).

What a player holds steps by the same amount in 128,802 of 129,899 readings. Not known: a
project finished while Patronage stops the class. None is logged, and it still pays none.

**A district project's price is cut from the exact number** (2026-12-25). It costs 25 at the
start of the tree and 15 times that at the end, by the whole percent of the leading tree, and
half of it on Online. At 58% that is 114 exactly. CIVVIS multiplied by 0.58, got a hair less
and asked 113. In 16 logged games without RHAI the menu said 114 there on all 130 readings, in
9 games. At every other step it agreed with CIVVIS, but for 10 turns on which a technology came
in after the menu was read. Prices of this kind, and the Great Person points a project pays,
now go by the whole percent (`game_progress_percent`), as districts and Traders did.

**Brazil's Carnival** (`PROJECT_CARNIVAL`, and `PROJECT_WATER_CARNIVAL` in the
Copacabana) was missing. It costs what a district project costs, gives the city an Amenity
while it runs, and pays 5 points, growing like the others, to Engineers, Merchants,
Writers, Artists and Musicians. The host offered it to our Brazil on 2,255 city-turns of
one game. The two rows are one project here, as Bread and Circuses and its Water Park row
are. A city with a Water Park is now sent the `WATER_` name, the only one the host lists
there.

In the engine: `great_person_points_per_turn_slots` (`src/game/great_people.rs`) and
`project_completion_gpp_awards` (`src/game/city.rs`), which the AI's price of a project
reads too.

## Every order on the menu can be carried out (2026-12-26)

`Game::legal_actions` is what a person, the site and every computer player choose from, and
`Game::apply` does what they chose. The rule checker (`src/bin/audit/offers.rs`) now tries the
offers on copies of the board, and compares a loaded save with the game it was saved from.
In 72 whole games of all setups it found these offered and then refused, and none of them since:

- 🟢 A unit for Gold or Faith without the strategic resource in stock. The menu took the
  resource set aside for a paused build of the same unit as payment; it pays for that build alone.
- 🟢 An aircraft or a religious unit where no tile had room for it.
- 🟢 A Coastal Raid on an improvement at sea. A raid plunders the land; a ship pillages Fishing
  Boats by standing on them. A computer raider takes the first raid on its list, so such an offer
  cost it the turn's raid.
- 🟢 A Guru's healing when the only wounded were another empire's, or not religious units.
  Another empire's of the Guru's own religion count since 2026-12-27.
- 🟢 An Inquisition by an Apostle of a faith that is not its owner's.
- 🟢 Friendship, alone or with an alliance, between two who have denounced each other.
- 🟢 Peace, while an Emergency binds a teammate of either side to the war. A peace covers both
  teams, so a peace deal is held to the same rule now; it asked about the two signatories alone.
- 🟢 A deal or a demand that waited for an answer while the board moved on: the Gold was spent,
  the city lost, the promise no longer open. The menu went on offering it. The offer and the
  answer ask `Game::deal_still_stands` now.

The last came from players that choose at random (`src/game/orders_on_offer_tests.rs`), who try
orders no computer player picks. In four games of 150 turns, with some 70 kinds of orders, all
65 refusals were of such deals. In six games after the change nothing was refused.

Each offer now asks the function that the order itself asks. The save check found one more:

- 🟢 An Oppidum that the rising sea took left its strength behind in the city's record.
- 🟢 Two games differed by one unit a round after a reload (seed 75045 at turn 200 and
  75051 at turn 120). A storm rolled for units in arrival order, which a save did not
  keep. Since [#11277](https://civvis.ai/github/pull/11277) units on a tile stand in
  order of their IDs, including after a reload (`src/game/pos_map.rs`). On 2026-12-31
  both seeds reached turn 205 with five save comparisons each and no differences.

The checker rotates the save among players every 40 turns. If that player is out,
another takes the check. Each surviving seat passes at most once on both boards.
The game line reports `saves_checked` so a missed check is visible.

## A full stockpile stays full while its income covers the fuel (2026-12-27)

A visitor wrote that the cap on a strategic resource comes after the turn's fuel (#11321).
The engine cut the income to the cap first and took the fuel from what was left, so 25 Oil at a
cap of 25, with 6 a turn coming in and 3 burnt, was 22 on the next turn. In the live games it
is 25. The logs give the stock, the income, the cap and the units on every turn:

| Turns on which the orders of cap and fuel give different stocks | cap last | cap first |
|---|---|---|
| fuel of the units, 94 games | 2,489 | 87 |
| fuel of the Coal Power Plants as well, 195 games | 3,822 | 15 |

- 🟢 The stock a turn begins with is what was held, plus income, less what the units and the
  Power Plants burn, and then no more than the cap.
- The stock is never above the cap in between. The visitor expected 52 Oil to spend at a cap of
  50; in 28,093 readings of 60 games, at the start of a turn and during it, none is above.
  The library cuts it (`a14530`) as the player's turn is switched off.
- 🟢 Only a major civilization's cities need Power: the count of what a city needs (`329a3c`)
  asks for that first. A city that needs none is powered (`32a2d8`). City-states and Free Cities
  burn no fuel, warm no climate, and their buildings pay in full.

## Whom a disaster kills (2026-12-27)

From the same visitor, and read in the installed library. A row of `RandomEvent_Damages` is rolled
once for a tile and strikes every unit there that it is about.

| Unit | Flood, storm, eruption, reactor | Fire |
|---|---|---|
| Settler, Builder, Trader, religious unit | killed by `UNIT_KILLED_CIVILIAN` (`647f40`) | killed |
| Great General, Great Admiral, Archaeologist, Naturalist, Rock Band: `CanRetreatWhenCaptured` | nothing | nothing |
| support unit | wounded as a soldier is (`6482d4`) | wounded |

- 🟢 The engine killed all who have no Combat Strength: a flood drowned a Battering Ram or a
  Great General whole. A fire killed Great Generals and only wounded religious units.
- 🟢 An Encampment loses garrison and walls as a City Center does. The library asks whether the
  district on the tile has any (`648884`, `648690`), not which one it is.
- 🟢 The damage is the lower bound plus a roll of the difference, so the upper bound itself
  never comes up. Fires had this already.

## A city-state's luxuries count for a Monopoly as they lie (2026-12-27)

In the Monopolies and Corporations mode an empire's copies of a luxury are its own and those
of the city-states it is Suzerain of. The library counts the two differently (`1c5030`):

| whose land | a copy counts when | library |
|---|---|---|
| the empire's | it is seen and worked: a finished district or City Center on it, or an improvement for it that is not pillaged | `306ae0`, `306c70` |
| its city-states' | the city-state or its Suzerain sees it | `307580`, `307e30` |

CIVVIS asked for the improvement in both, so a Suzerain was short of every luxury its
city-states had not worked yet. Every luxury is seen from the first turn, so a city-state's
copies all count now. The same count tells who controls no copy, for the Tourism.

- 🟡 A visitor reported that the Suzerain needs a copy of its own first. The library's count
  asks nothing of the kind. The report screen
  (`GlobalResourcePopup_KublaiKhanVietnam_MODE.lua`) lists a luxury only for a player who has
  one to trade, and that may be what was seen.
- 🟡 The land an Industry and a Corporation ask for is still counted worked, a city-state's
  too (`controlled_resource_count`). The library's check of it has not been read.

## An upgrade goes to the newest unlocked unit (2026-12-31)

An owner asked why old units were still on the map at the end of a game. One cause was a
wrong rule: CIVVIS moved a unit one place up its chain per upgrade, so a Warrior had to
become a Swordsman first, and an empire without Iron kept its Warriors for good. The
game upgrades it once, to the newest unit it may have.

| Rule | In 44 logged games | CIVVIS did |
| --- | --- | --- |
| The upgrade goes to the last of an unbroken run of unlocked units | 2,780 of 2,781 quotes with two or more unlocked | the next one only |
| It stops at the first locked unit, whatever is unlocked past it | 223 of 223 | the same |
| A resource the owner lacks does not turn it to a nearer unit: a Warrior is quoted Musketman, "12 more Niter" | 356 of 356 | the next one only |
| One bill, from the first unit's Production cost to the last one's | 2,799 of 2,806 at the full price or half of it, with a discount card | a bill for each step |
| The last unit's resource alone, and none if the first unit uses the same | 2,806 of 2,806 | each step's |

The commonest jumps were Warrior to Musketman (482 quotes), Warrior to Man-at-Arms (341)
and Galley to Ironclad (261). `Game::unit_upgrade_target` holds the rule. Queues,
production menus and a custom arena's era pool still move one unit at a time
(`Game::next_unit_in_line`).

The live game was not affected: there the AI reads the game's own offer.

**City-states left their soldiers outside.** An upgrade needs friendly land, and a
city-state's guard stood two tiles from its city, often past the border. In sixteen worlds
of the site, sampled every fifth turn, 2,020 of the 4,133 times a city-state's soldier had
an upgrade open it stood away from home with the Gold in hand. It now comes home first
(`BasicAi::peacetime_step`), and a city-state saves no Gold from its upgrades: 735 of 2,449.
What is left is mostly city-states with no Gold at all.

**Some old units are right.** In the same 44 logged games, 16% of the rival soldiers in
sight at turn 150 were Medieval or older and 7% at turn 175; of city-states' 22% and 5%. In
those sixteen worlds it is 10% and 4%, and 27% and 14%. The logged rivals have a high
difficulty's bonuses, so their armies should be the newer ones.
