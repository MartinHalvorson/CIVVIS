# Reviewing conduct in a private 4v4 game

The [Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
prohibits scripts in competition. [The private lab](CIV6_LAB.md#private-cpl-practice-against-rhai)
runs an uncast AI experiment outside the league and the ladder. Every
player uses the same restrictions. Only the observer reads these records.

## Read a game

Run the reviewer on the directory containing the game’s `match.json`.

```sh
python3 -m tools.civ6_control.cpl_conduct /path/to/game/civvis
python3 -m tools.civ6_control.cpl_conduct /path/to/game/control
```

A zero exit code means the checks below found no outstanding review or
missing evidence. Older games may lack the new observations. The reviewer
leaves all source files intact. Check `review` for events and `incomplete`
for gaps. The host keeps the raw game result in the individual match file.
It withholds the paired outcomes if either side needs review or the starts
differ. A full run returns a failure status in those cases. A short setup
test may finish before a game has even created its trade or religion logs.

## What the checks cover

| Rule | Prevention or evidence |
|---|---|
| No aid or emergency missions | The private database overlay deactivates the triggers for eight missions and uses the same empty player set as the RHAI handicap check. The host verifies all eight and the seven ordinary World Congress competitions after loading. Any recorded mission start still requires review. |
| A player may keep one captured city-state over the game | Check transfers against the twelve starting city-states. Look for ownership at the next turn or production before a later transfer. A city missing from its former plot counts as gone only if it was there at capture. A later conquest from an opponent is exempt unless it happens on the same turn. Other transfers are reported separately. |
| No city trades or early relic trades | Check enacted deals. A Great Work transfer before turn 20 requires review if its type is unclear. |
| Gold per turn requires solvency | At the start of each turn from turn two, read net income and check live payments involving negative-income seats. Flag income from another player and payments to a teammate. A later correction may be legal. The reviewer cannot determine whether gold from a dead teammate was spent. |
| Religion and pantheon restrictions | Check for another pantheon founded by one player, repeated religion identifiers and duplicate beliefs on one team. Religion icons and the exact timing of a choice still need verification. |

A single event is a reason to review the game. Logs can omit same-turn
corrections, and production alone cannot establish every ownership change.
These checks do not cover unlogged actions, all exploit sequences or human
rulings. Preserve the raw records when investigating a discrepancy.

## Turn saves

The Premier host sets autosaves to every turn and keeps all of them in
the temporary game profile. After the game exits it copies the numbered
autosaves into the arm's private `turns/` folder and writes the turn
numbers, byte counts and SHA-256 digests to `turns/index.json`. A gap from
turn one through the last completed turn withholds the pair. The game may
exit before the current turn produces a save.

Run this check on each local archive to verify the saved bytes and turn
coverage. Keep all saves and logs private.

```sh
python3 -m tools.civ6_control.cpl_records /path/to/game/civvis
python3 -m tools.civ6_control.cpl_records /path/to/game/control
```

## Gold agreements

League rules allow gold per turn under specific income conditions. The
default host keeps those agreements possible and flags questionable
payments. For a separate series, `--immediate-gold` requests only lump
sums for both teams. This is a stricter private practice policy. It
disables the duration option for the gold deal item, verifies the loaded
database and checks actual deals. A recurring gold item under this policy
holds the result for review. Other deal terms keep their usual durations.

## Opening housing

A starting tile with fresh water is the fallback observation. When the
capital is founded on that tile, the observer also checks actual housing
on turn two or three. The private test uses the Gathering Storm standard
of five housing from water plus the Palace. Coastal Australia can pass
without fresh water. Both Mayab leaders ignore water for housing, so the
practice check uses their four starting housing including the Palace and
the BBG capital modifier. These thresholds are the lab’s interpretation
of full housing, subject to a league ruling.
