## v{V} (2026-12-23) — emissions follow the host

A rules correction in what burning fuel emits and how a city's Power is shared
(`src/game/power.rs`: `process_power`, `emissions_factor`;
`src/game/strategic_resources.rs`), measured on 60 logged games
(`docs/FIDELITY.md`, "What burning fuel emits"). A unit of fuel emits by the
game speed, and a plant's leftover Power reaches only the cities near it. Every
seat that burns fuel meets it, the anchor's included.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
