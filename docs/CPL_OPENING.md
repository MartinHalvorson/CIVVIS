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

## City-state timing

In 28 private games, all 336 city-state slots had zero cities and zero
population at the first sample. Every one had one city and one resident
at the second. Keep both turns in the host log. Qualification checks the
two observations, including the last minor’s slot. The opening report
also checks the simulator for a single Settler and no cities in each
of the 20 seats.

The simulator now gives the city-state its city when that seat first
acts. Earlier players see a Settler if they have sight of the tile.
They do not see a city or borders there. The first-turn check preserves
the founding unit’s identity through a save and load and does not replace
a missing Settler. It leaves ordinary BBG and other starting eras alone.
The two host samples bracket the settlement. They do not identify the
precise instant of founding or verify the yields earned afterward.
