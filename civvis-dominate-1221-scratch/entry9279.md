## v{V} (2026-12-24) — a city opens its cliffs, a Harbor does not

A rules correction (`src/game/movement.rs`: `unit_can_cross_cliff_between`). Units
cross a cliff where a City Center stands on its land side, and no longer where a
Harbor lies at its foot. The anchor's own units embark, land and sail from Hills
cities by it.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
