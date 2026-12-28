# Government Plaza rewards in private practice

The loaded BBG and BBG Expanded gameplay database determines who gets each
reward. Check the resolved rows again on a mod update.

| Completion | Kongo with either leader, BBG or Premier | Maria Theresa, Premier |
| --- | --- | --- |
| Ancestral Hall, Audience Chamber or Warlord’s Throne | One Relic per distinct building | One Great Diplomat for tier 1 |
| Foreign Ministry, Grand Master’s Chapel or Intelligence Agency | One Relic per distinct building | One Great Diplomat for tier 2 |
| National History Museum, Royal Society or War Department | One Relic per distinct building | One Great Diplomat for tier 3 |

Nkisi has nine separate permanent, single-use modifiers. The Austrian
modifiers share one grant across all three alternatives in each tier.
Rebuilding a lost building cannot repeat its grant. The counters survive a
save. A blocked civilian layer delays the diplomat until a friendly tile is
free. No ordinary Great Person points, charges or offers are spent.

The diplomat must reach a city-state under Austrian suzerainty. Activation
rechecks the tile, ownership, movement and suzerainty. One activation brings
that city into the empire and grants the same +10 Loyalty effect as Stamford
Raffles. This peaceful acquisition does not spend the Premier conquest
allowance. A diplomat outside Austrian territory beside a Palace grants
one Diplomatic Favor per turn in total, even with multiple diplomats.
A plot beside an original city-state center is excluded.

The simulator uses the surviving city’s original owner for that exclusion.
The host sets a persistent plot property, so the exclusion after razing an
original city-state can differ. The simulator represents all twelve
individuals with the same unit and action. The host controls its own grant
and placement in live games.

```sh
CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite python3 -m unittest tools.test_civ6_cpl_plaza
python3 tools/harness_share.py --only src/game/great_people/errands/plaza/tests.rs src/ai/commanders/tests.rs
```
