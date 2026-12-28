# Turn-one balances in Premier practice

Run the [private opening checks](CPL_QUALIFICATION.md) with the unmodified
`Player_Stats.csv` next to each `opening.json`. The report includes its SHA-256
and the number of compared players. A missing log, a different player order,
a duplicate turn one or a different balance stops the check.

| At the first host sample | Seats | Gold each | Faith each | Land military each | Naval military each |
| --- | ---: | ---: | ---: | ---: | ---: |
| Major | 8 | 5 | 0 | 1 | 0 |
| City-state | 12 | 5 | 0 | 2 | 0 |
| Free Cities | 1 | 0 | 0 | 0 | 0 |

`civvis scrimmage --inspect-starts` reports `opening_balances` before either
team acts. The check uses draft order then ascending host city-state slots,
accounting for gaps in the game's slot IDs. It compares all 20 treasuries,
Faith balances and military counts, and separately checks that the host grants
nothing to Free Cities. The city-state Gold adjustment applies only to Ancient
Online starts in `cpl_practice`.

The host sample precedes settlement. In the simulator, city-states already
have their cities. The counters don't identify each unit or its position,
and this check makes no claim about city yields, movements or later decisions.
