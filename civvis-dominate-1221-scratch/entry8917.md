## v{V} (2026-12-23) — Housing and Amenities follow the host

A rules correction (`data/buildings.json`, `src/game/leader_comforts.rs`,
`src/game/housing.rs`), measured on 56 logged games (`docs/FIDELITY.md`,
"Housing and Amenities of a civilization's own"). A Lighthouse gives a coastal
city 3 Housing in all and not 2, for every seat that builds one, and seven
civilizations have the Housing and Amenities of their own.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
