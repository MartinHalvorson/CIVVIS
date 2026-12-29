//! Where a Governor may be posted, and what Ibrahim does in the cities of
//! others.
//!
//! - `Governors.AssignCityState`: Amani, Ibrahim and Premier's Fire Is Born may be sent to a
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

mod fire_is_born;
mod league;

#[cfg(test)]
mod league_vizier;

/// `PLOT_10_TILES_AWAY_MAX_REQUIREMENTS`.
const SERASKER_RANGE: i32 = 10;

/// A Governor who may leave the player's own cities.
#[inline]
pub(in crate::game) fn goes_abroad(governor: Name) -> bool {
    governor == crate::name!("amani")
        || governor == crate::name!("ibrahim")
        || governor == crate::name!("fire_is_born")
}

impl Game {
    /// An office in a city-state belongs to the sending civilization.
    /// Count the effects of its established visitors in addition to any
    /// domestic Governor. Both the Emissary and BBG Amani can serve there.
    pub(in crate::game) fn foreign_governor_effect(&self, city: &City, effect: Name) -> f64 {
        if !self.base_ruleset.uses_bbg() || !self.players[city.owner].is_city_state() {
            return 0.0;
        }
        self.players
            .iter()
            .filter(|p| p.alive && p.is_major() && !p.governor_roster.is_empty())
            .map(|p| self.governor_effect(p.id, city.id, effect))
            .sum()
    }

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
            .is_some_and(|spec| match spec.unique_to.as_deref() {
                None => true,
                Some("Ottomans") => self.suleiman_leads(pid),
                Some("Teotihuacan") => self.expanded_leader_is(pid, "LEADER_LIME_TEO_OWL"),
                _ => false,
            })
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
        if governor == crate::name!("fire_is_born") && !self.may_have_governor(pid, governor) {
            return false;
        }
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
            && !self.amani_return_blocked(pid, governor, city.owner)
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

    /// Under this key a civilization's counters hold the turn in which nothing is
    /// left of the time `governor` has served in `city`.
    fn post_key(governor: &str, city: u32) -> String {
        format!("governor_post:{governor}:{city}")
    }

    /// Every Governor of `pid` in `city` gives up the post. The turns served there,
    /// up to as many as it takes to be established, are not lost at once: each turn
    /// away takes one (`709f94` in the installed library).
    pub(in crate::game) fn governors_leave(&mut self, pid: usize, city: u32) {
        let leaving: Vec<Name> = (self.players[pid].governor_roster.iter())
            .filter(|(_, state)| state.city == Some(city))
            .map(|(name, _)| *name)
            .collect();
        for governor in leaving {
            let governor = governor.as_str();
            let takes = self.rules.governors[governor].establish_turns;
            let settled = self.governor_establishment_turns(takes);
            let player = &mut self.players[pid];
            let state = player.governor_roster.get_mut(governor).unwrap();
            state.city = None;
            let served = self.turn.saturating_sub(state.assigned_turn).min(settled);
            let forgotten = i64::from(self.turn + served);
            let key = Self::post_key(governor, city);
            player.counters.insert(key, forgotten);
        }
        // The Envoys Amani counted for go with her.
        self.end_broken_levies();
    }

    /// A Governor leaves the city-state that war has reached, and waits without a post for
    /// the next one. In 25 of 25 recorded wars that came through a Suzerain, Amani was out of
    /// the city by the next look, established or not, and free to go elsewhere at once
    /// (`docs/FIDELITY.md`, "Governors in the courts of others").
    pub(in crate::game) fn recall_governors_from_enemies(&mut self) {
        if self.at_war.is_empty() {
            return;
        }
        // The Envoys that Amani counted for go with her, so the city-state may have
        // another Suzerain now, and another war.
        while let Some((pid, city)) = self.a_governor_among_enemies() {
            self.governors_leave(pid, city);
        }
    }

    fn a_governor_among_enemies(&self) -> Option<(usize, u32)> {
        self.players.iter().find_map(|player| {
            let mut posts = (player.governor_roster.values()).filter_map(|state| state.city);
            let city = posts.find(|&city| {
                self.cities.owner_of(city).is_some_and(|host| {
                    host != player.id
                        && self.players[host].is_city_state()
                        && self.is_at_war(player.id, host)
                })
            })?;
            Some((player.id, city))
        })
    }

    /// The turns `governor` is still credited with on coming back to `city`.
    pub(in crate::game) fn turns_known_there(&self, pid: usize, governor: &str, city: u32) -> u32 {
        let forgotten = self.players[pid]
            .counters
            .get(&Self::post_key(governor, city))
            .map_or(0, |turn| u32::try_from(*turn).unwrap_or(0));
        forgotten.saturating_sub(self.turn).min(self.turn)
    }

    /// The city changes hands, and is another one to whoever governed it.
    pub(in crate::game) fn no_governor_knows(&mut self, city: u32) {
        for player in self.players.iter_mut() {
            let posts: Vec<String> = (player.governor_roster.keys())
                .map(|name| Self::post_key(name.as_str(), city))
                .filter(|key| player.counters.contains_key(key))
                .collect();
            for key in posts {
                player.counters.remove(&key);
            }
        }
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
        self.vizier_field(unit, crate::name!("district_attack_strength_nearby"))
    }

    /// BBG assigns both Capou Agha and Serasker to the same ten-tile
    /// radius, including the city center. The unit's owner supplies the
    /// Governor, even when posted in another civilization's Capital.
    pub(in crate::game) fn vizier_movement(&self, unit: &Unit) -> f64 {
        if !self.base_ruleset.uses_bbg() || !self.players[unit.owner].civ.starts_with('O') {
            return 0.0;
        }
        self.vizier_field(unit, crate::name!("nearby_unit_movement"))
    }

    fn vizier_field(&self, unit: &Unit, effect: Name) -> f64 {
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
            .map_or(0.0, |seat| self.governor_effect(unit.owner, seat, effect))
    }
}

#[cfg(test)]
mod tests;
