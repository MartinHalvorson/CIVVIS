//! What China, Phoenicia, Sweden, Byzantium and Lincoln are given for what they
//! build and whom they recruit, and what a new city has from its founder
//! (`Game::new_city_gifts`).
//!
//! - **China**, `TRAIT_(CIVIC|TECHNOLOGY)_BOOST_WONDER_ERA`: a random Eureka and
//!   Inspiration of a Wonder's era when it is finished. BBG moves both to Qin's
//!   First Emperor trait.
//! - **Phoenicia**, `TRAIT_CIVILIZATION_MEDITERRANEAN_COLONIES`: the Eureka of
//!   Writing from the start, and a coastal city it founded on its capital's
//!   continent is always wholly loyal. **Dido**: a Trade Route for the
//!   Government Plaza and one for each building in it.
//! - **Sweden**, `TRAIT_CIVILIZATION_NOBEL_PRIZE`: a Great Scientist point from
//!   a University, a Great Engineer point from a Factory, and 50 Favor at
//!   Standard speed for a Great Person. In BBG each Campus and Industrial
//!   Zone building contributes a point, and the Favor award is 20.
//! - **Byzantium**, `BYZANTIUM_GREATPROPHETPOINTS`: a Great Prophet point from a
//!   Holy Site.
//! - **Lincoln**: 3 Loyalty in a city with an Industrial Zone, 2 less for each
//!   Plantation, and a melee unit with the Industrial Zone and with each building
//!   in it, which has 5 Combat Strength more and needs no strategic resource to
//!   maintain.
//! - **Catherine de Medici**, `FLYING_SQUADRON_TRAIT`: one level of visibility
//!   more with everybody she has met, a Spy and a place for it with Castles,
//!   and a promotion for every new Spy.
//! - **Canada**, `TRAIT_EMERGENCY_FAVOR_MODIFIER`: twice the Favor of an
//!   Emergency or a scored competition.
//! - **Poundmaker**, `TRAIT_ALLIANCE_SHARED_VIS`: he and whoever is allied with
//!   him see what the other sees, whatever the Alliance and its level.
//! - **Qin**, `TRAIT_CANAL_UNLOCK_MASONRY`: a Canal needs Masonry alone.
//! - **Kupe**, `TRAIT_LEADER_KUPES_VOYAGE`: 2 Science and 2 Culture a turn while
//!   he has no city, and a second citizen and a Builder in his first.
//!
//! `docs/FIDELITY.md`, "What five more civilizations are given", "What Kupe,
//! Bolívar and Laurier were never given" and "What Poundmaker, Qin, Jadwiga and
//! Gilgamesh were never given".

use super::*;

/// `TRAIT_GREATPERSON_FAVOR_MODIFIER`, "on Standard Speed".
const NOBEL_FAVOR: f64 = 50.0;
/// `TRAIT_LINCOLN_INDUSTRIAL_ZONE_LOYALTY`.
const INDUSTRIAL_ZONE_LOYALTY: f64 = 3.0;
/// `PLANTATION_NEGATIVE_LOYALTY`.
const PLANTATION_LOYALTY: f64 = -2.0;
/// `LINCOLN_MELEE_BUFF`.
const EMANCIPATED_STRENGTH: f64 = 5.0;

/// `SCIENCE_PRESETTLEMENT` and `CULTURE_PRESETTLEMENT`.
const KUPES_VOYAGE: f64 = 2.0;
/// `REQUIRES_OBJECT_6_TILES_FROM_CAPITAL_NOT_CAPITAL`.
const SIX_SKY_TILES: i32 = 6;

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
    pub(super) fn host_gives_to(&self, pid: usize) -> bool {
        pid == MIRRORED_SEAT && !self.host_observed.is_empty()
    }

    /// `leader` plays `pid`, or nobody was seen to and the civilization's first
    /// leader, as `data/civs.json` has it, is this one.
    pub(super) fn led_by_default(&self, pid: usize, civ: &str, leader: &str) -> bool {
        self.owns_civ_unique(pid, civ)
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|observed| observed == leader)
    }

    pub(super) fn shares_sight_with_allies(&self, pid: usize) -> bool {
        self.led_by_default(pid, "Cree", "LEADER_POUNDMAKER")
    }

    /// Qin may build this district without its own technology: a Canal, once he
    /// has Masonry. His other persona, `LEADER_QIN_ALT`, may not.
    #[inline]
    pub(super) fn digs_early(&self, pid: usize, district: Name) -> bool {
        district == crate::name!("canal")
            && self.led_by_default(pid, "China", "LEADER_QIN")
            && self.players[pid].techs.contains(&crate::name!("masonry"))
    }

    /// Catherine de Medici leads `pid`: neither Eleanor's France nor the
    /// Magnificence persona has the trait.
    pub(super) fn has_flying_squadron(&self, pid: usize) -> bool {
        self.led_by_default(pid, "France", "LEADER_CATHERINE_DE_MEDICI")
    }

    /// The Spies a civilization's own modifiers make room for. France's row is
    /// Catherine's (`UNIQUE_LEADER_ADD_SPY_CAPACITY`), not Eleanor's.
    pub(super) fn leader_spy_capacity(&self, pid: usize) -> f64 {
        if self.owns_civ_unique(pid, "France") && !self.has_flying_squadron(pid) {
            return 0.0;
        }
        self.civ_contextual_modifier_effect(pid, "spy_capacity") + self.wu_zetian_spy_room(pid)
    }

    /// `UNIQUE_LEADER_ADD_SPY_UNIT`: "Receives a free Spy (and extra spy
    /// capacity) with the Castles technology", in her Capital.
    pub(super) fn castles_bring_a_spy(&mut self, pid: usize) {
        if !self.has_flying_squadron(pid) || self.host_gives_to(pid) {
            return;
        }
        if let Some(capital) = self.home_capital(pid).map(|city| city.id) {
            self.grant_spy(pid, capital);
        }
    }

    /// What an Emergency or a scored competition pays `pid` for `favor`.
    /// Canada: "Receive +100% Diplomatic Favor from successfully completing an
    /// Emergency or Scored Competition."
    pub(super) fn emergency_favor(&self, pid: usize, favor: f64) -> f64 {
        if self.owns_civ_unique(pid, "Canada") {
            favor * 2.0
        } else {
            favor
        }
    }

    pub(super) fn wonder_teaches_china(&mut self, pid: usize, wonder: &str) {
        let qualifies = if self.base_ruleset.uses_bbg() {
            self.led_by_the_first_emperor(pid)
        } else {
            self.owns_civ_unique(pid, "China")
        };
        if qualifies && !self.host_gives_to(pid) {
            let era = self.wonder_era(wonder);
            let amounts = &self.rules.abilities;
            let eurekas = amounts.trait_technology_boost_wonder_era as usize;
            let inspirations = amounts.trait_civic_boost_wonder_era as usize;
            self.grant_boosts_in_eras(pid, eurekas, true, [era, era]);
            self.grant_boosts_in_eras(pid, inspirations, false, [era, era]);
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
        self.kupe_makes_landfall(pid, cid);
        self.caesar_founder_grant(pid, cid);
        let Some(capital) = self.home_capital(pid).map(|city| city.pos) else {
            return;
        };
        if capital == at {
            return;
        }
        let near = self.rules.abilities.trait_leader_nearby_cities_gain_builder > 0.0
            && self.led_by_default(pid, "Maya", "LEADER_LADY_SIX_SKY")
            && self.wdist(at, capital) <= SIX_SKY_TILES;
        let overseas = !self.base_ruleset.uses_bbg()
            && self.led_by_default(pid, "Spain", "LEADER_PHILIP_II")
            && self.on_foreign_continent(pid, at);
        if near || overseas {
            self.place_new_unit("builder", pid, at);
        }
        if self.owns_civ_unique(pid, "Rome") {
            let Some(way) = self.trade_route_way(pid, at, capital) else {
                return;
            };
            for pos in std::iter::once(at).chain(way.tiles.iter().copied()) {
                self.lay_road(pos, self.road_level_at(pid, pos));
            }
        }
    }

    fn led_by_kupe_with_cities(&self, pid: usize, cities: usize) -> bool {
        self.cities
            .with_ids_for_owner(pid, |held| held.len() == cities)
            && self.led_by_default(pid, "Maori", "LEADER_KUPE")
            && !self.kupe_opens_on_land(pid)
    }

    /// `SCIENCE_PRESETTLEMENT` and `CULTURE_PRESETTLEMENT`: what Kupe has of
    /// each a turn while he holds no city.
    pub(super) fn kupes_voyage_yield(&self, pid: usize) -> f64 {
        if self.led_by_kupe_with_cities(pid, 0) {
            KUPES_VOYAGE
        } else {
            0.0
        }
    }

    /// `POPULATION_PRESETTLEMENT` and `BUILDER_PRESETTLEMENT`: a second citizen
    /// and a Builder in the city that is his only one.
    fn kupe_makes_landfall(&mut self, pid: usize, cid: u32) {
        if self.led_by_kupe_with_cities(pid, 1) {
            let city = self.cities.get_mut(&cid).unwrap();
            city.pop += 1;
            let at = city.pos;
            self.place_new_unit("builder", pid, at);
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
            && (self.home_continent(pid).is_none() || self.on_home_continent(pid, at))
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
    pub(super) fn city_prize_points(&self, prize: PrizePoints, city: &City) -> [(usize, u8); 2] {
        let built = |name: Name| u8::from(self.city_has_active_building_family(city, name));
        match prize {
            PrizePoints::Nobel if self.base_ruleset.uses_bbg() => [
                (
                    SCIENTIST,
                    built(crate::name!("library"))
                        + built(crate::name!("university"))
                        + built(crate::name!("research_lab")),
                ),
                (
                    ENGINEER,
                    built(crate::name!("workshop"))
                        + built(crate::name!("factory"))
                        + built(crate::name!("coal_power_plant"))
                        + built(crate::name!("oil_power_plant"))
                        + built(crate::name!("nuclear_power_plant")),
                ),
            ],
            PrizePoints::Nobel => [
                (SCIENTIST, built(crate::name!("university"))),
                (ENGINEER, built(crate::name!("factory"))),
            ],
            PrizePoints::Taxis => [
                (
                    PROPHET,
                    u8::from(self.city_has_active_district_family(city, crate::name!("holy_site"))),
                ),
                (PROPHET, 0),
            ],
        }
    }

    pub(super) fn award_nobel_favor(&mut self, pid: usize) {
        if self.owns_civ_unique(pid, "Sweden") {
            let award = if self.base_ruleset.uses_bbg() {
                20.0
            } else {
                NOBEL_FAVOR
            };
            self.players[pid].diplomatic_favor += self.one_time_yield(award);
        }
    }

    /// What Lincoln's city has for its Industrial Zone and loses to each of its
    /// Plantations that is not pillaged.
    pub(super) fn lincolns_loyalty(&self, pid: usize, city: &City) -> f64 {
        if !self.led_by_default(pid, "America", "LEADER_ABRAHAM_LINCOLN") {
            return 0.0;
        }
        let plantation = Some(crate::name!("plantation"));
        let plantations = city
            .owned_tiles
            .iter()
            .filter_map(|pos| self.map.get(*pos))
            .filter(|tile| tile.improvement == plantation && !tile.pillaged)
            .count();
        let zone = crate::name!("industrial_zone");
        let zone = if self.city_has_active_district_family(city, zone) {
            INDUSTRIAL_ZONE_LOYALTY
        } else {
            0.0
        };
        zone + PLANTATION_LOYALTY * plantations as f64
    }

    /// `pid` has just finished `district`, or a building in it, in `cid`.
    pub(super) fn emancipation_raises_a_unit(&mut self, pid: usize, cid: u32, district: Name) {
        if self.led_by_default(pid, "America", "LEADER_ABRAHAM_LINCOLN")
            && self.district_is_family(district, crate::name!("industrial_zone"))
            && !self.host_gives_to(pid)
        {
            let raised = self.grant_strongest(pid, self.cities[&cid].pos, |class| class == "melee");
            if let Some(unit) = raised.and_then(|uid| self.units.get_mut(&uid)) {
                unit.free_upkeep = true;
            }
        }
    }

    /// `ABILITY_LINCOLN_MELEE_UNITS`, the ability of the units just raised. No
    /// other melee unit of his is free of resource maintenance: a meteor brings
    /// Heavy Cavalry, and a Hippodrome is Byzantium's.
    #[inline]
    pub(super) fn emancipated_strength(&self, unit: &Unit) -> f64 {
        if unit.free_upkeep
            && self.rules.units[unit.kind].promotion_class == "melee"
            && self.led_by_default(unit.owner, "America", "LEADER_ABRAHAM_LINCOLN")
        {
            EMANCIPATED_STRENGTH
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
