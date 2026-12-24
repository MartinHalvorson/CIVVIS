//! What China, Phoenicia, Sweden, Byzantium and Lincoln are given for what they
//! build and whom they recruit, and what a new city has from its founder
//! (`Game::new_city_gifts`).
//!
//! - **China**, `TRAIT_(CIVIC|TECHNOLOGY)_BOOST_WONDER_ERA`: a random Eureka and
//!   Inspiration of a Wonder's era when it is finished.
//! - **Phoenicia**, `TRAIT_CIVILIZATION_MEDITERRANEAN_COLONIES`: the Eureka of
//!   Writing from the start, and a coastal city it founded on its capital's
//!   continent is always wholly loyal. **Dido**: a Trade Route for the
//!   Government Plaza and one for each building in it.
//! - **Sweden**, `TRAIT_CIVILIZATION_NOBEL_PRIZE`: a Great Scientist point from
//!   a University, a Great Engineer point from a Factory, and 50 Favor at
//!   Standard speed for a Great Person.
//! - **Byzantium**, `BYZANTIUM_GREATPROPHETPOINTS`: a Great Prophet point from a
//!   Holy Site.
//! - **Lincoln**: 3 Loyalty in a city with an Industrial Zone, and a melee unit
//!   with the Industrial Zone and with each building in it.
//!
//! `docs/FIDELITY.md`, "What five more civilizations are given".

use super::*;

/// `TRAIT_GREATPERSON_FAVOR_MODIFIER`, "on Standard Speed".
const NOBEL_FAVOR: f64 = 50.0;
/// `TRAIT_LINCOLN_INDUSTRIAL_ZONE_LOYALTY`.
const INDUSTRIAL_ZONE_LOYALTY: f64 = 3.0;

/// `REQUIRES_OBJECT_6_TILES_FROM_CAPITAL_NOT_CAPITAL`.
const SIX_SKY_TILES: i32 = 6;
/// `TRADE_ROUTE_BASE_RANGE`.
const TRADE_ROUTE_RANGE: i32 = 15;

/// The places of the classes in `GP_KIND_NAMES`.
const ENGINEER: usize = 2;
const PROPHET: usize = 6;
const SCIENTIST: usize = 7;

/// A civilization whose own buildings or districts earn Great Person points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrizePoints {
    Nobel,
    Taxis,
}

impl Game {
    /// A live board: the host hands out what is due by itself.
    fn host_gives_to(&self, pid: usize) -> bool {
        pid == MIRRORED_SEAT && !self.host_observed.is_empty()
    }

    /// `leader` plays `pid`, or nobody was seen to and the civilization's first
    /// leader, as `data/civs.json` has it, is this one.
    fn led_by_default(&self, pid: usize, civ: &str, leader: &str) -> bool {
        self.owns_civ_unique(pid, civ)
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|observed| observed == leader)
    }

    pub(super) fn wonder_teaches_china(&mut self, pid: usize, wonder: &str) {
        if self.owns_civ_unique(pid, "China") && !self.host_gives_to(pid) {
            let era = self.wonder_era(wonder);
            self.grant_boosts_in_eras(pid, 1, true, [era, era]);
            self.grant_boosts_in_eras(pid, 1, false, [era, era]);
        }
    }

    /// What a city has from its first turn, by who founded it: a Builder for
    /// Lady Six Sky within six tiles of the Capital
    /// (`TRAIT_LEADER_NEARBY_CITIES_GAIN_BUILDER`) and for Philip II off the
    /// Capital's continent (`TRAIT_INTERCONTINENTAL_BUILDER`), and for Rome a
    /// road to the Capital (`TRAIT_FREE_ROADS_TO_CAPITAL`) if a Trade Route
    /// could reach it.
    pub(super) fn new_city_gifts(&mut self, pid: usize, cid: u32) {
        if self.host_gives_to(pid) {
            return;
        }
        let at = self.cities[&cid].pos;
        let Some(capital) = self.home_capital(pid).map(|city| city.pos) else {
            return;
        };
        if capital == at {
            return;
        }
        let near = self.led_by_default(pid, "Maya", "LEADER_LADY_SIX_SKY")
            && self.wdist(at, capital) <= SIX_SKY_TILES;
        let overseas = self.led_by_default(pid, "Spain", "LEADER_PHILIP_II")
            && !self.same_continent(capital, at);
        if near || overseas {
            self.place_new_unit("builder", pid, at);
        }
        if self.owns_civ_unique(pid, "Rome") && self.wdist(at, capital) <= TRADE_ROUTE_RANGE {
            let level = self.road_level_for(pid);
            self.build_road(at, capital, level);
        }
    }

    /// With the capital, before which nothing is researched.
    pub(super) fn phoenicia_knows_writing(&mut self, pid: usize) {
        if self.owns_civ_unique(pid, "Phoenicia") && !self.host_gives_to(pid) {
            self.grant_eureka(pid, crate::name!("writing"));
        }
    }

    /// A city `founder` founded at `at`, and `pid` holds.
    pub(super) fn is_loyal_colony(&self, pid: usize, founder: usize, at: Pos) -> bool {
        founder == pid
            && self.owns_civ_unique(pid, "Phoenicia")
            && self
                .home_capital(pid)
                .is_none_or(|capital| capital.pos == at || self.same_continent(capital.pos, at))
            && self.nbrs(at).into_iter().any(|near| {
                self.map
                    .get(near)
                    .is_some_and(|tile| self.rules.is_water(tile))
            })
    }

    pub(super) fn founder_of_carthage_trade_routes(&self, pid: usize) -> i64 {
        if !self.led_by_default(pid, "Phoenicia", "LEADER_DIDO") {
            return 0;
        }
        let plaza = crate::name!("government_plaza");
        self.cities
            .values()
            .filter(|city| city.owner == pid && self.city_has_active_district_family(city, plaza))
            .map(|city| {
                let buildings = city.buildings.iter().filter(|building| {
                    self.rules.buildings[*building].government_tier > 0
                        && !city.pillaged_buildings.contains(*building)
                });
                1 + buildings.count() as i64
            })
            .sum()
    }

    pub(super) fn prize_points(&self, pid: usize) -> Option<PrizePoints> {
        match self.players[pid].civ.as_str() {
            "Sweden" => Some(PrizePoints::Nobel),
            "Byzantium" => Some(PrizePoints::Taxis),
            _ => None,
        }
        .filter(|_| self.owns_civ_unique(pid, &self.players[pid].civ))
    }

    /// The class and the points `city` earns of each.
    pub(super) fn city_prize_points(&self, prize: PrizePoints, city: &City) -> [(usize, bool); 2] {
        let built = |name: Name| self.city_has_active_building_family(city, name);
        match prize {
            PrizePoints::Nobel => [
                (SCIENTIST, built(crate::name!("university"))),
                (ENGINEER, built(crate::name!("factory"))),
            ],
            PrizePoints::Taxis => [
                (
                    PROPHET,
                    self.city_has_active_district_family(city, crate::name!("holy_site")),
                ),
                (PROPHET, false),
            ],
        }
    }

    pub(super) fn award_nobel_favor(&mut self, pid: usize) {
        if self.owns_civ_unique(pid, "Sweden") {
            self.players[pid].diplomatic_favor += self.one_time_yield(NOBEL_FAVOR);
        }
    }

    pub(super) fn industrial_zone_loyalty(&self, pid: usize, city: &City) -> f64 {
        let zone = crate::name!("industrial_zone");
        if self.led_by_default(pid, "America", "LEADER_ABRAHAM_LINCOLN")
            && self.city_has_active_district_family(city, zone)
        {
            INDUSTRIAL_ZONE_LOYALTY
        } else {
            0.0
        }
    }

    /// `pid` has just finished `district`, or a building in it, in `cid`.
    pub(super) fn emancipation_raises_a_unit(&mut self, pid: usize, cid: u32, district: Name) {
        if self.led_by_default(pid, "America", "LEADER_ABRAHAM_LINCOLN")
            && self.district_is_family(district, crate::name!("industrial_zone"))
            && !self.host_gives_to(pid)
        {
            self.grant_strongest(pid, self.cities[&cid].pos, |class| class == "melee");
        }
    }
}

#[cfg(test)]
mod tests;
