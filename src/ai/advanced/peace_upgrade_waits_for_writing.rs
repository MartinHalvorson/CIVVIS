//! `peace-upgrade-waits-for-writing`: the peace arm of
//! `outgunned-peace-learns-the-upgrade` (version 1,
//! `advanced/outgunned_peace_learns_the_upgrade.rs`) names Writing before
//! the standing army's upgrade while the seat does not know it. It is its
//! own gene because that family already holds three versions.
//!
//! **Why (live Emperor to Deity, 2026-12-12 21Z to 12-13 22Z).** Version 1
//! was armed at 12-12 20:17Z. It reads a neighbour at peace that fields
//! twice our power, and on an Immortal or Deity map one does from the
//! opening on. The arm then holds the research slot until the army's
//! successors can be trained, and the upgrade's path through the Ancient
//! and Classical eras (Bronze Working, Iron Working, the Wheel, Engineering,
//! Machinery, then Currency, Apprenticeship and Stirrups) does not pass
//! through Writing until Stirrups. Writing is one Ancient technology past
//! Pottery, and the Campus and the Library wait on it.
//!
//! - Writing came after turn 40 in 9 of the period's 55 Emperor, Immortal
//!   and Deity games (median turn 30 over all 55). Version 1 named a step
//!   before Writing in 7 of those 9.
//! - `civvis-t12-20261213T084615Z` (Deity, Science): Pottery at t10 "toward
//!   writing" (`science-seat-writes-first`), then Archery, Masonry and the
//!   Wheel. From t32 version 1 named Bronze Working, Iron Working and
//!   Engineering toward Machinery against Scythia at 3.1x to 4.5x our power.
//!   Scythia declared at t55 all the same, the wartime modernization took
//!   the slot, and Writing came at t60 on the way to Stirrups. The first
//!   Campus came at t98, and Zulu won the space race at t173.
//! - `civvis-t12-20261213T162503Z` (Deity, Science): version 1 named Bronze
//!   Working, the Wheel, Iron Working and Machinery from t33 against
//!   Portugal at 2.1x to 3.2x, and Writing at t71. The first Campus came at
//!   t76, and we held 3 cities and 3 Campuses at t150.
//! - The Deity and Immortal Science seats that won held 4.2 Campuses at t75
//!   and 7.5 at t100; those that lost held 2.4 and 4.1.
//!
//! **What the gene does.** While the peace arm reads a neighbour (version
//! 1's power, or version 3's technology lead) and names an upgrade, the
//! goal is Writing instead, until the seat knows it. The research picker
//! takes Pottery first when Pottery is missing. A war's upgrade is
//! untouched, and so is every goal ranked above the arm: walls, the
//! barbarian defender, launches and production. The gene also opens the
//! arm itself, as version 2 does, so it screens alone. Off, nothing changes.

use super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::*;

impl AdvancedAi {
    /// Writing, while the gene is on and the seat does not know it. The
    /// caller asks only once the peace arm has named an upgrade. `None` with
    /// the gene off or Writing known.
    pub(super) fn outgunned_peace_writes_first(&self, g: &Game, pid: usize) -> Option<Name> {
        let writing = crate::name!("writing");
        (self.peace_upgrade_waits_for_writing
            && g.rules.techs.contains_key(&writing)
            && !g.players[pid].techs.contains(&writing))
        .then_some(writing)
    }

    /// The journal's reason when this gene put Writing in the arm's slot.
    /// `None` when the gene is off, Writing is known or the arm reads no
    /// neighbour.
    pub(super) fn outgunned_peace_writes_first_reason(
        &self,
        g: &Game,
        pid: usize,
        step: &str,
    ) -> Option<String> {
        self.outgunned_peace_writes_first(g, pid)?;
        let read = match self.outgunned_peace_rival(g, pid) {
            Some((rival, ratio)) => {
                format!("{} fields {ratio:.1}x our power", g.players[rival].civ)
            }
            None => {
                let (rival, lead) = self.tech_lead_peace_rival(g, pid)?;
                format!("{} leads us by {lead} technologies", g.players[rival].civ)
            }
        };
        Some(format!(
            "peace-upgrade-waits-for-writing: the {step} step toward writing, before the standing army's upgrade: the Campus and the Library wait on it; {read} within {DETERRENCE_NEAR_TILES} tiles at peace"
        ))
    }
}

#[cfg(test)]
mod tests;
