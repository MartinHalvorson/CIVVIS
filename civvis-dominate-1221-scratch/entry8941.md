## v{V} (2026-12-23) — A city fights with its ground, its wounds and the difficulty bonus

A rules correction in the shared combat code (`src/game/city.rs`,
`src/game/city/districts.rs`), measured on 60 logged games
(`docs/FIDELITY.md`, "The strength a city fights with"). A garrison holds a
city at its wounded strength, a unit in an Encampment holds the Encampment, and
a rival's city takes the difficulty bonus its units have.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
