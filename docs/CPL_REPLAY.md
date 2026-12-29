# Replay a private Premier opening

For independent seats, use [the FFA opening review](CPL_FFA_OPENINGS.md).
It compares paired traces after play. The board importer below requires
the eight-seat Premier layout.

A [private 4v4 game](CPL_MATCHES.md) can supply its draft, the actual Better
Balanced Maps grid, eight leaders and twelve city-states to a paired
[simulator scrimmage](CPL_SCRIMMAGE.md). This lets two groups of CIVVIS
agents play both ways on a map they encountered in Firaxis. It cannot run
RHAI itself, reproduce later host turns or certify a competitive result.
Keep the full-map files private. The agents receive their own observations.

## Use a draft on generated maps

Build the CLI as in [paired practice](CPL_SCRIMMAGE.md). An example first
round uses the same [draft rules](CPL_DRAFT.md) as the host.

```sh
python3 -m tools.civ6_control.cpl_draft --seed PremierStandard01 > draft.json
target/release/civvis scrimmage \
  --side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward \
  --draft draft.json --seed 64302 --inspect-starts
```

The draft selects the map and every leader. All 89 identities are available,
including the [12 Expanded leaders](CPL_EXPANDED.md). Identity checks do
not verify ability effects. The simulator generates the terrain. Use `--pairs N` for consecutive map seeds. Supply the JSON list of
completed rounds with `--history rounds.json` to check automatic bans.
Without a history, the command checks the announced bans and records
`checked_rounds` as null. A leader the simulator cannot resolve stops
the run before either game.

## Replay the recorded board

Set `arm` to one private game directory containing `match.json`,
`Automation.log` and `opening.json`. A technical hold or a failed setup
must be resolved before replay. A setup probe without a draft is insufficient.

```sh
python3 -m tools.civ6_control.cpl_board "$arm" &&
target/release/civvis scrimmage \
  --side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward \
  --opening "$arm" --require-clear-start --inspect-starts
```

The first command reconstructs the grid from the original log and compares
every byte with the archive. The simulator checks the recorded SHA-256,
the draft and the opening settings in the two JSON files. It does not
need the installed game or private logs. Compare `opening.sha256` across
runs. Omit `--inspect-starts` to play a single pair. A failed start review
keeps the record and omits both games. A different seed, conflicting map,
second draft or multiple pairs are rejected.

Coordinates in the archive use Firaxis columns and rows. The simulator
reports axial coordinates. Subtract half the row rounded down from the
column to compare them. Terrain, hills, lakes, features, resources,
villages, lowlands, continents, cliff edges and land river crossings are
installed before initial sight. The loader checks water, passability and
fresh water for settleable land. It rejects unknown content and resource
quantities it cannot preserve.

Check the [archive format](CPL_BOARDS.md) before comparing units.
Legacy grids omit deployment and the simulator supplies the armies.
City-state slots keep their relative host order. CIVVIS uses its own
random stream, combat, AI and turn resolution. This comparison covers the opening. Keep the host's separate
[conduct review](CPL_CONDUCT.md) and [turn save verification](CPL_CONDUCT.md#turn-saves)
with its own result, including when the simulator accepts a board.

## Check another local build

Use [local qualification](CPL_QUALIFICATION.md) for the full comparison with
the private databases and installed releases. To test just the importer,
supply a local simulator and an accepted arm as shown below.

```sh
CIVVIS_CPL_CLI=target/release/civvis CIVVIS_CPL_OPENING="$arm/opening.json" \
  python3 -m unittest tools/test_cpl_replay.py
```
