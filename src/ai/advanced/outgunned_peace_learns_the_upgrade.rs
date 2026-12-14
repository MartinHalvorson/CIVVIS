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
    /// The neighbour at peace fielding the largest multiple of our power,
    /// when that multiple is at least [`OUTGUNNED_UPGRADE_RATIO`]. `None`
    /// with the gene off, before the window and at war with any major.
    pub(super) fn outgunned_peace_rival(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        // `outgunned-peace-learns-the-upgrade-2`: the same arm, yielding to a
        // rival's landed launch on a Science seat. See
        // `advanced/outgunned_peace_learns_the_upgrade_2.rs`.
        // `peace-upgrade-waits-for-writing` opens the same arm. See
        // `advanced/peace_upgrade_waits_for_writing.rs`.
        if !(self.outgunned_peace_learns_the_upgrade
            || self.outgunned_peace_learns_the_upgrade_2
            || self.peace_upgrade_waits_for_writing)
            || self.outgunned_peace_yields_to_the_launch(g, pid)
            || g.turn < g.standard_duration(OUTGUNNED_UPGRADE_FROM)
            || Self::at_war_with_a_major(g, pid)
        {
            return None;
        }
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if ours.is_empty() {
            return None;
        }
        let power = g.military_power(pid).max(1.0);
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && !other.is_free_city
                    && g.has_met(pid, other.id)
                    && !g.are_friends(pid, other.id)
                    && Self::outgunned_city_near(g, &ours, other.id)
            })
            .map(|other| (other.id, g.military_power(other.id) / power))
            .filter(|(_, ratio)| *ratio >= OUTGUNNED_UPGRADE_RATIO)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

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

    /// The standing army's upgrade while [`Self::outgunned_peace_rival`]
    /// reads a neighbour. `None` with the gene off.
    ///
    /// `outgunned-peace-learns-the-upgrade-3` also reads a neighbour's
    /// technology lead. See `advanced/outgunned_peace_learns_the_upgrade_3.rs`.
    /// `peace-upgrade-waits-for-writing` names Writing in the upgrade's
    /// place until it is known. See
    /// `advanced/peace_upgrade_waits_for_writing.rs`.
    pub(super) fn outgunned_peace_upgrade_tech(&self, g: &Game, pid: usize) -> Option<Name> {
        if self.outgunned_peace_rival(g, pid).is_none()
            && self.tech_lead_peace_rival(g, pid).is_none()
        {
            return None;
        }
        let upgrade = self.standing_army_upgrade_tech(g, pid)?;
        Some(self.outgunned_peace_writes_first(g, pid).unwrap_or(upgrade))
    }

    /// The journal's reason when this gene, not a war, named the upgrade.
    pub(super) fn outgunned_peace_upgrade_reason(
        &self,
        g: &Game,
        pid: usize,
        step: &str,
        goal: &str,
    ) -> Option<String> {
        if let Some(reason) = self.outgunned_peace_writes_first_reason(g, pid, step) {
            return Some(reason);
        }
        let Some((rival, ratio)) = self.outgunned_peace_rival(g, pid) else {
            return self.tech_lead_peace_upgrade_reason(g, pid, step, goal);
        };
        Some(format!(
            "outgunned-peace-learns-the-upgrade: the {step} step toward {goal}, the standing army's upgrade; {} fields {ratio:.1}x our power within {DETERRENCE_NEAR_TILES} tiles at peace",
            g.players[rival].civ
        ))
    }
}

#[cfg(test)]
mod tests;
