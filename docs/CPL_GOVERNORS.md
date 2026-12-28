# Governors in private Premier practice

## BBG promotions

In both BBG and CPL practice, Magnus and Pingala establish in four turns
on Online speed. Gathering Storm keeps its five turns. A title can retain
its original game identifier after the effects have moved.

| Governor | First promotions | Second promotions | Final promotion |
|---|---|---|---|
| Victor | Redoubt gives +5 defense once established. Garrison Commander gives local units +3 defense and nearby friendly cities +4 Loyalty. Defense Logistics gives 25% Production toward units. | Embrasure gives an extra city strike and prevents siege. Arms Race Proponent removes strategic resource costs for training, gives a free promotion and adds 30% Production toward the four nuclear projects. | Either branch unlocks +25 air defense. |
| Magnus | Provision gives 20% growth and one Food and Production to domestic routes ending here. Industrialist lets a city train Settlers without losing population and gives 25% Production toward Industrial Zone buildings. | Surplus Logistics gives 20% Production toward units, districts and ordinary buildings. Black Marketeer gives two Production from Workshops, four from Factories, seven from power plants and four extra Power per fuel. | Vertical Integration stacks regional Production. |
| Pingala | Grants doubles Great Person points. Researcher adds one Science per citizen. His base appointment gives 15% Science. | Grants leads to three, five and seven Science from Libraries, Universities and Research Labs respectively. Researcher leads to one Food and three Science for the origin of domestic routes ending here. | Either branch unlocks 30% Production toward space projects. |

Victor contributes 14 Loyalty from assignment and establishes in three
turns on Online speed. Conquest strategies prioritize Defense Logistics
and Arms Race Proponent. Other strategies prioritize Garrison Commander
and Embrasure.

[BBG generation](../tools/civ6_bbg_governors.py) reads the attached
modifiers, transition strengths, prerequisites and base promotions in
the compiled database. It checks both branches against the [private host
database](../tools/test_civ6_cpl_governor_trees.py) during [qualification](CPL_QUALIFICATION.md).
These checks cover effects and prerequisites. They cannot establish the
order in which Firaxis rounds or stacks multiple simultaneous bonuses.

## Amani and suzerainty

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
