# Purchase and Trader timing in private CPL FFA

Selecting `DuelTrades::CplFfa` in the private simulator applies the
same movement rules to every seat. A unit bought with gold or faith
appears on its normal tile with zero movement. A garrison contributes
to city defense immediately. Moving, striking and fortifying must wait
for movement. A Trader that changes its home city spends its movement
and cannot leave on a trade route until it has movement again.

A normal turn restores movement. For example, buy a Trader on turn 40,
transfer it on turn 41 and start the route on turn 42. Keeping its first
home lets it start the route on turn 41. The game still checks capacity,
origin, range and destination, and whether a zone of control stopped it.

## Evidence

The shipped `Base/Assets/UI/Panels/UnitPanel.lua:544–548` checks
`pUnit:GetMovesRemaining() > 0` before displaying unit operations.
The gameplay database puts `UNITOPERATION_TELEPORT_TO_CITY`,
`UNITOPERATION_MAKE_TRADE_ROUTE` and `UNITOPERATION_FORTIFY` in
`UnitOperations`. Changing home and starting a route each call the
host's own eligibility check in `Base/Assets/UI/Choosers/TradeOriginChooser.lua:87–88`
and `Base/Assets/UI/Choosers/TradeRouteChooser.lua:834–835`.

In 16 archived Firaxis logs, these were the same-turn movement readings
that could be matched to verified orders and CIVVIS's own observed units.

| Order | Matched | Zero movement | Positive movement at next turn's first observation |
| --- | ---: | ---: | ---: |
| Gold purchase | 151 | 151 | 150 of 150 observed |
| Faith purchase | 159 | 159 | 159 of 159 |
| Trader changes home | 5 | 5 | 5 of 5 |

Each match compares a seat's first observation to a later one in the
same turn. Purchases require a unique new unit of the ordered type.
Gold purchases also require the buying city's tile. Faith purchases
can appear on a Holy Site. A transfer requires the same Trader ID on
two different owned city centers. Ambiguous duplicate matches were
excluded. The first two rows come from 196 and 229 verified unit
purchase receipts, respectively. Only two logs yielded transfer matches.

For example, in `civvis-t11-20261229T051458Z`, turn 42, a new Trader
and Missionary had zero movement. On turn 43 they had two and four
points respectively. In `civvis-t12-20261229T023411Z-cont1`, Trader
4128774 changed cities on turn 200, had zero movement after the move
and had two points on turn 201.

## Scope

These are host observations in ordinary games. They cannot establish
the behavior of every competitive mod combination or every unit type.
The private profile applies this timing to normal unit purchases,
including formations. The simulator represents Spies separately.
Production completions, gifts and Great People keep their existing
rules. The game still handles commands such as disbanding and joining
formations separately. It preserves charges, attacks and the effects
of any later legal grants of movement. Live forecasts and the other
simulator profiles stay unchanged.

Run `python3 tools/harness_share.py --only src/game/actions/ffa_movement_tests.rs`
to check the legal menus, direct orders and turn transitions.
