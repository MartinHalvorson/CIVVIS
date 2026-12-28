//! What four leaders nobody plays by default are given: Saladin the Sultan,
//! Sejong, Ramses II, Wu Zetian and Qin (Unifier). A seat has one of them only
//! where a live game or the setup names the leader.
//!
//! - **Saladin (Sultan)**, `ABILITY_SALADIN_FLANKING_UNITS`: Flanking and
//!   Support count twice for every unit of his, religious ones too.
//! - **Sejong**, `SEJONG_*_SCIENCE_INTO_CULTURE`: twice his Science a turn as
//!   Culture for his first technology of each era, from the Classical Era on.
//! - **Ramses II**, `RAMSES_CULTURE_*`: 15% of what a building costs as Culture
//!   when it is finished or bought, and 30% of a Wonder.
//! - **Wu Zetian**, `WU_ZETIAN_*`: her Spies at work abroad count a level more,
//!   an operation that succeeds brings what the city makes that turn in Science,
//!   Culture and Faith, and Defensive Tactics brings a Spy and room for it.
//!   Her cities sell Spies for Faith.
//! - **Qin (Unifier)**, `ABILITY_QIN_MELEE_UNITS`: a melee unit may win over the
//!   Barbarians beside it, and is gone.
//!
//! `docs/FIDELITY.md`, "Five leaders only a live game meets", has the logs.

use super::*;

/// `SALADIN_FLANKING_BONUS_UNITS` and `SALADIN_SUPPORT_BONUS_UNITS`.
const SULTAN_PCT: f64 = 100.0;
/// `Multiplier` of Sejong's rows.
const SEJONG_TURNS_OF_SCIENCE: f64 = 2.0;
/// `RAMSES_CULTURE_POSITIVE_WONDERS_BUILDINGS`, for a Wonder and a building alike.
const RAMSES_WONDER_PCT: f64 = 30.0;
/// The same less `RAMSES_CULTURE_NEGATIVE_BUILDINGS`, which leaves Wonders out.
const RAMSES_BUILDING_PCT: f64 = 15.0;

impl Game {
    fn led_by_observed(&self, pid: usize, civ: &str, leader: &str) -> bool {
        self.observed_leader_types
            .get(&pid)
            .is_some_and(|observed| observed == leader)
            && self.owns_civ_unique(pid, civ)
    }

    /// The percentage `owner`'s leader adds to Flanking and to Support.
    pub(super) fn leader_company_pct(&self, owner: usize) -> f64 {
        if self.led_by_observed(owner, "Arabia", "LEADER_SALADIN_ALT") {
            SULTAN_PCT
        } else {
            0.0
        }
    }

    /// `pid` has just learned `tech`. Sejong is paid when it is the only one of
    /// its era he knows; the Ancient Era has no row.
    pub(super) fn pay_sejong_for_an_era(&mut self, pid: usize, tech: &str) {
        if !self.led_by_observed(pid, "Korea", "LEADER_SEJONG") || self.host_gives_to(pid) {
            return;
        }
        let techs = &self.rules.techs;
        let Some(era) = techs.get(tech).map(|spec| spec.era) else {
            return;
        };
        let known = (self.players[pid].techs.iter())
            .filter(|known| techs.get(*known).is_some_and(|spec| spec.era == era))
            .count();
        if techs.get("pottery").is_some_and(|first| first.era == era) || known != 1 {
            return;
        }
        let mut cities = Yields::default();
        for city in self.player_city_ids(pid) {
            cities.add(self.city_yields(city));
        }
        let science = self.empire_yields(pid, cities).science;
        self.players[pid].civic_overflow += SEJONG_TURNS_OF_SCIENCE * science;
    }

    /// `pid` has just finished or bought the building or Wonder `item`.
    pub(super) fn pay_ramses_for_a_building(&mut self, pid: usize, item: &Item) {
        if !self.led_by_observed(pid, "Egypt", "LEADER_RAMSES") || self.host_gives_to(pid) {
            return;
        }
        let pct = match item {
            Item::Wonder { .. } => RAMSES_WONDER_PCT,
            Item::Building { .. } => RAMSES_BUILDING_PCT,
            _ => return,
        };
        self.players[pid].civic_overflow += self.item_cost(item) * pct / 100.0;
    }

    /// `ABILITY_QIN_MELEE_UNITS`: `u` is one of the Unifier's melee units.
    pub(super) fn wins_over_barbarians(&self, u: &Unit) -> bool {
        self.rules.units[u.kind].promotion_class == "melee"
            && self.led_by_observed(u.owner, "China", "LEADER_QIN_ALT")
    }

    /// Her cities also sell Spies for Faith (`WU_ZETIAN_PURCHASE_SPY`).
    pub(super) fn led_by_wu_zetian(&self, pid: usize) -> bool {
        self.led_by_observed(pid, "China", "LEADER_WU_ZETIAN")
    }

    /// `WU_ZETIAN_OFFENSIVE_SPY_BETTER`.
    pub(super) fn wu_zetian_spy_levels(&self, pid: usize) -> i64 {
        i64::from(self.led_by_wu_zetian(pid))
    }

    /// `WU_ZETIAN_FREE_SPY_CAPACITY`.
    pub(super) fn wu_zetian_spy_room(&self, pid: usize) -> f64 {
        let civic = crate::name!("defensive_tactics");
        let room = self.led_by_wu_zetian(pid) && self.players[pid].civics.contains(&civic);
        f64::from(u8::from(room))
    }

    /// `WU_ZETIAN_FREE_SPY`, in the Capital.
    pub(super) fn defensive_tactics_bring_a_spy(&mut self, pid: usize) {
        if !self.led_by_wu_zetian(pid) || self.host_gives_to(pid) {
            return;
        }
        if let Some(capital) = self.home_capital(pid).map(|city| city.id) {
            self.grant_spy(pid, capital);
        }
    }

    /// `WU_ZETIAN_OFFENSIVE_SPY_SCIENCE`, `_CULTURE` and `_FAITH`.
    pub(super) fn pay_wu_zetian_for_a_success(&mut self, pid: usize, city: u32) {
        if !self.led_by_wu_zetian(pid) || self.host_gives_to(pid) {
            return;
        }
        let made = self.city_yields(city);
        let player = &mut self.players[pid];
        player.research_overflow += made.science;
        player.civic_overflow += made.culture;
        player.faith += made.faith;
    }
}

#[cfg(test)]
mod tests;
