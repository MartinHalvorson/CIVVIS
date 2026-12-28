# Shared Premier rules in private RHAI practice

New [Premier rounds](CPL_SERIES.md) pin `pl6-shared-1` on top of the
bonus-free RHAI 5 release. The same gameplay database serves all eight
seats. The intervention adds the CIVVIS controller on four seats. In the
control all eight use RHAI alone. Both games stay private. Nothing here
changes Workshop installs, league standings, or the ordinary RHAI ladder.

## What the control revealed

The reference was the same private Prince opening, mod pack, host, teams,
draft and immediate Gold setting with `--stock`. Compare its resolved
gameplay database with the RHAI control. The normal fair overlay removes
difficulty bonuses but intentionally preserves rules applied to everyone.
The following corrections run later, only in the private Premier room.

| Gameplay value | RHAI 5 fair | Premier control |
| --- | ---: | ---: |
| Minimum war duration parameter | 15 | 10 |
| Strength penalty for insufficient fuel | 15 | 20 |
| City-state military production modifier below ten military units | +350% | +200% |
| City-state wall production modifier | +500% | +200% |
| War weariness decay at peace / on declaration of peace | 220 / 2,200 | 200 / 2,000 |
| Terrain rows restricted to humans | 20 | 0 |
| Extra restrictions on training ordinary units | 7 | 0 |

The correction also restores the reference war penalties, Mayhem values,
diplomatic yields, two war actions and Alpine Training eligibility. It
detaches the rival's additional city-state wall and stockpile rules.
Ordinary units include the Biplane, Supply Convoy, Medic, Observation
Balloon, Drone, Military Engineer and Nuclear Submarine. RHAI-only nuclear
units stay blocked. Hill farms still require Civil Engineering.

## Recheck a release

Save the two private gameplay databases after the clients exit and before
their homes are reused. Keep each sibling configuration database alongside.
Check the same seeds, leaders and opening hashes in the two match archives.
Use the same policies in both games and pass their flags to the comparison.

```sh
python3 tools/civ6_cpl_balance.py --immediate-gold \
  --stock /private/stock/DebugGameplay.sqlite \
  --rhai /private/rhai/DebugGameplay.sqlite
```

The comparison checks both resolved profiles and AI-only starting units,
flags additional attached AI-only effects recognized by the bonus auditor,
and checks a pinned digest of the differences. The paired Tilted Axis probe
agreed on 374 of 442 common tables. It recorded differences in 68, plus 27
RHAI-only tables. The checks include row multiplicity and all values in
the extra tables. Row order does not matter. An edit inside an already
different table also stops the check. Use `differences()` locally to inspect
changes before accepting another reference. Keep the rows and logs private.

For example, the remaining differences include two anti-air units’ AI
weights, victory proximity warnings, diplomatic preferences and AI-only
signals. The three additional spy abilities have their grant conditions
disabled. The victory warning percentages do not set the victory targets.
Check the actual targets separately with the [rules audit](CPL_QUALIFICATION.md).

A new match checks the profile, minimum war duration and fuel penalty at
turn one. After exit it checks the affected gameplay rows and records the
SQL digest. A missing check invalidates the result. Legacy matches retain
their original profile. Keep them separate.

This is a test of specific rule values. AI evaluation, strategy priorities,
diplomatic preferences, extra planner definitions and the choice of legal
moves by each AI can still differ. The comparison cannot establish that
every additional modifier is inert or enforce the league's conduct rules.
