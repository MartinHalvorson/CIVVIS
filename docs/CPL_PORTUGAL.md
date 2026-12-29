# Portuguese trade in BBG practice

## Capacity

João III starts with one extra route slot in BBG and CPL practice.
He earns another whenever the **world era** advances. Meeting players
has no effect on capacity. At the beginning of the Medieval world era,
an Ancient start therefore has three slots from João, plus the usual
slot from Foreign Trade if researched. A Market or Lighthouse and
other ordinary sources still count separately. A slot alone does not
unlock a Trader.

This follows [BBG 7.5.1's capacity modifiers](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/NFP/new_bbg_nfp_portugal.sql#L9-L23).
They run once per [world era](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/_utils.sql#L100-L112)
and their effect is permanent. The simulator counts the starting era
and subsequent advances. An explicit host capacity takes precedence.

Gathering Storm still applies one slot per major player met. The shipped
`DLC/Portugal/Data/Portugal_Leaders.xml` lines 35 and 49–50 attach
`TRAIT_JOAO_TRADE_ROUTE_ON_MEET`. BBG removes that attachment.

## International yields

| Research completed by Portugal | Additional yield |
| --- | ---: |
| Cartography | 50% Gold |
| Education | 50% Science |
| Medieval Faires | 50% Culture |

[The replacement modifiers](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/NFP/new_bbg_nfp_portugal.sql#L25-L41)
are independent. They leave Food, Production and Faith alone. These
percentages apply to the yields Portugal earns on an international
route, including those credited to a Portuguese destination. They do
not boost a foreign partner's income or a Portuguese domestic route.
Existing host quotes remain authoritative.

The shipped `DLC/GreatWarlords/Data/GreatWarlords_Modifiers.xml`
lines 13–15 and `DLC/Portugal/Data/Portugal_Modifiers.xml` lines 36–38
use the same owner collection and international trade yield effect.
Gathering Storm retains its single 50% modifier for all six yields.
The [practice tests](../src/game/trade_routes/leader_routes/tests/portugal.rs)
cover both profiles, all eight research combinations, destination
income, a ten-seat lobby and a save round trip.
