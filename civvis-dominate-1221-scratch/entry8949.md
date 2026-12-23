## v{V} (2026-12-23) — A city repairs its own center

A rules correction in the shared production code
(`src/game/city/production.rs`): the City Center buildings a conquest breaks can
be repaired, as the host offers (`docs/FIDELITY.md`, "A ruined City Center").
Until now a conquered Monument, Granary or Water Mill stayed broken for the rest
of the game.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
