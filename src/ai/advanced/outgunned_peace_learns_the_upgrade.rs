//! `outgunned-peace-learns-the-upgrade`: at peace, while a met major whose
//! nearest city stands within [`DETERRENCE_NEAR_TILES`] of ours fields at
//! least [`OUTGUNNED_UPGRADE_RATIO`] times our military power, research
//! takes the standing army's upgrade, the same technology the wartime
//! modernization picks once a war is declared. A declared friend does not
//! count, and the arm opens at standard turn [`OUTGUNNED_UPGRADE_FROM`].
//!
//! **Why.** The wartime modernization waits for the declaration, and the
//! declaration comes from a neighbour whose army and technology have
//! already outgrown ours. Live Emperor duel `civvis-t12-20261212T135429Z`:
//! Rome fielded 2.7 times our power from turn 30 and 3.6 to 4.2 times from
//! turn 90. Research went from Military Engineering to Education, Buttress,
//! Cartography, Banking, Square Rigging, Mass Production and
//! Industrialization, "toward advanced flight, which conquest needs". Rome
//! declared at turn 97 and brought Line Infantry, Cuirassiers and Bombards
//! to Qaraqorum; we held it with Archers, Knights and Men-at-Arms. Iron
//! Working came at turn 105, Machinery at 106 and Gunpowder at 110, all
//! after the declaration, and Rome took the capital (and the game) at 117.
//!
//! Across 97 live runs of 2026-12-01 to 2026-12-12, a major at peace first
//! fielded twice our power after turn 30 in 143 rival-runs; 43 of them were
//! at war with us later, a median 58 turns after that first reading, and at
//! the war's first turn they led us by a median 4 technologies.
//!
//! The arm sits where the wartime modernization does, below every launch,
//! wall, barbarian and production goal and above the victory lane's
//! beeline, and only when no war already names the upgrade. Off, nothing
//! changes.

use super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::*;

/// The neighbour's power, as a multiple of ours, that arms the upgrade.
pub(crate) const OUTGUNNED_UPGRADE_RATIO: f64 = 2.0;

/// The standard turn from which the arm reads; the opening's power ratios
/// swing on a single Warrior.
pub(crate) const OUTGUNNED_UPGRADE_FROM: u32 = 45;

impl AdvancedAi {
    /// Whether one of `rival`'s cities stands within
    /// [`DETERRENCE_NEAR_TILES`] of one of `ours`.
    fn outgunned_city_near(g: &Game, ours: &[Pos], rival: usize) -> bool {
        g.cities.values().any(|city| {
            city.owner == rival
                && ours
                    .iter()
                    .any(|home| g.wdist(*home, city.pos) <= DETERRENCE_NEAR_TILES)
        })
    }
}

#[cfg(test)]
mod tests;
