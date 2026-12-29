# Capital yields for private FFA practice

Multiplayer Helper's [BBG overrides for independent seats](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config_BBG.xml#L8-L11)
select capital-only balancing at Maximum. BBG 7.5.1 [registers the legacy
city handler for this setting](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/scripts/bbg_script.lua#L4365-L4378).
Its [founding calculation](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/scripts/bbg_script.lua#L755-L854)
checks Food and Production independently against [these cutoffs](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/bbcc/bbcc_configvalues.sql#L1-L24).

| Original capital | Minimum Food | Minimum Production |
| --- | ---: | ---: |
| Flat land | 3 | 1 |
| Hills | 2 | 2 |

The base game already supplies at least 2 Food and 1 Production. The city
therefore receives at most one extra Food on flat land or one extra
Production on hills. A Plains hill already pays enough. Gold from a
luxury leaves the floor intact. A deposit giving additional Production
replaces a temporary supplement when revealed. Leader abilities and
adjacent wonder effects stack on top. The tile itself stays unchanged.

The simulator applies this calculation to original capitals and original
city-state Palaces in simultaneous CPL practice with FFA trade rules.
The rule treats each seat equally. Team games retain their Standard
calculation. The FFA setting does not import a Better Balanced Maps grid
or reproduce its resource placement. Record the exact build and rerun
both arms when comparing opening economies across a rules update.
