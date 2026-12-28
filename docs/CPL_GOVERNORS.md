# Amani in private Premier practice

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
