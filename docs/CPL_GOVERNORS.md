# Governors in private Premier practice

## BBG promotions

In both BBG and CPL practice, Magnus and Pingala establish in four turns
on Online speed. Gathering Storm keeps its five turns. A title can retain
its original game identifier after the effects have moved.

| Governor | First promotions | Second promotions | Final promotion |
|---|---|---|---|
| Magnus | Provision gives 20% growth and one Food and Production to domestic routes ending here. Industrialist lets a city train Settlers without losing population and gives 25% Production toward Industrial Zone buildings. | Surplus Logistics gives 20% Production toward units, districts and ordinary buildings. Black Marketeer gives two Production from Workshops, four from Factories, seven from power plants and four extra Power per fuel. | Vertical Integration stacks regional Production. |
| Pingala | Grants doubles Great Person points. Researcher adds one Science per citizen. His base appointment gives 15% Science. | Grants leads to three, five and seven Science from Libraries, Universities and Research Labs respectively. Researcher leads to one Food and three Science for the origin of domestic routes ending here. | Either branch unlocks 30% Production toward space projects. |

[BBG generation](../tools/civ6_bbg_governors.py) reads the attached
modifiers, transition strengths, prerequisites and base promotions in
the compiled database. It checks both branches against the [private host
database](../tools/test_civ6_cpl_governors.py) during [qualification](CPL_QUALIFICATION.md).
These checks cover effects and prerequisites. They cannot establish the
order in which Firaxis rounds or stacks multiple simultaneous bonuses.

## Amani and suzerainty

BBG Amani takes five turns to establish on Online speed. In an independent
city-state she counts as two Envoys. Each of your cities trading with that
city-state gets two Food and two Production once, even with several routes.

| Title | Effect |
|---|---|
| Negotiator | Adds five city defense strength and prevents siege. |
| Local Informants | Enemy spies lose three levels here. Your cities within nine tiles gain four Loyalty per turn, including cities also in range of Victor. |
| Affluence | Adds two of each revealed strategic resource per turn, even without a deposit. |
| Foreign Investor | Each represented Government Plaza building tier adds one Diplomatic Favor and one Influence per turn. The Queen's Bibliotheque counts toward tier two. |
| Puppeteer | Doubles your Envoys at her city-state. Either second promotion unlocks it. |

The [database checks](../tools/civ6_bbg_amani.py) verify all seven strategic
resource conditions, the three groups of Plaza buildings and both route
properties. The [simulator](../src/game/league_amani.rs) uses active routes.
A Firaxis event delay on the turn a route ends can change when the bonus
disappears.

The [Premier League rule on Amani](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
requires both a voluntary withdrawal and a resulting loss of suzerainty.
In the simulator, a player who loses suzerainty by moving Amani out on
turn 40 may post her there again on turn 46. The move itself and the next
five turns are covered. Amani may serve in other cities during that time.

The simulator [compares the suzerain](../src/game/governor_posts/league.rs)
immediately before and after the governor leaves. Replacing her with another
governor counts as a voluntary move. A spy ejecting her, a rival placing an
Envoy later or the loss of a city she did not govern cannot start the clock.
The affected player's counters keep the departure by city-state across saves.
Both the order menu and order execution check it in `cpl_practice`. Earlier
saves without that counter cannot reconstruct departures before the upgrade.

Private Firaxis games use the [governor observer](CPL_CONDUCT.md). Those
records can identify a short return, a change of suzerain and an ejection.
A flag calls for review of the order of events. The observer cannot veto a
governor assignment by the game or decide the cause of every change.
