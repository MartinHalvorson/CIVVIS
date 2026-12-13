//! `outgunned-peace-learns-the-upgrade-2`: version 1's peace arm
//! (`advanced/outgunned_peace_learns_the_upgrade.rs`), which yields on a
//! Science seat once a rival major has landed a space project.
//!
//! **Why (live Immortal Science seat, 6 majors,
//! `civvis-t12-20261213T004108Z`).** Nubia landed its first space project by
//! t141. `rival-launch-outranks-the-army-upgrade` then put Rocketry first
//! (Steam Power, Flight, Radio, Rocketry, t141-t152), but that arm ends with
//! Rocketry known. From t155 version 1 held the slot again, Gaul and Indonesia
//! fielding over twice our power within ten tiles at peace:
//! - Siege Tactics, Printing, Military Science, Rifling, Steel and Advanced
//!   Ballistics (t155-t165);
//! - Refining, Combustion, Plastics, Synthetic Materials and Composites
//!   (t169-t180).
//!
//! Nubia launched its Exoplanet expedition meanwhile (28 points at t187), and
//! our Advanced Flight came at t185, 33 turns after Rocketry. Version 1 named
//! 20 technologies in that game; in the other live games after it was armed
//! (12-12 20:17Z onward) it named 0-6, all cheap early upgrades. The wartime
//! modernization arm it sits beside was already reined in for this case before
//! Rocketry; between Rocketry and our own launch chain nothing ranks the race
//! above it.
//!
//! **What the gene does.** The peace arm reads exactly as version 1 does,
//! except that it reads nothing while the seat races for Science (the space
//! race open, the raced target Science) and a rival major has landed a space
//! project ([`AdvancedAi::rival_launch_leader`]). The research slot then falls
//! to the lane's own goals. A war's upgrade is untouched. Off, nothing
//! changes, and with version 1 alone version 1 is unchanged.

use super::*;

impl AdvancedAi {
    /// Whether version 2 stands the peace arm down: the seat races for
    /// Science and a rival has landed a space project. Always false with
    /// version 2 off.
    pub(super) fn outgunned_peace_yields_to_the_launch(&self, g: &Game, pid: usize) -> bool {
        self.outgunned_peace_learns_the_upgrade_2
            && !self.space_race_excluded()
            && g.victory_conditions.science
            && self.raced_target() == Some(VictoryTarget::Science)
            && Self::rival_launch_leader(g, pid).is_some()
    }
}

#[cfg(test)]
mod tests;
