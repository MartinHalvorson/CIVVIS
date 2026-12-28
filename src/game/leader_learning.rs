//! What Macedon learns from the cities it takes, and what the last Prophet
//! brings Arabia.
//!
//! - **Macedon**, `TRAIT_CIVILIZATION_HELLENISTIC_FUSION`: a Eureka each for
//!   the Encampment and the Campus of a city it conquers, an Inspiration each
//!   for the Holy Site and the Theater Square. Not from a Free City. Alexander,
//!   To World's End: no war weariness, and his army heals when he takes a city
//!   with a World Wonder.
//! - **Arabia**, `TRAIT_CIVILIZATION_LAST_PROPHET`: the last Great Prophet
//!   comes to Arabia when the one before it is claimed, if it has none, and
//!   each foreign city of its religion pays 1 Science. In the league Astrology
//!   also earns a Great Prophet point each turn.
//! - **Saladin** the Vizier, `TRAIT_LEADER_RIGHTEOUSNESS_OF_FAITH`: anybody
//!   buys his religion's worship building at a tenth of its Faith, and it adds
//!   Science, Faith and Culture in his cities.
//!
//! `docs/FIDELITY.md`, "Macedon's conquests and Arabia's Prophet".

use super::*;

/// What `TRAIT_RELIGIOUS_BUILDING_DISCOUNT`, 90, leaves of the price.
const WORSHIP_PRICE_LEFT: f64 = 0.1;

impl Game {
    /// The board of a live game: the host hands out what is due by itself.
    fn host_deals_for(&self, pid: usize) -> bool {
        pid == MIRRORED_SEAT && !self.host_observed.is_empty()
    }

    /// `TRAIT_TOWORLDSEND_NO_WAR_WEARINESS`: 100 percent less, which is one part of
    /// the sum. Under Fascism, or against Gandhi, Alexander's people do tire.
    pub(super) fn worlds_end_weariness_reduction_pct(&self, pid: usize) -> f64 {
        if self.led_by_default(pid, "Macedon", "LEADER_ALEXANDER") {
            100.0
        } else {
            0.0
        }
    }

    /// BBG gives Macedon 20% Production in every city through the ninth
    /// turn after its latest conquest. Game speed does not rescale the clock.
    #[inline]
    pub(super) fn macedon_conquest_active(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && self.players[pid]
                .counters
                .get("macedon_conquest_until")
                .is_some_and(|&until| until >= i64::from(self.turn))
            && self.owns_civ_unique(pid, "Macedon")
    }

    /// `pid` has just conquered `cid` from `former`.
    pub(super) fn learn_from_conquest(&mut self, pid: usize, former: usize, cid: u32) {
        if !self.owns_civ_unique(pid, "Macedon") || self.host_deals_for(pid) {
            return;
        }
        // The BBG CityConquered event renews a single resource-backed
        // modifier for either Macedonian leader, including a Free City.
        if self.base_ruleset.uses_bbg() {
            self.players[pid].counters.insert(
                "macedon_conquest_until".to_string(),
                i64::from(self.turn) + 9,
            );
        }
        let city = &self.cities[&cid];
        let holds = |family: Name| usize::from(self.city_has_active_district_family(city, family));
        let eurekas = holds(crate::name!("encampment")) + holds(crate::name!("campus"));
        let inspirations = holds(crate::name!("holy_site")) + holds(crate::name!("theater_square"));
        let wonder = !city.wonders.is_empty();
        if !self.players[former].is_free_city {
            // `EFFECT_ADJUST_PLAYER_RANDOM_*_BOOST_GOODY_HUT`, as in a village.
            self.grant_earliest_boosts(pid, eurekas, true);
            self.grant_earliest_boosts(pid, inspirations, false);
        }
        if wonder && self.led_by_default(pid, "Macedon", "LEADER_ALEXANDER") {
            for uid in self.player_unit_ids(pid) {
                if self.rules.units[self.units[&uid].kind].class == "military" {
                    self.units.get_mut(&uid).unwrap().hp = 100;
                }
            }
        }
    }

    /// `TRAIT_GUARANTEE_ONE_PROPHET`, asked whenever a Prophet is claimed.
    pub(super) fn send_last_prophet(&mut self) {
        let claimed = self
            .players
            .iter()
            .filter(|player| player.religion.is_some() || player.prophet_pending)
            .count();
        if claimed + 1 != self.max_religions() || !self.host_observed.is_empty() {
            return;
        }
        let arabia = self.players.iter().find(|player| {
            player.alive
                && !player.is_minor
                && player.religion.is_none()
                && !player.prophet_pending
                && self.owns_civ_unique(player.id, "Arabia")
        });
        if let Some(pid) = arabia.map(|player| player.id) {
            self.grant_great_prophet(pid);
        }
    }

    /// Whether [`Game::last_prophet_science`] can pay `pid` at all.
    pub(super) fn is_paid_for_faith_abroad(&self, pid: usize) -> bool {
        self.players[pid].religion.is_some() && self.owns_civ_unique(pid, "Arabia")
    }

    /// `TRAIT_SCIENCE_PER_FOREIGN_CITY_FOLLOWING_RELIGION`.
    pub(super) fn last_prophet_science(&self, pid: usize) -> f64 {
        if !self.is_paid_for_faith_abroad(pid) {
            return 0.0;
        }
        let religion = self.players[pid].religion.as_deref();
        self.cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && !city.pressure.is_empty()
                    && self.city_religion(city) == religion
            })
            .count() as f64
    }

    /// The share of its Faith price the worship building of `religion` costs.
    pub(super) fn worship_price_left(&self, religion: Option<&str>) -> f64 {
        let saladin = religion
            .and_then(|religion| self.religion_founder(religion))
            .is_some_and(|founder| {
                self.owns_civ_unique(founder, "Arabia")
                    && self
                        .observed_leader_types
                        .get(&founder)
                        .is_none_or(|leader| leader == "LEADER_SALADIN")
            });
        if saladin {
            WORSHIP_PRICE_LEFT
        } else {
            1.0
        }
    }

    /// The Vizier's three `TRAIT_RELIGIOUS_BUILDING_MULTIPLIER_*` rows.
    /// BBG adds five points independently for Reformed Church and for a
    /// religion with Founder, Enhancer and Worship beliefs. A mirrored
    /// pantheon can also appear in the list, so count the classes themselves.
    pub(super) fn worship_yield_pct(&self, pid: usize) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 10.0;
        }
        let player = &self.players[pid];
        let beliefs = &self.rules.beliefs;
        let complete = [&beliefs.founder, &beliefs.enhancer, &beliefs.worship]
            .into_iter()
            .all(|class| {
                player
                    .religion_beliefs
                    .iter()
                    .any(|name| class.contains_key(name))
            });
        let reformed = player.civics.contains(&crate::name!("reformed_church"));
        5.0 * f64::from(1 + u8::from(reformed) + u8::from(complete))
    }

    /// Whether `city` has the worship building of its owner's own religion.
    pub(super) fn has_own_worship_building(&self, city: &City) -> bool {
        let owner = &self.players[city.owner];
        owner.religion.is_some()
            && city.buildings.iter().any(|building| {
                self.rules.buildings[building]
                    .worship_belief
                    .as_ref()
                    .is_some_and(|belief| owner.religion_beliefs.iter().any(|held| held == belief))
                    && !city.pillaged_buildings.contains(building)
                    && self.building_district_is_active(city, building)
            })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod expanded_tests;
