# Rules-data fidelity audit

Reference: `/Users/civvis/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets` (Gathering Storm load order, checked against 5 expansion sentinels).

Difficulty projection: the unchanged combat scaling row uses the native readbacks of +0 to +4 from Prince to Deity in `docs/fidelity/native-difficulty-combat-2026-12-23.json` and `docs/fidelity/native-deity-combat-2026-11-05.json`; its raw XML projection is one lower at each. The unchanged yield rows use the step more a computer player's recorded yields show (`docs/fidelity/native-difficulty-yields-2026-12-24.json`).

| Table | Compared | Divergent | Waived | Only in CIVVIS | Only in Civ VI |
|---|---:|---:|---:|---:|---:|
| Units | 132 | 0 | 3 | 2 | 12 |
| Technologies | 77 | 0 | 0 | 0 | 0 |
| Civics | 61 | 0 | 0 | 0 | 0 |
| Buildings | 82 | 0 | 0 | 3 | 3 |
| Districts | 35 | 1 | 1 | 0 | 1 |
| Adjacency | 35 | 0 | 0 | 0 | 1 |
| Boosts | 115 | 0 | 0 | 0 | 0 |
| GoodyHuts | 23 | 0 | 0 | 0 | 0 |
| Eras | 8 | 0 | 0 | 0 | 1 |
| GreatPeople | 202 | 0 | 0 | 0 | 10 |
| GlobalParameters | 119 | 0 | 0 | 0 | 0 |
| EngineConstants | 5 | 0 | 0 | 0 | 0 |
| Difficulties | 8 | 0 | 2 | 0 | 0 |
| Maps | 6 | 0 | 0 | 0 | 0 |
| GreatWorkValues | 8 | 0 | 0 | 0 | 0 |
| Happinesses | 7 | 0 | 0 | 0 | 0 |
| Routes | 5 | 0 | 0 | 0 | 0 |
| WMDs | 2 | 0 | 0 | 0 | 0 |
| RandomEvents | 16 | 0 | 0 | 0 | 0 |
| Terrains | 10 | 0 | 0 | 0 | 0 |
| Features | 50 | 0 | 1 | 1 | 0 |
| Resources | 52 | 0 | 0 | 0 | 2 |
| Improvements | 59 | 0 | 0 | 17 | 0 |
| ImprovementUpgrades | 20 | 0 | 0 | 0 | 5 |
| Wonders | 53 | 0 | 0 | 0 | 0 |
| Policies | 138 | 0 | 0 | 0 | 0 |
| Governments | 13 | 0 | 0 | 0 | 0 |
| Beliefs | 59 | 0 | 0 | 0 | 0 |
| Promotions | 136 | 0 | 0 | 7 | 9 |
| Projects | 30 | 0 | 1 | 1 | 8 |

## Districts

| Entry | Field | CIVVIS | Civ VI |
|---|---|---|---|
| oppidum | plunder | ['none', 0] | [] |

