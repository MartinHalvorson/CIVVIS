### When the rules reach a real decision

Run the seven Science histories through `c823e493a1` and remove each rule separately from the tested Science list. Check the full set of active rules before and after each removal. Count a production or purchase request once per city and turn, a Builder or Trader order once per unit and turn. Exclude later positions in the build queue. A new proposal on a later turn can still be for the same job.

| Rule removed | Changed frames of 2,459 | Games touched of 7 | Selected request | With → without |
|---|---:|---:|---|---:|
| Buy a Trader for an idle slot | 37 | 7 | Buy Trader | 36 → 14 |
| Give the Trader a queue | 82 | 5 | Train Trader | 51 → 28 |
| Follow Settlers with Magnus | 1 | 1 | Post Magnus | 7 → 6 |
| Clear a feature for a long build | 18 | 3 | Remove feature | 1 → 0 |
| Prepare Archers when outgunned | 365 | 7 | Train Archer | 87 → 27 |

Removing the purchase rule raised proposals to train a Trader from 51 to 60. The first direct Trader purchase came later or disappeared in all seven histories. Removing the queue rule brought purchase proposals from 36 to 37. Both comparisons still showed 145 proposed route starts per arm. With later observations fixed, a missed purchase in the replay cannot change which Traders the host reports next turn.

Adding `builder-charge-window` changed ten decisions. There were only two first frames that changed the presence of Serfdom. At Handan on turn 122 of `civvis-t11-20261229T042750Z`, it would have replaced Serfdom with Raj. The recorded seat kept Serfdom. A six-charge Builder appeared in Handan on turn 123. At Shuruppak on turn 98 of `civvis-t12-20261224T202542Z`, the change would have replaced Urban Planning with Serfdom. The seat kept Urban Planning. Its Builder, quoted at one turn, was still being trained on turn 99. It appeared with three charges on turn 100. Queue timing and final deck selection both matter.
