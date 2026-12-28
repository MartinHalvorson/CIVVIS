# A private Better Balanced Maps opening

A [private Firaxis game](CIV6_LAB.md#private-cpl-practice-against-rhai)
records the map on turn one before autoplay moves the starting Settlers.
The observer runs in the private host. It sends the data only to
`Automation.log`. The collector writes `opening.json` with owner-only
permissions and adds a SHA-256 digest to `match.json`. It keeps the
original logs and [turn saves](CPL_CONDUCT.md).

The opening exposes the entire world, including unseen resources and
other players' starting locations. Keep all of these files private.
Never feed the opening to a live player or an order routine. League play
prohibits scripts. This is a local experiment outside competition.

## Check the file

Pass the directory containing the game’s `match.json` to the checker.

```sh
python3 -m tools.civ6_control.cpl_board /path/to/game/civvis
python3 -m tools.civ6_control.cpl_board /path/to/game/control
```

The checker reconstructs the grid from the original observations, checks
the settings and the independent terrain fingerprint, and compares
the exact bytes and digest. It rejects missing, duplicate and reordered
plot batches, unresolved type IDs, overlapping starts and changed
archives. The same map seed can give different boards on different
builds. A private pair requires matching archives before either outcome
can count. Legacy games lack this evidence.

## What the archive preserves

The `cpl-bbm-board-1` format uses Firaxis offset coordinates. The origin
is at the southwest corner. Plot `y * width + x` contains ten entries
in the order specified by `fields`. The map includes its dimensions,
east-west wrapping, both seeds and the selected script. The eight
leaders, teams and major starts use seat order. The twelve city-states
have both coordinates and a list in order of host player ID.

| Field | Meaning |
|---|---|
| terrain, feature, resource, improvement | The resolved gameplay type strings. Missing optional values are null. |
| quantity | Native resource amount. |
| continent | Native continent ID, or minus one when absent. |
| rivers, cliffs | Each is a bit mask. Values 1, 2 and 4 describe the east, southeast and southwest edges. The neighbor holds the opposite side. |
| flags | Values 1, 2, 4, 8 and 16 mean riverside, lake, fresh water, water and impassable respectively. |
| lowland | Native band from zero through two, or minus one outside a lowland. |

The grid records the opening geography. It does not include the host's
random number stream, unit IDs, AI state, animations, turn timing or
subsequent actions. Verify the draft, effective rules and conduct
independently before interpreting results.

## Starting armies

A `cpl-bbm-board-2` file also records who starts on each plot. The first
eight lists in `armies` follow the lobby, then twelve follow ascending native
city-state slot IDs. Each entry gives the host unit type and its offset x
and y. `CITY` means a city-state had already settled when the observer ran.
Private logs carry the corresponding `CIVVISCPL army.<slot>` readbacks.

The simulator places the soldiers directly on the recorded plots before
their first sight or discovery. Each major has one Settler and its Warrior
or unique replacement. Each city-state has two Warriors. A recorded Settler
stays on the board until the [city-state's first turn](CPL_OPENING.md).
An observed `CITY` starts settled and receives no extra founding unit.
Older `cpl-bbm-board-1` files use a Settler at each recorded site and
estimated escort positions.
Never infer an observed starting position for a soldier from a version 1 board.
