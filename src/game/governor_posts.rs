//! Where a Governor may be posted, and what Ibrahim does in the cities of
//! others.
//!
//! - `Governors.AssignCityState`: Amani and Ibrahim may be sent to a
//!   city-state, `Governors_XP2.AssignToMajor`: Ibrahim alone to the Capital of
//!   another major civilization. The game's chooser lists those the player has
//!   met, and refuses a city whose place is not revealed
//!   (`LOC_GOVERNOR_CANNOT_ASSIGN_TO_UNREVEALED_CITY`).
//! - **Ibrahim** belongs to Suleiman, `TRAIT_LEADER_SULEIMAN_GOVERNOR`, and not
//!   to the Suleiman of the second persona.
//! - `SERASKER_ADJUST_GOVERNOR_COMBAT_DISTRICT`: +10 for his player's units
//!   within ten tiles of his city when they attack a defensible district.
//! - Established in a foreign Capital: `KHASS_ODA_BASHI_ADJUST_ALLIANCE_POINTS`,
//!   `CAPOU_AGHA_ADJUST_GRIEVANCES` and
//!   `GRAND_VIZIER_ADJUST_IGNORE_CULTURAL_IDENTITY`.
//!
//! `docs/FIDELITY.md`, "The Grand Vizier", says what is not known.

use super::*;

/// `PLOT_10_TILES_AWAY_MAX_REQUIREMENTS`.
const SERASKER_RANGE: i32 = 10;

/// A Governor who may leave the player's own cities.
#[inline]
pub(in crate::game) fn goes_abroad(governor: Name) -> bool {
    governor == crate::name!("amani") || governor == crate::name!("ibrahim")
}

impl Game {
    /// Whether the player's leader is the Suleiman whose trait brings Ibrahim
    /// and a Governor title with Gunpowder.
    pub(in crate::game) fn suleiman_leads(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Ottomans")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_SULEIMAN")
    }

    /// Whether `governor` is one of those `pid` may appoint at all.
    pub(crate) fn may_have_governor(&self, pid: usize, governor: Name) -> bool {
        self.rules
            .governors
            .get_interned(governor)
            .is_some_and(|spec| spec.unique_to.is_none() || self.suleiman_leads(pid))
    }

    /// Whether `governor` holds office in a city of `host`, another player.
    #[inline]
    pub(crate) fn governor_serves_with(&self, governor: Name, host: usize) -> bool {
        let host = &self.players[host];
        (goes_abroad(governor) && host.is_city_state())
            || (governor == crate::name!("ibrahim") && host.is_major())
    }

    /// Whether `pid` may send `governor` to city `cid` now.
    pub(crate) fn may_post_governor(&self, pid: usize, governor: Name, cid: u32) -> bool {
        let Some(city) = self.cities.get(&cid) else {
            return false;
        };
        if city.owner == pid {
            return true;
        }
        self.governor_serves_with(governor, city.owner)
            && self.has_met(pid, city.owner)
            && !self.is_at_war(pid, city.owner)
            && (self.players[city.owner].is_city_state() || self.city_has_palace(city))
            && self.players[pid].explored.contains(&city.pos)
    }

    /// The cities of others `pid` may send `governor` to, by player and then
    /// by city.
    pub(in crate::game) fn foreign_governor_posts(&self, pid: usize, governor: Name) -> Vec<u32> {
        if !goes_abroad(governor) {
            return Vec::new();
        }
        self.players
            .iter()
            .filter(|host| host.id != pid && host.alive)
            .filter(|host| self.governor_serves_with(governor, host.id))
            .flat_map(|host| self.player_city_ids(host.id))
            .filter(|&cid| self.may_post_governor(pid, governor, cid))
            .collect()
    }

    /// What `effect` of `pid`'s Ibrahim is worth while he is established in
    /// `host`'s Capital.
    pub(in crate::game) fn vizier_effect_on(&self, pid: usize, host: usize, effect: Name) -> f64 {
        let vizier = crate::name!("ibrahim");
        let roster = &self.players[pid].governor_roster;
        if pid == host || roster.is_empty() || roster.get_interned(vizier).is_none() {
            return 0.0;
        }
        self.established_governor_city(pid, vizier)
            .filter(|&seat| self.cities.owner_of(seat) == Some(host))
            .map_or(0.0, |seat| self.governor_effect(pid, seat, effect))
    }

    /// Serasker's strength for `unit`, attacking a City Center or an
    /// Encampment from where it stands.
    pub(in crate::game) fn serasker_strength(&self, unit: &Unit) -> f64 {
        let vizier = crate::name!("ibrahim");
        let roster = &self.players[unit.owner].governor_roster;
        if roster.is_empty() || roster.get_interned(vizier).is_none() {
            return 0.0;
        }
        self.established_governor_city(unit.owner, vizier)
            .filter(|seat| {
                let seat = self.cities[seat].pos;
                self.wdist_capped(seat, unit.pos, SERASKER_RANGE) <= SERASKER_RANGE
            })
            .map_or(0.0, |seat| {
                let effect = crate::name!("district_attack_strength_nearby");
                self.governor_effect(unit.owner, seat, effect)
            })
    }
}

#[cfg(test)]
mod tests;
