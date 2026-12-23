## v{V} (2026-12-23) — Favor lost to capitals and to carbon follows the host

A rules correction (`src/game/actions/diplomacy.rs`), measured on 60 logged
games (`docs/FIDELITY.md`, "Favor lost to capitals and to carbon"). Emissions
cost Favor by the turn and not by the lifetime total, and a held capital costs
Favor only if it was a civilization's.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
