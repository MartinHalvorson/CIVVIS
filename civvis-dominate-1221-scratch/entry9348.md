## v{V} (2026-12-24) — a disaster takes the citizen working the tile

A rules correction (`src/game/disasters.rs`, `src/game/fires.rs`,
`data/disasters.json`). Each struck tile loses the citizen working it at the
odds of the game's `POPULATION_LOSS` row, not a fixed number at a struck City
Center, and floods and eruptions wound a City Center and its walls. The live
counts are in `docs/FIDELITY.md`. The anchor's cities lose citizens on other
turns.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
