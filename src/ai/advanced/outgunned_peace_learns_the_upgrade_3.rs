//! `outgunned-peace-learns-the-upgrade-3`: version 1's peace arm
//! (`advanced/outgunned_peace_learns_the_upgrade.rs`) also reads a neighbour
//! that leads us by [`OUTGUNNED_TECH_LEAD`] technologies or more, whatever
//! its army's size, on a seat that is not racing for Science.
//!
//! **Why (live Emperor-Deity, 2026-12-11 to 12-13).** Version 1 reads
//! military power, and the host's power counts bodies, not their era. In
//! the Immortal duel `civvis-t12-20261213T000445Z` Georgia fielded 1.07
//! times our power at t133 and 1.93 times at t143. That was under version
//! 1's bar of two, and version 1 named nothing all game. Georgia led us
//! 47 technologies to 37 at t140; we first saw its Line Infantry at t116,
//! its Cuirassiers at t125, its Artillery at t132 and a Tank at t140. Our
//! research walked the air surge's beeline (Flight t131, Radio t137) and
//! Gunpowder came at t138. Georgia declared at t143. Our seven
//! Crossbowmen struck its Tank for 3 damage each and Canberra, undamaged
//! behind full walls that turn, fell at t144 with the game: the Conquest
//! victory takes the original capital. We still held nine other cities.
//!
//! Every war a major opened against us in the period's 61 Emperor,
//! Immortal and Deity games, read on its first turn:
//!
//! | rival's lead | rival's power | wars | a city lost within 30 turns | cities lost |
//! |---|---|---|---|---|
//! | under 5 technologies | under 2x ours | 16 | 3 (19%) | 3 |
//! | under 5 technologies | 2x or more | 5 | 1 | 1 |
//! | 5 technologies or more | under 2x ours | 27 | 15 (56%) | 23 |
//! | 5 technologies or more | 2x or more | 17 | 14 (82%) | 26 |
//!
//! The lead of five technologies loses cities at under twice our power
//! about as often as twice our power does. Version 1 sees only the second
//! row of that pair. Ten of those 27 wars came at under our own power
//! (0.31 to 0.99 times), and 5 of the 10 lost a city.
//!
//! **What the gene does.** The peace arm reads exactly as version 1 does,
//! and also names a met major (not a declared friend), at peace, whose
//! city stands within [`DETERRENCE_NEAR_TILES`] of one of ours and whose
//! public technology count exceeds ours by [`OUTGUNNED_TECH_LEAD`] or more.
//! The count is the host's public one (`GetNumTechsResearched`, the World
//! Rankings figure). The arm opens at the same standard turn as version 1.
//! A seat racing for Science reads no lead: its research is its victory,
//! and version 2's evidence is that a held slot there costs the race. The
//! pick is the one version 1 makes, the standing army's upgrade, and it
//! ends by itself once the army's successors can be trained. A war's
//! upgrade is untouched. Off, nothing changes.

use super::*;

/// The public technology lead, ours subtracted from the neighbour's, that
/// arms the upgrade. The measured split in the table above.
pub(crate) const OUTGUNNED_TECH_LEAD: usize = 5;

impl AdvancedAi {
    /// The host's public technology count for `pid`.
    fn tech_lead_public_techs(g: &Game, pid: usize) -> usize {
        g.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.techs)
            .unwrap_or(g.players[pid].techs.len())
    }
}

#[cfg(test)]
mod tests;
