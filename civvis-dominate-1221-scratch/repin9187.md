## v{V} (2026-12-24) — a Wonder teaches China something of its own era

A rules correction (`src/game/leader_grants.rs`: `wonder_teaches_china`). A
Wonder China finishes brings a random Eureka and a random Inspiration of that
Wonder's era (`TRAIT_CIVIC_BOOST_WONDER_ERA`,
`TRAIT_TECHNOLOGY_BOOST_WONDER_ERA`). One of the anchor's seats plays China.

The same change (#9187) gives Phoenicia, Sweden, Lincoln and Byzantium rows they
lacked and corrects the Statue of Liberty, Stonehenge, the Chancery and units on
a Fort. None of those moved the anchor when it was taken apart on v81's engine:
with China's rule alone switched off it measured v81's pair.

The engine before this change measures **{OLD_DEC} decisions /
`{OLD_FP}`**. The corrected engine measures **{NEW_DEC} decisions /
`{NEW_FP}`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.
