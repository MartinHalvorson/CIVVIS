//! `strategic-unit-closes-the-dark-age` (opt-in): a seat one Era Score short
//! of a Normal Age before the era closes trains, or buys, the first unit of a
//! strategic resource it has not used yet: a Historic Moment
//! (`MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC`, 1; 2 first in the world)
//! that pays once per resource.
//!
//! ## What the live games say (Tournament 6/7 and Lv 8 Deity, 2026-11-21/22)
//!
//! Over 51 recorded games the seat entered 128 Dark Ages, 26 of them exactly
//! one point short of the Normal threshold on the era's last turn. The Moment
//! is per resource type: the host's `historic_moments` reads it 4 or 5 times a
//! game (Horses, Iron, Niter, Coal, Oil...), so a seat that holds a resource no
//! unit of its own has used yet has a one-point Moment one unit away.
//! `Expansion1_Moments.xml`: `MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC`
//! EraScore 1, `..._IN_WORLD` 2; the engine books it in
//! `Game::note_unit_created_moments` under `historic_moment:first_unit_using_resource:<resource>`.
//! What a Dark Age costs: `advanced/unique_unit_closes_the_age.rs`.
//!
//! ## What the gene does
//!
//! While the seat is exactly 1 Era Score short of its Normal threshold and the
//! era's end is in sight (`unique_unit_era_end`), the fastest unit it can
//! build that needs a strategic resource no unit of ours has used (the
//! engine's per-resource guard, or a unit of ours on the map that needs it) is
//! started in the city that finishes it in whole turns strictly inside the
//! era; else it is bought with Gold above the upkeep floor. It leaves a city
//! alone whose head is the seat's unique unit or a ship, the other age closers'
//! claims, and does nothing while a first ship is already under way to close
//! the same gap.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
